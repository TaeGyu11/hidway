//! End to end over a real TCP socket: list, import, enumerate, and receive a
//! mouse report produced by an injected input event.

use std::io::{Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc;
use std::thread;
use std::time::Duration;

use btrelay_core::hid::{InputEvent, Translator, EV_REL, EV_SYN, REL_X, SYN_REPORT};
use btrelay_core::usbip::{self, Device, DeviceIdentity, Msg};

fn op(stream: &mut TcpStream, code: u16, extra: &[u8]) {
    let mut b = vec![0x01, 0x11];
    b.extend_from_slice(&code.to_be_bytes());
    b.extend_from_slice(&[0; 4]);
    b.extend_from_slice(extra);
    stream.write_all(&b).unwrap();
}

fn submit(stream: &mut TcpStream, seq: u32, ep: u32, setup: [u8; 8], len: u32) {
    let mut b = Vec::new();
    for v in [1u32, seq, 0x10001, 1, ep, 0, len, 0, 0, 0] {
        b.extend_from_slice(&v.to_be_bytes());
    }
    b.extend_from_slice(&setup);
    stream.write_all(&b).unwrap();
}

fn read_ret(stream: &mut TcpStream) -> (u32, i32, Vec<u8>) {
    let mut h = [0u8; 48];
    stream.read_exact(&mut h).unwrap();
    let be = |i: usize| u32::from_be_bytes([h[i], h[i + 1], h[i + 2], h[i + 3]]);
    let mut data = vec![0u8; be(24) as usize];
    stream.read_exact(&mut data).unwrap();
    (be(4), be(20) as i32, data)
}

#[test]
fn list_import_and_receive_mouse_report() {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let addr = listener.local_addr().unwrap();
    let (tx, rx) = mpsc::channel();
    usbip::spawn_acceptor(listener, tx.clone());
    let worker_tx = tx.clone();
    thread::spawn(move || {
        usbip::run_worker(rx, worker_tx, Device::new(Translator::new(2.0), DeviceIdentity::default()), |_| {})
    });

    // DEVLIST on its own connection.
    let mut c = TcpStream::connect(addr).unwrap();
    op(&mut c, 0x8005, &[]);
    let mut head = [0u8; 12];
    c.read_exact(&mut head).unwrap();
    assert_eq!(&head[2..4], &[0x00, 0x05]);
    assert_eq!(u32::from_be_bytes([head[8], head[9], head[10], head[11]]), 1);

    // IMPORT 1-1.
    let mut c = TcpStream::connect(addr).unwrap();
    c.set_read_timeout(Some(Duration::from_secs(5))).unwrap();
    let mut busid = [0u8; 32];
    busid[..3].copy_from_slice(b"1-1");
    op(&mut c, 0x8003, &busid);
    let mut rep = [0u8; 8 + 312];
    c.read_exact(&mut rep).unwrap();
    assert_eq!(&rep[4..8], &[0; 4], "import status ok");

    // Device descriptor.
    submit(&mut c, 1, 0, [0x80, 0x06, 0, 1, 0, 0, 18, 0], 18);
    let (seq, status, data) = read_ret(&mut c);
    assert_eq!((seq, status, data.len()), (1, 0, 18));
    assert_eq!(&data[8..12], &[0x09, 0x12, 0x01, 0x00]); // VID 1209, PID 0001

    // Queue a mouse URB, then move the mouse by 3 at scale 2.0.
    submit(&mut c, 2, 2, [0; 8], 8);
    thread::sleep(Duration::from_millis(50)); // let the attach and URB land first
    for ev in [InputEvent::new(EV_REL, REL_X, 3), InputEvent::new(EV_SYN, SYN_REPORT, 0)] {
        tx.send(Msg::Input(ev)).unwrap();
    }
    let (seq, status, data) = read_ret(&mut c);
    assert_eq!((seq, status), (2, 0));
    assert_eq!(i16::from_le_bytes([data[1], data[2]]), 6);

    tx.send(Msg::Shutdown).unwrap();
}
