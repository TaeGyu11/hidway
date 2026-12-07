//! Connection state machine and status snapshot for the UI.
//!
//! The UI never talks to tools directly: it reads [`Status`] and calls
//! `connect` / `disconnect` / `save_settings`.

use std::sync::{Arc, Mutex};
use std::time::Duration;

use serde::Serialize;

use super::config::{self, Settings};
use super::logbook::{now_ms, Entry, Level, Logbook};
use super::runner::Runner;
use super::tailscale::{self, TailscaleStatus};
use super::usbip::{self, DriverStatus, RemoteDevice};

const PROBE_TIMEOUT: Duration = Duration::from_millis(1500);
const HISTORY: usize = 30;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum LinkState {
    Disconnected,
    Connecting,
    Connected,
    Error,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum DeviceState {
    /// Attached: input reaches the PC.
    Active,
    /// Offered by the tablet but not attached yet.
    Available,
    /// The tablet does not offer it (no such device paired, or server down).
    Missing,
}

#[derive(Debug, Clone, Serialize)]
pub struct Status {
    pub version: &'static str,
    pub link: LinkState,
    /// Why the link is in `error` (or what is happening while `connecting`).
    pub link_detail: Option<String>,
    pub connected_since: Option<u64>,
    pub host: String,
    pub port: u16,
    pub tailscale: TailscaleStatus,
    pub driver: DriverStatus,
    pub tablet_reachable: bool,
    pub tablet_error: Option<String>,
    pub remote: Option<RemoteDevice>,
    pub latency_ms: Option<f64>,
    pub latency_history: Vec<f64>,
    pub keyboard: DeviceState,
    pub mouse: DeviceState,
    pub warnings: usize,
    pub errors: usize,
}

pub struct Controller {
    runner: Arc<dyn Runner>,
    settings: Settings,
    log: Logbook,
    /// The user pressed Connect and has not pressed Disconnect since.
    want_connected: bool,
    connecting: bool,
    last_error: Option<String>,
    connected_since: Option<u64>,
    latency_history: Vec<f64>,
    status: Status,
}

impl Controller {
    pub fn new(runner: Arc<dyn Runner>, settings: Settings) -> Self {
        let mut log = Logbook::default();
        log.info(format!("HIDway {} 시작", env!("CARGO_PKG_VERSION")));
        let status = Status {
            version: env!("CARGO_PKG_VERSION"),
            link: LinkState::Disconnected,
            link_detail: None,
            connected_since: None,
            host: settings.host.clone(),
            port: settings.port,
            tailscale: TailscaleStatus::NotInstalled,
            driver: DriverStatus::NotInstalled { detail: "확인 전".into() },
            tablet_reachable: false,
            tablet_error: None,
            remote: None,
            latency_ms: None,
            latency_history: vec![],
            keyboard: DeviceState::Missing,
            mouse: DeviceState::Missing,
            warnings: 0,
            errors: 0,
        };
        Self {
            runner,
            settings,
            log,
            want_connected: false,
            connecting: false,
            last_error: None,
            connected_since: None,
            latency_history: vec![],
            status,
        }
    }

    pub fn settings(&self) -> &Settings {
        &self.settings
    }

    pub fn status(&self) -> Status {
        self.status.clone()
    }

    pub fn logs(&self) -> Vec<Entry> {
        self.log.entries()
    }

    pub fn clear_logs(&mut self) {
        self.log.clear();
        self.publish_counts();
    }

    pub fn wants_connection(&self) -> bool {
        self.want_connected
    }

    fn usbip(&self) -> String {
        usbip::program(&self.settings.usbip_path)
    }

    /// Validates and stores new settings. Connection changes apply on the next Connect.
    pub fn update_settings(&mut self, new: Settings) -> Result<(), String> {
        if !new.host.trim().is_empty() {
            new.validate()?;
        }
        let mut new = new;
        new.host = new.host.trim().to_string();
        config::save(&new)?;
        if new.host != self.settings.host || new.port != self.settings.port {
            self.latency_history.clear();
        }
        self.settings = new;
        self.log.info("설정을 저장했습니다");
        self.status.host = self.settings.host.clone();
        self.status.port = self.settings.port;
        self.publish_counts();
        Ok(())
    }

    // ------------------------------------------------------------------ refresh

    /// Gathers everything slow (processes, network) without holding the lock.
    pub fn gather(runner: &dyn Runner, settings: &Settings) -> Gathered {
        let usbip = usbip::program(&settings.usbip_path);
        let tailscale = tailscale::query(runner, &settings.host);
        let driver = usbip::driver_status(runner, &usbip);
        let probe = if settings.host.is_empty() {
            Err("태블릿 IP가 설정되지 않았습니다".to_string())
        } else {
            usbip::probe(&settings.host, settings.port, PROBE_TIMEOUT)
        };
        Gathered { tailscale, driver, probe }
    }

    pub fn runner(&self) -> Arc<dyn Runner> {
        self.runner.clone()
    }

    /// Applies a gathered snapshot. Returns true if an automatic reconnect
    /// should be attempted now.
    pub fn apply(&mut self, g: Gathered) -> bool {
        let host = self.settings.host.clone();
        let attached = match &g.driver {
            DriverStatus::Ready { attached } => attached.iter().any(|a| a.host == host && a.busid == usbip::BUSID),
            _ => false,
        };

        // Log transitions, not every poll.
        if g.tailscale != self.status.tailscale {
            match &g.tailscale {
                TailscaleStatus::Running { self_ip, .. } => self.log.info(format!("Tailscale 연결됨 (이 PC: {self_ip})")),
                TailscaleStatus::Stopped { backend } => self.log.warn(format!("Tailscale이 실행 중이 아닙니다: {backend}")),
                TailscaleStatus::NotInstalled => self.log.warn("Tailscale을 찾을 수 없습니다. 같은 Wi-Fi에서는 없어도 됩니다"),
            }
        }
        if std::mem::discriminant(&g.driver) != std::mem::discriminant(&self.status.driver) {
            match &g.driver {
                DriverStatus::Ready { .. } => self.log.info("가상 HID 드라이버(usbip) 정상"),
                DriverStatus::NotInstalled { detail } => self.log.error(format!("usbip-win2가 설치되어 있지 않습니다: {detail}")),
                DriverStatus::Error { detail } => self.log.error(format!("가상 HID 드라이버 오류: {detail}")),
            }
        }

        let (reachable, tablet_error, remote, latency) = match g.probe {
            Ok(p) => {
                let remote = p.devices.into_iter().find(|d| d.busid == usbip::BUSID);
                (true, None, remote, Some(p.latency_ms))
            }
            Err(e) => (false, Some(e), None, None),
        };
        if reachable != self.status.tablet_reachable && !host.is_empty() {
            if reachable {
                self.log.info(format!("태블릿 응답 확인: {host}:{}", self.settings.port));
            } else if let Some(e) = &tablet_error {
                self.log.warn(e.clone());
            }
        }
        if let Some(ms) = latency {
            self.latency_history.push(ms);
            if self.latency_history.len() > HISTORY {
                self.latency_history.remove(0);
            }
            if ms > 50.0 {
                self.log.warn(format!("지연 시간이 깁니다: {ms:.0} ms. 태블릿 Wi-Fi 절전 모드를 확인하세요"));
            }
        }

        // Link state.
        let was_connected = self.status.link == LinkState::Connected;
        let mut reconnect = false;
        let (link, detail) = if attached {
            if !was_connected {
                self.connected_since = Some(now_ms());
                self.last_error = None;
            }
            (LinkState::Connected, None)
        } else {
            if was_connected {
                self.connected_since = None;
                if self.want_connected {
                    self.log.error("연결이 끊겼습니다");
                }
            }
            if self.connecting {
                (LinkState::Connecting, Some("연결하는 중".to_string()))
            } else if self.want_connected {
                if self.settings.auto_reconnect && reachable && matches!(g.driver, DriverStatus::Ready { .. }) {
                    reconnect = true;
                    (LinkState::Connecting, Some("다시 연결하는 중".to_string()))
                } else {
                    let why = self.last_error.clone().or(tablet_error.clone()).unwrap_or_else(|| "연결이 끊겼습니다".into());
                    (LinkState::Error, Some(why))
                }
            } else {
                (LinkState::Disconnected, None)
            }
        };

        let dev = |present: bool| match (present, attached) {
            (true, true) => DeviceState::Active,
            (true, false) => DeviceState::Available,
            (false, _) => DeviceState::Missing,
        };
        self.status = Status {
            version: env!("CARGO_PKG_VERSION"),
            link,
            link_detail: detail,
            connected_since: self.connected_since,
            host,
            port: self.settings.port,
            tailscale: g.tailscale,
            driver: g.driver,
            tablet_reachable: reachable,
            tablet_error,
            keyboard: dev(remote.as_ref().is_some_and(|r| r.has_keyboard)),
            mouse: dev(remote.as_ref().is_some_and(|r| r.has_mouse)),
            remote,
            latency_ms: latency,
            latency_history: self.latency_history.clone(),
            warnings: 0,
            errors: 0,
        };
        self.publish_counts();
        reconnect
    }

    fn publish_counts(&mut self) {
        self.status.warnings = self.log.count(Level::Warn);
        self.status.errors = self.log.count(Level::Error);
    }

    // ------------------------------------------------------------------ actions

    /// First half of Connect: checks and marks the state. Returns the usbip
    /// program and host to run `attach` with, outside the lock.
    pub fn begin_connect(&mut self) -> Result<(String, String), String> {
        if let Err(e) = self.settings.validate() {
            self.log.error(e.clone());
            self.publish_counts();
            return Err(e);
        }
        if let DriverStatus::NotInstalled { .. } = self.status.driver {
            let e = "usbip-win2가 설치되어 있지 않아 연결할 수 없습니다".to_string();
            self.log.error(e.clone());
            self.publish_counts();
            return Err(e);
        }
        self.want_connected = true;
        self.connecting = true;
        self.status.link = LinkState::Connecting;
        self.status.link_detail = Some("연결하는 중".into());
        self.log.info(format!("연결 시도: {}:{}", self.settings.host, self.settings.port));
        Ok((self.usbip(), self.settings.host.clone()))
    }

    pub fn finish_connect(&mut self, result: Result<(), String>) {
        self.connecting = false;
        match result {
            Ok(()) => {
                self.last_error = None;
                self.log.info(format!("연결됨: {}:{} (busid {})", self.settings.host, self.settings.port, usbip::BUSID));
            }
            Err(e) => {
                let msg = format!("연결 실패: {e}");
                self.log.error(msg.clone());
                self.last_error = Some(msg.clone());
                self.status.link = LinkState::Error;
                self.status.link_detail = Some(msg);
            }
        }
        self.publish_counts();
    }

    /// First half of Disconnect: returns the usbip ports to detach.
    pub fn begin_disconnect(&mut self) -> (String, Vec<String>) {
        self.want_connected = false;
        self.connecting = false;
        self.last_error = None;
        let ports = match &self.status.driver {
            DriverStatus::Ready { attached } => attached
                .iter()
                .filter(|a| a.host == self.settings.host && a.busid == usbip::BUSID)
                .map(|a| a.port.clone())
                .collect(),
            _ => vec![],
        };
        (self.usbip(), ports)
    }

    pub fn finish_disconnect(&mut self, results: Vec<Result<(), String>>) {
        let errors: Vec<String> = results.into_iter().filter_map(Result::err).collect();
        if errors.is_empty() {
            self.log.info("연결을 해제했습니다");
            self.status.link = LinkState::Disconnected;
            self.status.link_detail = None;
            self.connected_since = None;
        } else {
            for e in errors {
                self.log.error(format!("연결 해제 실패: {e}"));
            }
        }
        self.publish_counts();
    }
}

pub struct Gathered {
    pub tailscale: TailscaleStatus,
    pub driver: DriverStatus,
    pub probe: Result<usbip::Probe, String>,
}

/// Runs one full refresh, plus an automatic reconnect if needed. Slow work
/// happens without holding the lock so the UI stays responsive.
pub fn refresh(ctrl: &Arc<Mutex<Controller>>) {
    let (runner, settings) = {
        let c = ctrl.lock().unwrap();
        (c.runner(), c.settings().clone())
    };
    let g = Controller::gather(runner.as_ref(), &settings);
    let reconnect = ctrl.lock().unwrap().apply(g);
    if reconnect {
        let _ = connect(ctrl);
    }
}

pub fn connect(ctrl: &Arc<Mutex<Controller>>) -> Result<(), String> {
    let (program, host) = ctrl.lock().unwrap().begin_connect()?;
    let runner = ctrl.lock().unwrap().runner();
    let result = usbip::attach(runner.as_ref(), &program, &host);
    let out = result.clone();
    ctrl.lock().unwrap().finish_connect(result);
    refresh_after_action(ctrl);
    out
}

pub fn disconnect(ctrl: &Arc<Mutex<Controller>>) -> Result<(), String> {
    let (program, ports) = ctrl.lock().unwrap().begin_disconnect();
    let runner = ctrl.lock().unwrap().runner();
    let results: Vec<_> = ports.iter().map(|p| usbip::detach(runner.as_ref(), &program, p)).collect();
    let first_err = results.iter().find_map(|r| r.clone().err());
    ctrl.lock().unwrap().finish_disconnect(results);
    refresh_after_action(ctrl);
    first_err.map_or(Ok(()), Err)
}

fn refresh_after_action(ctrl: &Arc<Mutex<Controller>>) {
    let (runner, settings) = {
        let c = ctrl.lock().unwrap();
        (c.runner(), c.settings().clone())
    };
    let g = Controller::gather(runner.as_ref(), &settings);
    ctrl.lock().unwrap().apply(g);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::runner::Output;
    use crate::backend::usbip::Probe;
    use std::sync::Mutex as StdMutex;

    /// Fake usbip/tailscale that keeps an "attached" flag like the real tools.
    struct FakeTools {
        attached: StdMutex<bool>,
        fail_attach: bool,
        calls: StdMutex<Vec<String>>,
    }

    impl FakeTools {
        fn new(fail_attach: bool) -> Arc<Self> {
            Arc::new(Self { attached: StdMutex::new(false), fail_attach, calls: StdMutex::new(vec![]) })
        }
    }

    impl Runner for FakeTools {
        fn run(&self, program: &str, args: &[&str]) -> Result<Output, String> {
            self.calls.lock().unwrap().push(format!("{program} {}", args.join(" ")));
            let ok = |s: &str| Ok(Output { success: true, stdout: s.into(), stderr: String::new() });
            match args.first().copied() {
                Some("status") => ok(r#"{"BackendState":"Running","Self":{"TailscaleIPs":["100.64.0.2"]},"Peer":{}}"#),
                Some("port") => {
                    if *self.attached.lock().unwrap() {
                        ok("Port 00: <Port in Use> at Full Speed(12Mbps)\n  -> usbip://127.0.0.1:3240/1-1\n")
                    } else {
                        ok("Imported USB devices\n")
                    }
                }
                Some("attach") if self.fail_attach => {
                    Ok(Output { success: false, stdout: String::new(), stderr: "usbip: error: import device".into() })
                }
                Some("attach") => {
                    *self.attached.lock().unwrap() = true;
                    ok("")
                }
                Some("detach") => {
                    *self.attached.lock().unwrap() = false;
                    ok("")
                }
                _ => Err("unknown".into()),
            }
        }
    }

    fn settings() -> Settings {
        Settings { host: "127.0.0.1".into(), ..Settings::default() }
    }

    fn gathered(tools: &FakeTools, s: &Settings, reachable: bool) -> Gathered {
        let remote = RemoteDevice { busid: "1-1".into(), vendor: 0x1209, product: 1, has_keyboard: true, has_mouse: true };
        Gathered {
            tailscale: tailscale::query(tools, &s.host),
            driver: usbip::driver_status(tools, "usbip"),
            probe: if reachable { Ok(Probe { latency_ms: 4.0, devices: vec![remote] }) } else { Err("timeout".into()) },
        }
    }

    #[test]
    fn connect_then_disconnect() {
        let tools = FakeTools::new(false);
        let s = settings();
        let mut c = Controller::new(tools.clone(), s.clone());
        c.apply(gathered(&tools, &s, true));
        assert_eq!(c.status().link, LinkState::Disconnected);
        assert_eq!(c.status().keyboard, DeviceState::Available);

        let (prog, host) = c.begin_connect().unwrap();
        assert_eq!(c.status().link, LinkState::Connecting);
        c.finish_connect(usbip::attach(tools.as_ref(), &prog, &host));
        c.apply(gathered(&tools, &s, true));
        let st = c.status();
        assert_eq!(st.link, LinkState::Connected);
        assert_eq!(st.mouse, DeviceState::Active);
        assert!(st.connected_since.is_some());

        let (prog, ports) = c.begin_disconnect();
        assert_eq!(ports, vec!["0".to_string()]);
        let r = ports.iter().map(|p| usbip::detach(tools.as_ref(), &prog, p)).collect();
        c.finish_disconnect(r);
        c.apply(gathered(&tools, &s, true));
        assert_eq!(c.status().link, LinkState::Disconnected);
        assert!(tools.calls.lock().unwrap().iter().any(|c| c == "usbip detach -p 0"));
    }

    #[test]
    fn failed_attach_is_an_error_with_reason() {
        let tools = FakeTools::new(true);
        let s = Settings { auto_reconnect: false, ..settings() };
        let mut c = Controller::new(tools.clone(), s.clone());
        c.apply(gathered(&tools, &s, true));
        let (prog, host) = c.begin_connect().unwrap();
        c.finish_connect(usbip::attach(tools.as_ref(), &prog, &host));
        c.apply(gathered(&tools, &s, true));
        let st = c.status();
        assert_eq!(st.link, LinkState::Error);
        assert!(st.link_detail.unwrap().contains("import device"));
        assert!(st.errors >= 1);
    }

    #[test]
    fn dropped_link_triggers_auto_reconnect() {
        let tools = FakeTools::new(false);
        let s = settings();
        let mut c = Controller::new(tools.clone(), s.clone());
        c.apply(gathered(&tools, &s, true));
        let (prog, host) = c.begin_connect().unwrap();
        c.finish_connect(usbip::attach(tools.as_ref(), &prog, &host));
        c.apply(gathered(&tools, &s, true));
        assert_eq!(c.status().link, LinkState::Connected);

        *tools.attached.lock().unwrap() = false; // the tablet went away and came back
        let reconnect = c.apply(gathered(&tools, &s, true));
        assert!(reconnect);
        assert_eq!(c.status().link, LinkState::Connecting);
    }

    #[test]
    fn unreachable_tablet_shows_error() {
        let tools = FakeTools::new(false);
        let s = Settings { auto_reconnect: true, ..settings() };
        let mut c = Controller::new(tools.clone(), s.clone());
        c.apply(gathered(&tools, &s, true));
        c.begin_connect().unwrap();
        c.finish_connect(Ok(()));
        let reconnect = c.apply(gathered(&tools, &s, false));
        assert!(!reconnect, "no reconnect while the tablet does not answer");
        assert_eq!(c.status().link, LinkState::Error);
        assert_eq!(c.status().keyboard, DeviceState::Missing);
    }

    #[test]
    fn connect_requires_host() {
        let tools = FakeTools::new(false);
        let mut c = Controller::new(tools, Settings::default());
        assert!(c.begin_connect().is_err());
        assert_eq!(c.status().errors, 1);
    }

    #[test]
    fn real_probe_against_hidway_core_server() {
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let (tx, _rx) = std::sync::mpsc::channel();
        hidway_core::usbip::spawn_acceptor(listener, tx);
        let p = usbip::probe("127.0.0.1", port, PROBE_TIMEOUT).unwrap();
        assert_eq!(p.devices.len(), 1);
        assert!(p.devices[0].has_keyboard && p.devices[0].has_mouse);
    }

}
