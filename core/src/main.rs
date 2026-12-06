//! `btrelay` command line tool for the proof of concept.
//!
//! Runs on the phone through `adb shell` (the same shell uid Shizuku uses):
//!
//!   btrelay list                          list input devices
//!   btrelay serve [options] [eventN ...]  export devices over USB/IP
//!
//! serve options:
//!   --port N        TCP port (default 3240)
//!   --scale X       mouse motion multiplier (default 1.0)
//!   --pc-dpi N --bt-dpi N   compute the multiplier from two DPI values
//!   --no-grab       do not take devices exclusively
//!   --demo          no input device: move the pointer in a square, for testing the PC side
//!
//! With no devices given, serve uses every Bluetooth keyboard and mouse found.

use std::net::TcpListener;
use std::path::PathBuf;
use std::sync::mpsc::{self, Sender};
use std::thread;
use std::time::Duration;

use btrelay_core::evdev::{self, DeviceKind, EventReader};
use btrelay_core::hid::{InputEvent, Translator, EV_REL, EV_SYN, REL_X, REL_Y, SYN_REPORT};
use btrelay_core::usbip::{self, Device, DeviceIdentity, Msg, Status};

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    match args.first().map(String::as_str) {
        Some("list") => list(),
        Some("serve") => serve(&args[1..]),
        _ => {
            eprintln!("usage: btrelay list | btrelay serve [--port N] [--scale X | --pc-dpi N --bt-dpi N] [--no-grab] [--demo] [/dev/input/eventN ...]");
            std::process::exit(2);
        }
    }
}

fn list() {
    let devices = evdev::list_devices();
    if devices.is_empty() {
        println!("no readable input devices (permission denied or none present)");
    }
    for d in devices {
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
    devices: Vec<PathBuf>,
}

fn parse(args: &[String]) -> Options {
    let mut o = Options { port: usbip::DEFAULT_PORT, scale: 1.0, grab: true, demo: false, devices: vec![] };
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
            p => o.devices.push(PathBuf::from(p)),
        }
    }
    if let (Some(pc), Some(bt)) = (pc_dpi, bt_dpi) {
        o.scale = Translator::scale_for(pc, bt, o.scale);
    }
    o
}

fn serve(args: &[String]) {
    let o = parse(args);

    let mut devices = o.devices.clone();
    let mut product = String::from("BT Relay Keyboard and Mouse");
    if devices.is_empty() && !o.demo {
        let found: Vec<_> = evdev::list_devices()
            .into_iter()
            .filter(|d| d.is_bluetooth() && d.kind != DeviceKind::Other)
            .collect();
        if found.is_empty() {
            eprintln!("no Bluetooth keyboard or mouse found; pass /dev/input/eventN or use --demo");
            std::process::exit(1);
        }
        if let Some(first) = found.first() {
            product = format!("{} via BT Relay", first.name);
        }
        devices = found.into_iter().map(|d| d.path).collect();
    }

    let listener = TcpListener::bind(("0.0.0.0", o.port)).unwrap_or_else(|e| {
        eprintln!("cannot listen on port {}: {e}", o.port);
        std::process::exit(1)
    });
    let (tx, rx) = mpsc::channel();
    usbip::spawn_acceptor(listener, tx.clone());

    for path in devices {
        spawn_reader(path, o.grab, tx.clone());
    }
    if o.demo {
        spawn_demo(tx.clone());
    }

    // Release held keys on Ctrl+C is not wired up in the PoC; the PC releases
    // keys itself when the connection drops.
    println!("scale {:.3}; on the PC run: usbip attach -r <phone ip> -b {}", o.scale, usbip::BUSID);
    let device = Device::new(Translator::new(o.scale), DeviceIdentity { product, serial: "0001".into() });
    let worker_tx = tx.clone();
    usbip::run_worker(rx, worker_tx, device, |s| match s {
        Status::Listening(a) => println!("listening on {a}"),
        Status::Attached(peer) => println!("attached by {peer}"),
        Status::Detached => println!("detached"),
        Status::Leds(l) => println!("leds: num={} caps={} scroll={}", l & 1, (l >> 1) & 1, (l >> 2) & 1),
    });
}

fn spawn_reader(path: PathBuf, grab: bool, tx: Sender<Msg>) {
    thread::spawn(move || loop {
        match EventReader::open(&path) {
            Ok(mut r) => {
                if grab {
                    match r.grab() {
                        Ok(()) => println!("{}: grabbed", path.display()),
                        Err(e) => println!("{}: grab failed ({e}); the phone will see input too", path.display()),
                    }
                }
                while let Ok(ev) = r.next_event() {
                    if tx.send(Msg::Input(ev)).is_err() {
                        return;
                    }
                }
                println!("{}: device gone, releasing keys and waiting", path.display());
                let _ = tx.send(Msg::ReleaseAll);
            }
            Err(e) => {
                println!("{}: {e}", path.display());
            }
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
