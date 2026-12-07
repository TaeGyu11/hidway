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
    fn inotify_init1(flags: c_int) -> c_int;
    fn inotify_add_watch(fd: c_int, path: *const std::os::raw::c_char, mask: u32) -> c_int;
    fn poll(fds: *mut PollFd, nfds: c_ulong, timeout: c_int) -> c_int;
}

#[repr(C)]
struct PollFd {
    fd: c_int,
    events: i16,
    revents: i16,
}

const POLLIN: i16 = 0x1;
const IN_CLOEXEC: c_int = 0o2_000_000;
const IN_ATTRIB: u32 = 0x4;
const IN_CREATE: u32 = 0x100;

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

/// Wakes up when a node is added to /dev/input (or its permissions change, which
/// Android does right after creating it), so new devices are grabbed at once
/// instead of after the next poll. Falls back to plain timeouts if inotify is
/// not available.
pub struct InputDirWatch {
    file: Option<File>,
}

impl InputDirWatch {
    pub fn new() -> Self {
        Self::on(Path::new("/dev/input"))
    }

    pub fn on(dir: &Path) -> Self {
        use std::os::unix::ffi::OsStrExt;
        use std::os::unix::io::FromRawFd;
        let Ok(c) = std::ffi::CString::new(dir.as_os_str().as_bytes()) else { return Self { file: None } };
        let fd = unsafe { inotify_init1(IN_CLOEXEC) };
        if fd < 0 {
            return Self { file: None };
        }
        // SAFETY: fd is a new inotify descriptor that we own from here on.
        let file = unsafe { File::from_raw_fd(fd) };
        if unsafe { inotify_add_watch(fd, c.as_ptr(), IN_CREATE | IN_ATTRIB) } < 0 {
            return Self { file: None };
        }
        Self { file: Some(file) }
    }

    pub fn is_active(&self) -> bool {
        self.file.is_some()
    }

    /// Waits up to `timeout`; returns true if /dev/input changed.
    pub fn wait(&mut self, timeout: std::time::Duration) -> bool {
        let Some(file) = self.file.as_mut() else {
            std::thread::sleep(timeout);
            return false;
        };
        let mut pfd = PollFd { fd: file.as_raw_fd(), events: POLLIN, revents: 0 };
        let r = unsafe { poll(&mut pfd, 1, timeout.as_millis().min(i32::MAX as u128) as c_int) };
        if r <= 0 || pfd.revents & POLLIN == 0 {
            return false;
        }
        // Drain the queued events; only "something changed" matters.
        let mut buf = [0u8; 4096];
        let _ = file.read(&mut buf);
        true
    }
}

impl Default for InputDirWatch {
    fn default() -> Self {
        Self::new()
    }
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
    fn dir_watch_wakes_on_new_file() {
        let dir = std::env::temp_dir().join(format!("hidway-watch-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let mut w = InputDirWatch::on(&dir);
        assert!(w.is_active());
        assert!(!w.wait(std::time::Duration::from_millis(30)));
        fs::write(dir.join("event99"), b"").unwrap();
        assert!(w.wait(std::time::Duration::from_secs(2)));
        fs::remove_dir_all(&dir).unwrap();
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
