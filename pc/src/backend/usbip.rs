//! USB/IP client side: asks the tablet directly over TCP what it exports,
//! and drives the installed `usbip` tool (usbip-win2 on Windows) to attach
//! and detach the virtual keyboard and mouse.

use std::io::{Read, Write};
use std::net::{TcpStream, ToSocketAddrs};
use std::time::{Duration, Instant};

use serde::Serialize;

use super::runner::Runner;

pub const BUSID: &str = "1-1";
const OP_REQ_DEVLIST: u16 = 0x8005;
const OP_REP_DEVLIST: u16 = 0x0005;

/// What the tablet's HIDway server exports, read from OP_REP_DEVLIST.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct RemoteDevice {
    pub busid: String,
    pub vendor: u16,
    pub product: u16,
    pub has_keyboard: bool,
    pub has_mouse: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Probe {
    /// TCP connect time to the tablet, in milliseconds.
    pub latency_ms: f64,
    pub devices: Vec<RemoteDevice>,
}

/// Connects to `host:port`, measures the connect time and lists exported devices.
pub fn probe(host: &str, port: u16, timeout: Duration) -> Result<Probe, String> {
    let addr = (host, port)
        .to_socket_addrs()
        .map_err(|e| format!("주소를 찾을 수 없습니다 ({host}): {e}"))?
        .next()
        .ok_or_else(|| format!("주소를 찾을 수 없습니다: {host}"))?;
    let start = Instant::now();
    let mut s = TcpStream::connect_timeout(&addr, timeout).map_err(|e| format!("태블릿에 연결할 수 없습니다 ({addr}): {e}"))?;
    let latency_ms = start.elapsed().as_secs_f64() * 1000.0;
    s.set_read_timeout(Some(timeout)).ok();
    s.set_write_timeout(Some(timeout)).ok();

    let mut req = Vec::with_capacity(8);
    req.extend_from_slice(&0x0111u16.to_be_bytes());
    req.extend_from_slice(&OP_REQ_DEVLIST.to_be_bytes());
    req.extend_from_slice(&0u32.to_be_bytes());
    s.write_all(&req).map_err(|e| format!("요청 전송 실패: {e}"))?;

    let mut buf = Vec::new();
    s.read_to_end(&mut buf).map_err(|e| format!("응답 수신 실패: {e}"))?;
    let devices = parse_devlist(&buf)?;
    Ok(Probe { latency_ms, devices })
}

fn be16(b: &[u8], at: usize) -> u16 {
    u16::from_be_bytes([b[at], b[at + 1]])
}
fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

pub fn parse_devlist(b: &[u8]) -> Result<Vec<RemoteDevice>, String> {
    const DEVICE_LEN: usize = 312;
    let bad = || "USB/IP 서버 응답이 올바르지 않습니다".to_string();
    if b.len() < 12 || be16(b, 2) != OP_REP_DEVLIST {
        return Err(bad());
    }
    if be32(b, 4) != 0 {
        return Err("USB/IP 서버가 장치 목록 요청을 거부했습니다".into());
    }
    let n = be32(b, 8) as usize;
    let mut at = 12;
    let mut out = Vec::new();
    for _ in 0..n.min(64) {
        if b.len() < at + DEVICE_LEN {
            return Err(bad());
        }
        let d = &b[at..at + DEVICE_LEN];
        let busid_raw = &d[256..288];
        let end = busid_raw.iter().position(|&c| c == 0).unwrap_or(32);
        let busid = String::from_utf8_lossy(&busid_raw[..end]).into_owned();
        let num_if = d[311] as usize;
        at += DEVICE_LEN;
        if b.len() < at + num_if * 4 {
            return Err(bad());
        }
        let ifaces = &b[at..at + num_if * 4];
        at += num_if * 4;
        // HID class 3: protocol 1 = keyboard, 2 = mouse; HIDway's mouse uses
        // protocol 0, so any non-keyboard HID interface counts as the mouse.
        let hid: Vec<(u8, u8)> = ifaces.chunks(4).filter(|c| c[0] == 0x03).map(|c| (c[1], c[2])).collect();
        out.push(RemoteDevice {
            busid,
            vendor: be16(d, 300),
            product: be16(d, 302),
            has_keyboard: hid.iter().any(|&(_, p)| p == 1),
            has_mouse: hid.iter().any(|&(_, p)| p != 1),
        });
    }
    Ok(out)
}

/// Where usbip-win2 installs its CLI, else rely on PATH.
pub fn program(custom: &str) -> String {
    if !custom.trim().is_empty() {
        return custom.trim().to_string();
    }
    if cfg!(windows) {
        let default = r"C:\Program Files\USBip\usbip.exe";
        if std::path::Path::new(default).exists() {
            return default.to_string();
        }
    }
    "usbip".to_string()
}

#[derive(Debug, Clone, PartialEq, Serialize)]
#[serde(tag = "state", rename_all = "snake_case")]
pub enum DriverStatus {
    /// `usbip port` worked: the client and its virtual host controller are ready.
    Ready { attached: Vec<Attached> },
    /// The CLI could not be started (not installed).
    NotInstalled { detail: String },
    /// The CLI runs but reports an error (driver not loaded, needs admin, ...).
    Error { detail: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Attached {
    pub port: String,
    pub host: String,
    pub remote_port: u16,
    pub busid: String,
}

pub fn driver_status(runner: &dyn Runner, usbip: &str) -> DriverStatus {
    match runner.run(usbip, &["port"]) {
        Err(detail) => DriverStatus::NotInstalled { detail },
        Ok(out) if out.success => DriverStatus::Ready { attached: parse_port(&out.stdout) },
        Ok(out) => DriverStatus::Error { detail: explain(&out.error_line()) },
    }
}

/// Adds what to do for driver errors whose cause is known.
pub fn explain(error: &str) -> String {
    let e = error.to_ascii_lowercase();
    if e.contains("multiple instances of vhci") {
        return format!(
            "가상 HID 드라이버(VHCI)가 두 개 이상 설치되어 있습니다. 장치 관리자에서 \
             [보기 > 숨겨진 장치 표시]를 켜고 USBip VHCI 장치를 모두 제거한 뒤, \
             usbip-win2를 다시 설치하고 재부팅하세요. ({error})"
        );
    }
    if e.contains("vhci device not found") || e.contains("cannot open vhci") {
        return format!("가상 HID 드라이버(VHCI)를 찾을 수 없습니다. usbip-win2를 다시 설치하고 재부팅하세요. ({error})");
    }
    error.to_string()
}

/// Parses `usbip port` from Linux usbip and usbip-win2. Both print a
/// `Port NN:` line followed later by `-> usbip://host:port/busid`.
pub fn parse_port(text: &str) -> Vec<Attached> {
    let mut out = Vec::new();
    let mut current: Option<String> = None;
    for line in text.lines() {
        let t = line.trim();
        if let Some(rest) = t.strip_prefix("Port ") {
            current = rest.split(':').next().map(|p| p.trim().trim_start_matches('0').to_string())
                .map(|p| if p.is_empty() { "0".to_string() } else { p });
        } else if let Some(url) = t.split("usbip://").nth(1) {
            let Some(port) = current.clone() else { continue };
            let (addr, busid) = url.split_once('/').unwrap_or((url, ""));
            let (host, rport) = match addr.rsplit_once(':') {
                Some((h, p)) => (h.trim_matches(['[', ']']).to_string(), p.parse().unwrap_or(3240)),
                None => (addr.to_string(), 3240),
            };
            out.push(Attached { port, host, remote_port: rport, busid: busid.trim().to_string() });
        }
    }
    out
}

pub fn attach(runner: &dyn Runner, usbip: &str, host: &str) -> Result<(), String> {
    let out = runner.run(usbip, &["attach", "-r", host, "-b", BUSID])?;
    if out.success {
        Ok(())
    } else {
        Err(out.error_line())
    }
}

pub fn detach(runner: &dyn Runner, usbip: &str, port: &str) -> Result<(), String> {
    let out = runner.run(usbip, &["detach", "-p", port])?;
    if out.success {
        Ok(())
    } else {
        Err(out.error_line())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explains_duplicate_vhci_driver() {
        let d = explain("error: Multiple instances of VHCI device interface found.");
        assert!(d.contains("두 개 이상"), "{d}");
        assert!(d.contains("Multiple instances"), "keeps the original message: {d}");
        assert_eq!(explain("something else"), "something else");
    }

    #[test]
    fn parses_linux_usbip_port() {
        let text = "Imported USB devices\n====================\nPort 00: <Port in Use> at Full Speed(12Mbps)\n       unknown vendor : unknown product (1209:0001)\n       5-1 -> usbip://100.101.24.7:3240/1-1\n           -> remote bus/dev 001/001\n";
        assert_eq!(
            parse_port(text),
            vec![Attached { port: "0".into(), host: "100.101.24.7".into(), remote_port: 3240, busid: "1-1".into() }]
        );
    }

    #[test]
    fn parses_windows_style_port() {
        let text = "Imported USB devices\n====================\nPort 02: device in use at Full Speed(12Mbps)\n       HIDway Keyboard and Mouse (1209:0001)\n       -> usbip://192.168.219.118:3240/1-1\n";
        let a = parse_port(text);
        assert_eq!(a[0].port, "2");
        assert_eq!(a[0].host, "192.168.219.118");
    }

    #[test]
    fn empty_port_list() {
        assert!(parse_port("Imported USB devices\n====================\n").is_empty());
    }

    #[test]
    fn devlist_from_hidway_core() {
        // Same bytes hidway-core's server sends.
        let b = hidway_core::usbip::devlist_reply();
        let d = parse_devlist(&b).unwrap();
        assert_eq!(d.len(), 1);
        assert_eq!(d[0].busid, "1-1");
        assert_eq!((d[0].vendor, d[0].product), (0x1209, 0x0001));
        assert!(d[0].has_keyboard && d[0].has_mouse);
    }

    #[test]
    fn devlist_rejects_garbage() {
        assert!(parse_devlist(&[0, 1, 2]).is_err());
    }
}
