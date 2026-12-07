//! Minimal evdev access for Linux and Android (`/dev/input/event*`), using
//! only the C library that std already links.

use std::fs::{self, File};
use std::io::{self, Read};
use std::os::raw::{c_int, c_ulong};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

use crate::hid::{InputEvent, BTN_LEFT, EV_KEY, EV_REL, REL_X};

extern "C" {
    fn ioctl(fd: c_int, request: c_ulong, ...) -> c_int;
}

const BUS_BLUETOOTH: u16 = 0x05;

const fn ioc(dir: c_ulong, nr: c_ulong, size: c_ulong) -> c_ulong {
    (dir << 30) | (size << 16) | ((b'E' as c_ulong) << 8) | nr
}
const IOC_WRITE: c_ulong = 1;
const IOC_READ: c_ulong = 2;
const EVIOCGID: c_ulong = ioc(IOC_READ, 0x02, 8);
const fn eviocgname(len: c_ulong) -> c_ulong {
    ioc(IOC_READ, 0x06, len)
}
const fn eviocgbit(ev: c_ulong, len: c_ulong) -> c_ulong {
    ioc(IOC_READ, 0x20 + ev, len)
}
const EVIOCGRAB: c_ulong = ioc(IOC_WRITE, 0x90, 4);

/// `struct input_event`: a `timeval` (two longs) then type, code, value.
const TIMEVAL_LEN: usize = 2 * std::mem::size_of::<std::os::raw::c_long>();
const EVENT_LEN: usize = TIMEVAL_LEN + 8;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeviceKind {
    Keyboard,
    Mouse,
    /// Reports both keys and pointer motion (some combo devices).
    Combo,
    Other,
}

#[derive(Debug, Clone)]
pub struct DeviceInfo {
    pub path: PathBuf,
    pub name: String,
    pub bus: u16,
    pub vendor: u16,
    pub product: u16,
    pub kind: DeviceKind,
}

impl DeviceInfo {
    pub fn is_bluetooth(&self) -> bool {
        self.bus == BUS_BLUETOOTH
    }
}

fn bit_set(bits: &[u8], n: u16) -> bool {
    bits.get(n as usize / 8).is_some_and(|b| b & (1 << (n % 8)) != 0)
}

pub fn probe(path: &Path) -> io::Result<DeviceInfo> {
    let file = File::open(path)?;
    let fd = file.as_raw_fd();

    let mut id = [0u16; 4]; // bustype, vendor, product, version
    if unsafe { ioctl(fd, EVIOCGID, id.as_mut_ptr()) } < 0 {
        return Err(io::Error::last_os_error());
    }

    let mut name = [0u8; 256];
    let n = unsafe { ioctl(fd, eviocgname(name.len() as c_ulong), name.as_mut_ptr()) };
    let name = if n > 0 {
        let end = name.iter().position(|&b| b == 0).unwrap_or(n as usize);
        String::from_utf8_lossy(&name[..end]).into_owned()
    } else {
        String::new()
    };

    let mut keys = [0u8; 96]; // KEY_MAX 0x2ff / 8
    let mut rels = [0u8; 2];
    unsafe {
        ioctl(fd, eviocgbit(EV_KEY as c_ulong, keys.len() as c_ulong), keys.as_mut_ptr());
        ioctl(fd, eviocgbit(EV_REL as c_ulong, rels.len() as c_ulong), rels.as_mut_ptr());
    }
    let is_keyboard = bit_set(&keys, 30) && bit_set(&keys, 57); // KEY_A and KEY_SPACE
    let is_mouse = bit_set(&rels, REL_X) && bit_set(&keys, BTN_LEFT);
    let kind = match (is_keyboard, is_mouse) {
        (true, true) => DeviceKind::Combo,
        (true, false) => DeviceKind::Keyboard,
        (false, true) => DeviceKind::Mouse,
        _ => DeviceKind::Other,
    };

    Ok(DeviceInfo {
        path: path.to_path_buf(),
        name,
        bus: id[0],
        vendor: id[1],
        product: id[2],
        kind,
    })
}

/// Lists every readable input device, sorted by path.
pub fn list_devices() -> Vec<DeviceInfo> {
    let mut out: Vec<DeviceInfo> = fs::read_dir("/dev/input")
        .into_iter()
        .flatten()
        .flatten()
        .map(|e| e.path())
        .filter(|p| p.file_name().is_some_and(|n| n.to_string_lossy().starts_with("event")))
        .filter_map(|p| probe(&p).ok())
        .collect();
    out.sort_by(|a, b| a.path.cmp(&b.path));
    out
}

pub struct EventReader {
    file: File,
    grabbed: bool,
}

impl EventReader {
    pub fn open(path: &Path) -> io::Result<Self> {
        Ok(Self { file: File::open(path)?, grabbed: false })
    }

    /// Takes the device exclusively so the phone itself stops reacting to it.
    pub fn grab(&mut self) -> io::Result<()> {
        if unsafe { ioctl(self.file.as_raw_fd(), EVIOCGRAB, 1 as c_int) } < 0 {
            return Err(io::Error::last_os_error());
        }
        self.grabbed = true;
        Ok(())
    }

    pub fn ungrab(&mut self) {
        if self.grabbed {
            unsafe { ioctl(self.file.as_raw_fd(), EVIOCGRAB, 0 as c_int) };
            self.grabbed = false;
        }
    }

    /// Blocks until the next event. Returns an error when the device goes away.
    pub fn next_event(&mut self) -> io::Result<InputEvent> {
        let mut buf = [0u8; EVENT_LEN];
        self.file.read_exact(&mut buf)?;
        Ok(parse_event(&buf))
    }
}

impl Drop for EventReader {
    fn drop(&mut self) {
        self.ungrab();
    }
}

fn parse_event(buf: &[u8; EVENT_LEN]) -> InputEvent {
    let t = TIMEVAL_LEN;
    InputEvent {
        kind: u16::from_ne_bytes([buf[t], buf[t + 1]]),
        code: u16::from_ne_bytes([buf[t + 2], buf[t + 3]]),
        value: i32::from_ne_bytes([buf[t + 4], buf[t + 5], buf[t + 6], buf[t + 7]]),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ioctl_numbers_match_linux_headers() {
        assert_eq!(EVIOCGRAB, 0x4004_4590);
        assert_eq!(EVIOCGID, 0x8008_4502);
        assert_eq!(eviocgname(256), 0x8100_4506);
    }

    #[test]
    fn parses_event_after_timeval() {
        let mut buf = [0u8; EVENT_LEN];
        buf[TIMEVAL_LEN..TIMEVAL_LEN + 2].copy_from_slice(&EV_REL.to_ne_bytes());
        buf[TIMEVAL_LEN + 2..TIMEVAL_LEN + 4].copy_from_slice(&REL_X.to_ne_bytes());
        buf[TIMEVAL_LEN + 4..].copy_from_slice(&(-7i32).to_ne_bytes());
        assert_eq!(parse_event(&buf), InputEvent::new(EV_REL, REL_X, -7));
    }
}
