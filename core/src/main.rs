//! `hidway` command line tool for the proof of concept.
//!
//! Runs on the phone through `adb shell` (the same shell uid Shizuku uses):
//!
//!   hidway list                          list input devices
//!   hidway serve [options] [eventN ...]  export devices over USB/IP
//!
//! serve options:
//!   --port N        TCP port (default 3240)
//!   --scale X       mouse motion multiplier (default 1.0)
//!   --pc-dpi N --bt-dpi N   compute the multiplier from two DPI values
//!   --no-grab       do not take devices exclusively
//!   --demo          no input device: move the pointer in a square, for testing the PC side
//!   --wait          keep running when no device is found and pick up devices that appear later
//!   --json          print progress as one JSON object per line (used by the Android app)
//!
//! `hidway list --json` prints one JSON object per input device.
//!
//! With no devices given, serve uses every Bluetooth keyboard and mouse found.

use std::collections::HashSet;
use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Sender};
use std::sync::{Arc, Mutex};
use std::thread;
use std::time::Duration;

use hidway_core::evdev::{self, DeviceInfo, DeviceKind, EventReader};
use hidway_core::hid::{InputEvent, Translator, EV_REL, EV_SYN, REL_X, REL_Y, SYN_REPORT};
use hidway_core::report::{quote, Event};
use hidway_core::usbip::{self, Device, DeviceIdentity, Msg, Status};

static JSON: AtomicBool = AtomicBool::new(false);

fn emit(e: Event) {
    if JSON.load(Ordering::Relaxed) {
        println!("{}", e.to_json());
    } else {
        println!("{}", e.to_text());
    }
}

fn kind_name(k: DeviceKind) -> &'static str {
    match k {
        DeviceKind::Keyboard => "keyboard",
        DeviceKind::Mouse => "mouse",
        DeviceKind::Combo => "combo",
        DeviceKind::Other => "other",
    }
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("list") => list(args.iter().any(|a| a == "--json")),
        Some("serve") => serve(&args[1..]),
        _ => {
            eprintln!("usage: hidway list | hidway serve [--port N] [--scale X | --pc-dpi N --bt-dpi N] [--no-grab] [--demo] [--wait] [--json] [/dev/input/eventN ...]");
            std::process::exit(2);
        }
    }
}

fn list(json: bool) {
    let devices = evdev::list_devices();
    if devices.is_empty() && !json {
        println!("no readable input devices (permission denied or none present)");
    }
    for d in devices {
        if json {
            println!(
                "{{\"path\":{},\"name\":{},\"bus\":{},\"vendor\":{},\"product\":{},\"kind\":\"{}\",\"bluetooth\":{}}}",
                quote(&d.path.display().to_string()),
                quote(&d.name),
                d.bus,
                d.vendor,
                d.product,
                kind_name(d.kind),
                d.is_bluetooth()
            );
            continue;
        }
        println!(
            "{}  bus={:04x} {:04x}:{:04x}  {:?}{}  \"{}\"",
            d.path.display(),
            d.bus,
            d.vendor,
            d.product,
            d.kind,
            if d.is_bluetooth() { " (bluetooth)" } else { "" },
            d.name
        );
    }
}

struct Options {
    port: u16,
    scale: f64,
    grab: bool,
    demo: bool,
    wait: bool,
    devices: Vec<PathBuf>,
}

fn parse(args: &[String]) -> Options {
    let mut o = Options { port: usbip::DEFAULT_PORT, scale: 1.0, grab: true, demo: false, wait: false, devices: vec![] };
    let (mut pc_dpi, mut bt_dpi) = (None, None);
    let mut it = args.iter();
    let num = |v: Option<&String>, flag: &str| -> f64 {
        v.and_then(|s| s.parse().ok()).unwrap_or_else(|| {
            eprintln!("{flag} needs a number");
            std::process::exit(2)
        })
    };
    while let Some(a) = it.next() {
        match a.as_str() {
            "--port" => o.port = num(it.next(), "--port") as u16,
            "--scale" => o.scale = num(it.next(), "--scale"),
            "--pc-dpi" => pc_dpi = Some(num(it.next(), "--pc-dpi")),
            "--bt-dpi" => bt_dpi = Some(num(it.next(), "--bt-dpi")),
            "--no-grab" => o.grab = false,
            "--demo" => o.demo = true,
            "--wait" => o.wait = true,
            "--json" => JSON.store(true, Ordering::Relaxed),
            p => o.devices.push(PathBuf::from(p)),
        }
    }
    if let (Some(pc), Some(bt)) = (pc_dpi, bt_dpi) {
        o.scale = Translator::scale_for(pc, bt, o.scale);
    }
    o
}

fn bluetooth_inputs() -> Vec<DeviceInfo> {
    evdev::list_devices()
        .into_iter()
        .filter(|d| d.is_bluetooth() && d.kind != DeviceKind::Other)
        .collect()
}

fn fail(message: String) -> ! {
    emit(Event::Error { message });
    std::process::exit(1)
}

fn serve(args: &[String]) {
    let o = parse(args);
    emit(Event::Start { version: env!("CARGO_PKG_VERSION").into(), port: o.port, scale: o.scale });

    let mut devices: Vec<DeviceInfo> = o
        .devices
        .iter()
        .map(|p| {
            evdev::probe(p).unwrap_or_else(|_| DeviceInfo {
                path: p.clone(),
                name: String::new(),
                bus: 0,
                vendor: 0,
                product: 0,
                kind: DeviceKind::Other,
            })
        })
        .collect();
    let watch = o.devices.is_empty() && !o.demo;
    if watch {
        devices = bluetooth_inputs();
        if devices.is_empty() && !o.wait {
            fail("no Bluetooth keyboard or mouse found; pass /dev/input/eventN or use --demo".into());
        }
    }
    let product = match devices.first() {
        Some(first) if watch => format!("{} via HIDway", first.name),
        _ => String::from("HIDway Keyboard and Mouse"),
    };

    let listener = TcpListener::bind(("0.0.0.0", o.port))
        .unwrap_or_else(|e| fail(format!("cannot listen on port {}: {e}", o.port)));
    if let Ok(addr) = listener.local_addr() {
        emit(Event::Listening { addr: addr.to_string() });
    }
    let (tx, rx) = mpsc::channel();
    usbip::spawn_acceptor(listener, tx.clone());

    let active: Arc<Mutex<HashSet<PathBuf>>> = Arc::default();
    for d in devices {
        active.lock().unwrap().insert(d.path.clone());
        spawn_reader(d, o.grab, !o.wait, tx.clone(), active.clone());
    }
    if watch && o.wait {
        spawn_scanner(o.grab, tx.clone(), active.clone());
    }
    if o.demo {
        spawn_demo(tx.clone());
    }

    // Release held keys on Ctrl+C is not wired up in the PoC; the PC releases
    // keys itself when the connection drops.
    let device = Device::new(Translator::new(o.scale), DeviceIdentity { product, serial: "0001".into() });
    let worker_tx = tx.clone();
    usbip::run_worker(rx, worker_tx, device, |s| match s {
        Status::Listening(addr) => emit(Event::Listening { addr }),
        Status::Attached(peer) => emit(Event::Attached { peer }),
        Status::Detached => emit(Event::Detached),
        Status::Leds(l) => emit(Event::Leds { num: l & 1 != 0, caps: l & 2 != 0, scroll: l & 4 != 0 }),
    });
}

fn device_event(d: &DeviceInfo, state: &str, detail: String) -> Event {
    Event::Device {
        path: d.path.display().to_string(),
        name: d.name.clone(),
        kind: kind_name(d.kind).into(),
        state: state.into(),
        detail,
    }
}

/// Looks for Bluetooth keyboards and mice that appear after start (`--wait`).
fn spawn_scanner(grab: bool, tx: Sender<Msg>, active: Arc<Mutex<HashSet<PathBuf>>>) {
    thread::spawn(move || {
        let mut announced = false;
        let mut watch = evdev::InputDirWatch::new();
        loop {
            let found = bluetooth_inputs();
            if found.is_empty() && active.lock().unwrap().is_empty() && !announced {
                emit(Event::Waiting { detail: "waiting for a Bluetooth keyboard or mouse".into() });
                announced = true;
            }
            for d in found {
                if active.lock().unwrap().insert(d.path.clone()) {
                    announced = false;
                    spawn_reader(d, grab, false, tx.clone(), active.clone());
                }
            }
            // A new keyboard or mouse must be grabbed before it can type into
            // other apps (for example a remote streaming client), so react
            // to /dev/input changes at once and poll only as a fallback.
            if watch.wait(Duration::from_secs(2)) {
                // Let the device finish registering its capabilities.
                thread::sleep(Duration::from_millis(30));
            }
        }
    });
}

/// Reads one device. With `retry`, keeps reopening the same node forever (the
/// PoC behaviour); otherwise gives the node back to the scanner when it goes away.
fn spawn_reader(info: DeviceInfo, grab: bool, retry: bool, tx: Sender<Msg>, active: Arc<Mutex<HashSet<PathBuf>>>) {
    thread::spawn(move || loop {
        match EventReader::open(&info.path) {
            Ok(mut r) => {
                let mut state = "open";
                let mut detail = String::new();
                if grab {
                    match r.grab() {
                        Ok(()) => state = "grabbed",
                        Err(e) => {
                            state = "grab_failed";
                            detail = format!("{e}; the phone will see input too");
                        }
                    }
                }
                emit(device_event(&info, state, detail));
                while let Ok(ev) = r.next_event() {
                    if tx.send(Msg::Input(ev)).is_err() {
                        return;
                    }
                }
                emit(device_event(&info, "gone", "device gone, keys released".into()));
                let _ = tx.send(Msg::ReleaseAll);
            }
            Err(e) => {
                emit(device_event(&info, "error", e.to_string()));
                if !retry {
                    // Do not let the scanner reopen a broken node every 2 s.
                    thread::sleep(Duration::from_secs(10));
                }
            }
        }
        if !retry {
            active.lock().unwrap().remove(&info.path);
            return;
        }
        // Bluetooth devices come back under the same node after reconnecting
        // in most cases; retry until they do.
        thread::sleep(Duration::from_secs(2));
    });
}

fn spawn_demo(tx: Sender<Msg>) {
    thread::spawn(move || {
        let steps = [(4, 0), (0, 4), (-4, 0), (0, -4)];
        loop {
            for (dx, dy) in steps {
                for _ in 0..50 {
                    for ev in [
                        InputEvent::new(EV_REL, REL_X, dx),
                        InputEvent::new(EV_REL, REL_Y, dy),
                        InputEvent::new(EV_SYN, SYN_REPORT, 0),
                    ] {
                        if tx.send(Msg::Input(ev)).is_err() {
                            return;
                        }
                    }
                    thread::sleep(Duration::from_millis(10));
                }
            }
        }
    });
}
