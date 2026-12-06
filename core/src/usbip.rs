//! USB/IP server (protocol 1.1.1) exporting one virtual composite HID device.
//!
//! A client such as Linux `usbip attach` or usbip-win2 on Windows attaches it,
//! and the PC then sees an ordinary USB keyboard and mouse.

use std::collections::VecDeque;
use std::io::{self, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::mpsc::{Receiver, Sender};
use std::thread;

use crate::descriptors::*;
use crate::hid::{InputEvent, Translator};

pub const USBIP_VERSION: u16 = 0x0111;
pub const DEFAULT_PORT: u16 = 3240;
pub const BUSID: &str = "1-1";
const BUSNUM: u32 = 1;
const DEVNUM: u32 = 1;
const SPEED_FULL: u32 = 2;

const OP_REQ_DEVLIST: u16 = 0x8005;
const OP_REP_DEVLIST: u16 = 0x0005;
const OP_REQ_IMPORT: u16 = 0x8003;
const OP_REP_IMPORT: u16 = 0x0003;

const CMD_SUBMIT: u32 = 1;
const CMD_UNLINK: u32 = 2;
const RET_SUBMIT: u32 = 3;
const RET_UNLINK: u32 = 4;

const DIR_IN: u32 = 1;
const EPIPE: i32 = -32;
const ECONNRESET: i32 = -104;

/// Names shown on the PC (device manager, `usbip list`).
#[derive(Debug, Clone)]
pub struct DeviceIdentity {
    pub product: String,
    pub serial: String,
}

impl Default for DeviceIdentity {
    fn default() -> Self {
        Self { product: "BT Relay Keyboard and Mouse".into(), serial: "0001".into() }
    }
}

// ---------------------------------------------------------------- wire format

fn put_u16(b: &mut Vec<u8>, v: u16) {
    b.extend_from_slice(&v.to_be_bytes());
}
fn put_u32(b: &mut Vec<u8>, v: u32) {
    b.extend_from_slice(&v.to_be_bytes());
}
fn put_fixed(b: &mut Vec<u8>, s: &str, len: usize) {
    let mut field = vec![0u8; len];
    let n = s.len().min(len - 1);
    field[..n].copy_from_slice(&s.as_bytes()[..n]);
    b.extend(field);
}
fn be32(b: &[u8], at: usize) -> u32 {
    u32::from_be_bytes([b[at], b[at + 1], b[at + 2], b[at + 3]])
}

/// The `usbip_usb_device` record used by both DEVLIST and IMPORT replies.
fn usb_device_record(out: &mut Vec<u8>) {
    put_fixed(out, "/sys/devices/platform/btrelay/usb1/1-1", 256);
    put_fixed(out, BUSID, 32);
    put_u32(out, BUSNUM);
    put_u32(out, DEVNUM);
    put_u32(out, SPEED_FULL);
    put_u16(out, VENDOR_ID);
    put_u16(out, PRODUCT_ID);
    put_u16(out, BCD_DEVICE);
    out.extend_from_slice(&[0, 0, 0]); // class, subclass, protocol (per interface)
    out.push(1); // bConfigurationValue
    out.push(1); // bNumConfigurations
    out.push(2); // bNumInterfaces
}

fn op_header(code: u16, status: u32) -> Vec<u8> {
    let mut b = Vec::new();
    put_u16(&mut b, USBIP_VERSION);
    put_u16(&mut b, code);
    put_u32(&mut b, status);
    b
}

pub fn devlist_reply() -> Vec<u8> {
    let mut b = op_header(OP_REP_DEVLIST, 0);
    put_u32(&mut b, 1);
    usb_device_record(&mut b);
    b.extend_from_slice(&[0x03, 0x01, 0x01, 0]); // interface 0: HID boot keyboard
    b.extend_from_slice(&[0x03, 0x00, 0x00, 0]); // interface 1: HID mouse
    b
}

pub fn import_reply(busid: &str) -> Vec<u8> {
    if busid != BUSID {
        return op_header(OP_REP_IMPORT, 1);
    }
    let mut b = op_header(OP_REP_IMPORT, 0);
    usb_device_record(&mut b);
    b
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Submit {
    pub seqnum: u32,
    pub direction: u32,
    pub ep: u32,
    pub length: u32,
    pub setup: [u8; 8],
    pub data: Vec<u8>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Command {
    Submit(Submit),
    Unlink { seqnum: u32, target: u32 },
}

/// Reads one URB-phase command (48-byte header plus OUT data).
pub fn read_command(r: &mut impl Read) -> io::Result<Command> {
    let mut h = [0u8; 48];
    r.read_exact(&mut h)?;
    let (cmd, seqnum, direction, ep) = (be32(&h, 0), be32(&h, 4), be32(&h, 12), be32(&h, 16));
    match cmd {
        CMD_SUBMIT => {
            let length = be32(&h, 24);
            let mut setup = [0u8; 8];
            setup.copy_from_slice(&h[40..48]);
            let mut data = Vec::new();
            if direction != DIR_IN && length > 0 {
                data = vec![0u8; length.min(4096) as usize];
                r.read_exact(&mut data)?;
            }
            Ok(Command::Submit(Submit { seqnum, direction, ep, length, setup, data }))
        }
        CMD_UNLINK => Ok(Command::Unlink { seqnum, target: be32(&h, 20) }),
        other => Err(io::Error::new(io::ErrorKind::InvalidData, format!("unknown usbip command {other:#x}"))),
    }
}

fn ret_submit(seqnum: u32, status: i32, data: &[u8]) -> Vec<u8> {
    let mut b = Vec::with_capacity(48 + data.len());
    for v in [RET_SUBMIT, seqnum, 0, 0, 0] {
        put_u32(&mut b, v);
    }
    put_u32(&mut b, status as u32);
    put_u32(&mut b, data.len() as u32); // actual_length
    put_u32(&mut b, 0); // start_frame
    put_u32(&mut b, 0); // number_of_packets
    put_u32(&mut b, 0); // error_count
    b.extend_from_slice(&[0u8; 8]);
    b.extend_from_slice(data);
    b
}

fn ret_unlink(seqnum: u32, status: i32) -> Vec<u8> {
    let mut b = Vec::with_capacity(48);
    for v in [RET_UNLINK, seqnum, 0, 0, 0] {
        put_u32(&mut b, v);
    }
    put_u32(&mut b, status as u32);
    b.extend_from_slice(&[0u8; 24]);
    b
}

// ---------------------------------------------------------------- device model

/// The virtual device: answers control requests and completes interrupt IN
/// URBs with reports from the translator.
pub struct Device {
    pub translator: Translator,
    identity: DeviceIdentity,
    keyboard_urbs: VecDeque<u32>,
    mouse_urbs: VecDeque<u32>,
    /// LED byte last sent by the PC (bit 0 Num, 1 Caps, 2 Scroll Lock).
    pub leds: u8,
}

impl Device {
    pub fn new(translator: Translator, identity: DeviceIdentity) -> Self {
        Self { translator, identity, keyboard_urbs: VecDeque::new(), mouse_urbs: VecDeque::new(), leds: 0 }
    }

    /// Handles one command. Returns the replies that can be sent now.
    pub fn handle(&mut self, cmd: Command) -> Vec<Vec<u8>> {
        match cmd {
            Command::Submit(s) => match (s.ep, s.direction) {
                (0, _) => vec![self.control(&s)],
                (1, DIR_IN) => {
                    self.keyboard_urbs.push_back(s.seqnum);
                    self.flush()
                }
                (2, DIR_IN) => {
                    self.mouse_urbs.push_back(s.seqnum);
                    self.flush()
                }
                _ => vec![ret_submit(s.seqnum, EPIPE, &[])],
            },
            Command::Unlink { seqnum, target } => {
                let mut found = false;
                for q in [&mut self.keyboard_urbs, &mut self.mouse_urbs] {
                    if let Some(i) = q.iter().position(|&s| s == target) {
                        q.remove(i);
                        found = true;
                    }
                }
                // ECONNRESET: unlinked before completion. 0: it had already completed.
                vec![ret_unlink(seqnum, if found { ECONNRESET } else { 0 })]
            }
        }
    }

    /// Feeds an input event and returns any URBs it completes.
    pub fn input(&mut self, ev: InputEvent) -> Vec<Vec<u8>> {
        self.translator.handle(ev);
        self.flush()
    }

    pub fn release_all(&mut self) -> Vec<Vec<u8>> {
        self.translator.release_all();
        self.flush()
    }

    /// Completes waiting interrupt URBs with whatever reports are ready.
    pub fn flush(&mut self) -> Vec<Vec<u8>> {
        let mut out = Vec::new();
        while !self.keyboard_urbs.is_empty() {
            let Some(r) = self.translator.next_keyboard_report() else { break };
            out.push(ret_submit(self.keyboard_urbs.pop_front().unwrap(), 0, &r));
        }
        while !self.mouse_urbs.is_empty() {
            let Some(r) = self.translator.next_mouse_report() else { break };
            out.push(ret_submit(self.mouse_urbs.pop_front().unwrap(), 0, &r));
        }
        out
    }

    /// Drops per-connection state when the PC goes away.
    pub fn disconnected(&mut self) {
        self.keyboard_urbs.clear();
        self.mouse_urbs.clear();
        self.translator.reset_queues();
    }

    fn control(&mut self, s: &Submit) -> Vec<u8> {
        let [request_type, request, value_lo, value_hi, index_lo, _index_hi, len_lo, len_hi] = s.setup;
        let w_length = u16::from_le_bytes([len_lo, len_hi]) as usize;
        let interface = index_lo;
        let reply: Option<Vec<u8>> = match (request_type, request) {
            // GET_STATUS
            (0x80..=0x82, 0x00) => Some(vec![0, 0]),
            // GET_DESCRIPTOR (standard, device)
            (0x80, 0x06) => match value_hi {
                0x01 => Some(device_descriptor().to_vec()),
                0x02 => Some(config_descriptor()),
                0x03 => string_descriptor(value_lo, &self.identity.product, &self.identity.serial),
                _ => None, // device qualifier etc.: full-speed only, so stall
            },
            // GET_DESCRIPTOR (standard, interface): HID report descriptor
            (0x81, 0x06) if value_hi == 0x22 => match interface {
                0 => Some(KEYBOARD_REPORT_DESC.to_vec()),
                1 => Some(MOUSE_REPORT_DESC.to_vec()),
                _ => None,
            },
            // GET_CONFIGURATION / GET_INTERFACE
            (0x80, 0x08) => Some(vec![1]),
            (0x81, 0x0a) => Some(vec![0]),
            // SET_ADDRESS, SET_CONFIGURATION, SET_FEATURE/CLEAR_FEATURE, SET_INTERFACE
            (0x00, 0x05 | 0x09 | 0x01 | 0x03) | (0x01 | 0x02, 0x01 | 0x03) | (0x01, 0x0b) => Some(vec![]),
            // HID class: GET_REPORT
            (0xa1, 0x01) => Some(match interface {
                0 => self.translator.keyboard_snapshot().to_vec(),
                _ => {
                    let mut r = vec![0u8; MOUSE_REPORT_LEN];
                    r[0] = self.translator.mouse_buttons();
                    r
                }
            }),
            // HID class: GET_IDLE / GET_PROTOCOL
            (0xa1, 0x02) => Some(vec![0]),
            (0xa1, 0x03) => Some(vec![1]),
            // HID class: SET_REPORT (keyboard LEDs), SET_IDLE, SET_PROTOCOL
            (0x21, 0x09) => {
                if interface == 0 {
                    if let Some(&b) = s.data.last() {
                        self.leds = b;
                    }
                }
                Some(vec![])
            }
            (0x21, 0x0a | 0x0b) => Some(vec![]),
            _ => None,
        };
        match reply {
            Some(mut data) => {
                if s.direction == DIR_IN {
                    data.truncate(w_length);
                    ret_submit(s.seqnum, 0, &data)
                } else {
                    let mut r = ret_submit(s.seqnum, 0, &[]);
                    // OUT transfers report how much was consumed.
                    r[24..28].copy_from_slice(&(s.data.len() as u32).to_be_bytes());
                    r
                }
            }
            None => ret_submit(s.seqnum, EPIPE, &[]),
        }
    }
}

// ---------------------------------------------------------------- server

/// Messages into the server's single worker thread.
pub enum Msg {
    Input(InputEvent),
    ReleaseAll,
    SetScale(f64),
    Attached(TcpStream),
    Usb(u64, Command),
    Closed(u64),
    Shutdown,
}

/// Status updates for the UI (the Android app shows these).
#[derive(Debug, Clone, PartialEq)]
pub enum Status {
    Listening(String),
    Attached(String),
    Detached,
    Leds(u8),
}

/// Handles the operation phase of one connection: answers DEVLIST, and
/// returns the stream if it was an IMPORT of our device.
fn op_phase(mut stream: TcpStream) -> io::Result<Option<TcpStream>> {
    let mut h = [0u8; 8];
    stream.read_exact(&mut h)?;
    let code = u16::from_be_bytes([h[2], h[3]]);
    match code {
        OP_REQ_DEVLIST => {
            stream.write_all(&devlist_reply())?;
            Ok(None)
        }
        OP_REQ_IMPORT => {
            let mut busid = [0u8; 32];
            stream.read_exact(&mut busid)?;
            let end = busid.iter().position(|&b| b == 0).unwrap_or(32);
            let busid = String::from_utf8_lossy(&busid[..end]).into_owned();
            stream.write_all(&import_reply(&busid))?;
            Ok((busid == BUSID).then_some(stream))
        }
        other => Err(io::Error::new(io::ErrorKind::InvalidData, format!("unknown op {other:#x}"))),
    }
}

/// Accepts connections forever, passing attached ones to the worker.
pub fn spawn_acceptor(listener: TcpListener, tx: Sender<Msg>) {
    thread::spawn(move || {
        for stream in listener.incoming().flatten() {
            let tx = tx.clone();
            thread::spawn(move || {
                let _ = stream.set_nodelay(true);
                if let Ok(Some(s)) = op_phase(stream) {
                    let _ = tx.send(Msg::Attached(s));
                }
            });
        }
    });
}

/// Runs the worker loop until `Msg::Shutdown`. Only one PC is attached at a
/// time; a new attach replaces the old one.
pub fn run_worker(rx: Receiver<Msg>, tx: Sender<Msg>, mut device: Device, mut on_status: impl FnMut(Status)) {
    let mut writer: Option<(u64, TcpStream)> = None;
    let mut next_id = 0u64;
    let mut leds = device.leds;

    for msg in rx {
        let replies = match msg {
            Msg::Input(ev) => device.input(ev),
            Msg::ReleaseAll => device.release_all(),
            Msg::SetScale(s) => {
                device.translator.set_scale(s);
                vec![]
            }
            Msg::Attached(stream) => {
                device.disconnected();
                let peer = stream.peer_addr().map(|a| a.to_string()).unwrap_or_default();
                next_id += 1;
                let id = next_id;
                if let Ok(mut reader) = stream.try_clone() {
                    let tx = tx.clone();
                    thread::spawn(move || {
                        while let Ok(cmd) = read_command(&mut reader) {
                            if tx.send(Msg::Usb(id, cmd)).is_err() {
                                return;
                            }
                        }
                        let _ = tx.send(Msg::Closed(id));
                    });
                    writer = Some((id, stream));
                    on_status(Status::Attached(peer));
                }
                vec![]
            }
            Msg::Usb(id, cmd) if writer.as_ref().is_some_and(|(w, _)| *w == id) => device.handle(cmd),
            Msg::Usb(..) => vec![],
            Msg::Closed(id) => {
                if writer.as_ref().is_some_and(|(w, _)| *w == id) {
                    writer = None;
                    device.disconnected();
                    on_status(Status::Detached);
                }
                vec![]
            }
            Msg::Shutdown => break,
        };

        if let Some((_, w)) = writer.as_mut() {
            let mut failed = false;
            for r in replies {
                if w.write_all(&r).is_err() {
                    failed = true;
                    break;
                }
            }
            if failed {
                writer = None;
                device.disconnected();
                on_status(Status::Detached);
            }
        } else if !replies.is_empty() {
            // Nobody attached: drop reports so they do not pile up.
            device.disconnected();
        }

        if device.leds != leds {
            leds = device.leds;
            on_status(Status::Leds(leds));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::hid::{EV_KEY, EV_SYN, SYN_REPORT};

    fn submit(seqnum: u32, ep: u32, direction: u32, setup: [u8; 8]) -> Command {
        Command::Submit(Submit { seqnum, direction, ep, length: 64, setup, data: vec![] })
    }

    fn status(r: &[u8]) -> i32 {
        be32(r, 20) as i32
    }

    #[test]
    fn devlist_has_one_device_with_two_interfaces() {
        let r = devlist_reply();
        assert_eq!(u16::from_be_bytes([r[2], r[3]]), OP_REP_DEVLIST);
        assert_eq!(be32(&r, 8), 1);
        // header 12 + device 312 + 2 interfaces * 4
        assert_eq!(r.len(), 12 + 312 + 8);
        assert_eq!(&r[12 + 256..12 + 259], b"1-1");
    }

    #[test]
    fn import_rejects_unknown_busid() {
        assert_eq!(be32(&import_reply("9-9"), 4), 1);
        assert_eq!(import_reply(BUSID).len(), 8 + 312);
    }

    #[test]
    fn command_round_trip() {
        let mut raw = Vec::new();
        for v in [CMD_SUBMIT, 7, 0x10001, DIR_IN, 0, 0, 18, 0, 0, 0] {
            put_u32(&mut raw, v);
        }
        raw.extend_from_slice(&[0x80, 0x06, 0x00, 0x01, 0, 0, 18, 0]);
        let cmd = read_command(&mut raw.as_slice()).unwrap();
        assert_eq!(cmd, submit(7, 0, DIR_IN, [0x80, 0x06, 0x00, 0x01, 0, 0, 18, 0]).with_length(18));
    }

    impl Command {
        fn with_length(mut self, l: u32) -> Self {
            if let Command::Submit(s) = &mut self {
                s.length = l;
            }
            self
        }
    }

    #[test]
    fn enumeration_requests() {
        let mut d = Device::new(Translator::default(), DeviceIdentity::default());
        let r = &d.handle(submit(1, 0, DIR_IN, [0x80, 0x06, 0, 0x01, 0, 0, 64, 0]))[0];
        assert_eq!(status(r), 0);
        assert_eq!(&r[48..], &device_descriptor());

        // Config descriptor, first 9 bytes only.
        let r = &d.handle(submit(2, 0, DIR_IN, [0x80, 0x06, 0, 0x02, 0, 0, 9, 0]))[0];
        assert_eq!(r.len(), 48 + 9);

        // Mouse report descriptor on interface 1.
        let r = &d.handle(submit(3, 0, DIR_IN, [0x81, 0x06, 0, 0x22, 1, 0, 255, 0]))[0];
        assert_eq!(&r[48..], MOUSE_REPORT_DESC);

        // Device qualifier is stalled (full-speed device).
        let r = &d.handle(submit(4, 0, DIR_IN, [0x80, 0x06, 0, 0x06, 0, 0, 10, 0]))[0];
        assert_eq!(status(r), EPIPE);

        // SET_CONFIGURATION and SET_IDLE succeed.
        assert_eq!(status(&d.handle(submit(5, 0, 0, [0x00, 0x09, 1, 0, 0, 0, 0, 0]))[0]), 0);
        assert_eq!(status(&d.handle(submit(6, 0, 0, [0x21, 0x0a, 0, 0, 0, 0, 0, 0]))[0]), 0);
    }

    #[test]
    fn caps_lock_led_from_set_report() {
        let mut d = Device::new(Translator::default(), DeviceIdentity::default());
        let cmd = Command::Submit(Submit {
            seqnum: 9,
            direction: 0,
            ep: 0,
            length: 1,
            setup: [0x21, 0x09, 0x00, 0x02, 0, 0, 1, 0],
            data: vec![0b10],
        });
        let r = &d.handle(cmd)[0];
        assert_eq!(status(r), 0);
        assert_eq!(d.leds, 0b10);
    }

    #[test]
    fn interrupt_urb_waits_for_input() {
        let mut d = Device::new(Translator::default(), DeviceIdentity::default());
        assert!(d.handle(submit(10, 1, DIR_IN, [0; 8])).is_empty());
        assert!(d.handle(submit(11, 1, DIR_IN, [0; 8])).is_empty());

        assert!(d.input(InputEvent::new(EV_KEY, 30, 1)).is_empty()); // waits for SYN
        let out = d.input(InputEvent::new(EV_SYN, SYN_REPORT, 0));
        assert_eq!(out.len(), 1);
        assert_eq!(be32(&out[0], 4), 10, "oldest URB completes first");
        assert_eq!(&out[0][48..], &[0, 0, 0x04, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn report_waits_for_urb() {
        let mut d = Device::new(Translator::default(), DeviceIdentity::default());
        d.input(InputEvent::new(EV_KEY, 30, 1));
        d.input(InputEvent::new(EV_SYN, SYN_REPORT, 0));
        let out = d.handle(submit(20, 1, DIR_IN, [0; 8]));
        assert_eq!(&out[0][48..], &[0, 0, 0x04, 0, 0, 0, 0, 0]);
    }

    #[test]
    fn unlink_pending_urb() {
        let mut d = Device::new(Translator::default(), DeviceIdentity::default());
        d.handle(submit(30, 2, DIR_IN, [0; 8]));
        let r = &d.handle(Command::Unlink { seqnum: 31, target: 30 })[0];
        assert_eq!(be32(r, 0), RET_UNLINK);
        assert_eq!(status(r), ECONNRESET);
        let r = &d.handle(Command::Unlink { seqnum: 32, target: 30 })[0];
        assert_eq!(status(r), 0);
    }
}
