//! Turns evdev events into HID input reports.
//!
//! Keyboard reports are queued and never dropped, so no key press is lost.
//! Mouse motion is accumulated and handed out whenever the host asks, so a
//! slow host polls fewer, larger reports instead of a growing backlog.

use std::collections::VecDeque;

use crate::descriptors::{KEYBOARD_REPORT_LEN, MOUSE_REPORT_LEN};
use crate::keymap::{map_key, HidKey};

pub const EV_SYN: u16 = 0x00;
pub const EV_KEY: u16 = 0x01;
pub const EV_REL: u16 = 0x02;
pub const SYN_REPORT: u16 = 0;
pub const SYN_DROPPED: u16 = 3;
pub const REL_X: u16 = 0x00;
pub const REL_Y: u16 = 0x01;
pub const REL_HWHEEL: u16 = 0x06;
pub const REL_WHEEL: u16 = 0x08;
pub const BTN_LEFT: u16 = 0x110;
pub const BTN_EXTRA: u16 = 0x114;

/// HID "ErrorRollOver" usage, sent in every slot when more than 6 keys are down.
const ERROR_ROLLOVER: u8 = 0x01;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct InputEvent {
    pub kind: u16,
    pub code: u16,
    pub value: i32,
}

impl InputEvent {
    pub fn new(kind: u16, code: u16, value: i32) -> Self {
        Self { kind, code, value }
    }
}

pub type KeyboardReport = [u8; KEYBOARD_REPORT_LEN];
pub type MouseReport = [u8; MOUSE_REPORT_LEN];

#[derive(Debug, Default, Clone)]
struct KeyboardState {
    modifiers: u8,
    /// Pressed non-modifier usages, oldest first.
    keys: Vec<u8>,
}

impl KeyboardState {
    fn report(&self) -> KeyboardReport {
        let mut r = [0u8; KEYBOARD_REPORT_LEN];
        r[0] = self.modifiers;
        if self.keys.len() > 6 {
            r[2..].fill(ERROR_ROLLOVER);
        } else {
            r[2..2 + self.keys.len()].copy_from_slice(&self.keys);
        }
        r
    }

    /// Applies a key change. Returns true if the state changed.
    fn apply(&mut self, key: HidKey, pressed: bool) -> bool {
        match key {
            HidKey::Modifier(bit) => {
                let before = self.modifiers;
                if pressed {
                    self.modifiers |= bit;
                } else {
                    self.modifiers &= !bit;
                }
                before != self.modifiers
            }
            HidKey::Usage(u) => {
                let pos = self.keys.iter().position(|&k| k == u);
                match (pressed, pos) {
                    (true, None) => {
                        self.keys.push(u);
                        true
                    }
                    (false, Some(i)) => {
                        self.keys.remove(i);
                        true
                    }
                    _ => false,
                }
            }
        }
    }
}

#[derive(Debug, Default, Clone)]
struct MouseState {
    buttons: u8,
    /// Scaled motion not yet reported, including the fraction left over.
    dx: f64,
    dy: f64,
    wheel: i32,
    hwheel: i32,
    /// Buttons changed since the last report.
    buttons_dirty: bool,
}

impl MouseState {
    fn has_pending(&self) -> bool {
        self.buttons_dirty
            || self.dx.abs() >= 1.0
            || self.dy.abs() >= 1.0
            || self.wheel != 0
            || self.hwheel != 0
    }

    fn take_report(&mut self) -> MouseReport {
        let x = take_whole(&mut self.dx, i16::MAX as f64) as i16;
        let y = take_whole(&mut self.dy, i16::MAX as f64) as i16;
        let w = take_clamped(&mut self.wheel, 127) as i8;
        let h = take_clamped(&mut self.hwheel, 127) as i8;
        self.buttons_dirty = false;
        let [xl, xh] = x.to_le_bytes();
        let [yl, yh] = y.to_le_bytes();
        [self.buttons, xl, xh, yl, yh, w as u8, h as u8]
    }
}

/// Removes the whole part of `acc` (at most `limit` in size) and returns it.
/// The fraction and anything over the limit stay for the next report.
fn take_whole(acc: &mut f64, limit: f64) -> f64 {
    let whole = acc.trunc().clamp(-limit, limit);
    *acc -= whole;
    whole
}

fn take_clamped(acc: &mut i32, limit: i32) -> i32 {
    let v = (*acc).clamp(-limit, limit);
    *acc -= v;
    v
}

/// Converts evdev events from any number of keyboards and mice into reports
/// for the single virtual keyboard and mouse.
#[derive(Debug)]
pub struct Translator {
    keyboard: KeyboardState,
    /// Keyboard state at the last queued report.
    last_keyboard: KeyboardReport,
    keyboard_queue: VecDeque<KeyboardReport>,
    mouse: MouseState,
    /// Motion multiplier: PC mouse DPI / Bluetooth mouse DPI * fine tune.
    scale: f64,
}

impl Default for Translator {
    fn default() -> Self {
        Self::new(1.0)
    }
}

impl Translator {
    pub fn new(scale: f64) -> Self {
        Self {
            keyboard: KeyboardState::default(),
            last_keyboard: [0; KEYBOARD_REPORT_LEN],
            keyboard_queue: VecDeque::new(),
            mouse: MouseState::default(),
            scale,
        }
    }

    /// Sensitivity matching: `pc_dpi / bt_dpi * fine_tune`.
    pub fn scale_for(pc_dpi: f64, bt_dpi: f64, fine_tune: f64) -> f64 {
        pc_dpi / bt_dpi * fine_tune
    }

    pub fn set_scale(&mut self, scale: f64) {
        self.scale = scale;
    }

    pub fn scale(&self) -> f64 {
        self.scale
    }

    /// Feeds one evdev event. Keyboard changes are committed on SYN_REPORT,
    /// as evdev groups the events of one hardware report that way.
    pub fn handle(&mut self, ev: InputEvent) {
        match ev.kind {
            EV_KEY => {
                // value: 1 = down, 0 = up, 2 = autorepeat (the PC repeats on its own).
                if ev.value == 2 {
                    return;
                }
                let pressed = ev.value != 0;
                if (BTN_LEFT..=BTN_EXTRA).contains(&ev.code) {
                    let bit = 1u8 << (ev.code - BTN_LEFT);
                    let before = self.mouse.buttons;
                    if pressed {
                        self.mouse.buttons |= bit;
                    } else {
                        self.mouse.buttons &= !bit;
                    }
                    self.mouse.buttons_dirty |= before != self.mouse.buttons;
                } else if let Some(key) = map_key(ev.code) {
                    self.keyboard.apply(key, pressed);
                }
            }
            EV_REL => match ev.code {
                REL_X => self.mouse.dx += ev.value as f64 * self.scale,
                REL_Y => self.mouse.dy += ev.value as f64 * self.scale,
                REL_WHEEL => self.mouse.wheel += ev.value,
                REL_HWHEEL => self.mouse.hwheel += ev.value,
                _ => {}
            },
            EV_SYN if ev.code == SYN_REPORT => self.commit_keyboard(),
            // The kernel dropped events: state may be wrong, so release everything.
            EV_SYN if ev.code == SYN_DROPPED => self.release_all(),
            _ => {}
        }
    }

    fn commit_keyboard(&mut self) {
        let report = self.keyboard.report();
        if report != self.last_keyboard {
            self.last_keyboard = report;
            self.keyboard_queue.push_back(report);
        }
    }

    /// Releases every key and button. Used when forwarding stops, a device
    /// disconnects, or events were dropped, so nothing stays held on the PC.
    pub fn release_all(&mut self) {
        self.keyboard = KeyboardState::default();
        self.commit_keyboard();
        if self.mouse.buttons != 0 {
            self.mouse.buttons = 0;
            self.mouse.buttons_dirty = true;
        }
        self.mouse.dx = 0.0;
        self.mouse.dy = 0.0;
        self.mouse.wheel = 0;
        self.mouse.hwheel = 0;
    }

    /// Forgets queued reports without touching key state. Used when the PC
    /// disconnects: it releases keys on its side when the device goes away.
    pub fn reset_queues(&mut self) {
        self.keyboard = KeyboardState::default();
        self.last_keyboard = [0; KEYBOARD_REPORT_LEN];
        self.keyboard_queue.clear();
        self.mouse = MouseState::default();
    }

    pub fn next_keyboard_report(&mut self) -> Option<KeyboardReport> {
        self.keyboard_queue.pop_front()
    }

    pub fn next_mouse_report(&mut self) -> Option<MouseReport> {
        self.mouse.has_pending().then(|| self.mouse.take_report())
    }

    /// Current keyboard state, for HID GET_REPORT.
    pub fn keyboard_snapshot(&self) -> KeyboardReport {
        self.last_keyboard
    }

    pub fn mouse_buttons(&self) -> u8 {
        self.mouse.buttons
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(t: &mut Translator, code: u16, value: i32) {
        t.handle(InputEvent::new(EV_KEY, code, value));
        t.handle(InputEvent::new(EV_SYN, SYN_REPORT, 0));
    }

    #[test]
    fn shift_a_press_and_release() {
        let mut t = Translator::default();
        key(&mut t, 42, 1); // LEFTSHIFT down
        key(&mut t, 30, 1); // A down
        key(&mut t, 30, 0);
        key(&mut t, 42, 0);
        assert_eq!(t.next_keyboard_report(), Some([0x02, 0, 0, 0, 0, 0, 0, 0]));
        assert_eq!(t.next_keyboard_report(), Some([0x02, 0, 0x04, 0, 0, 0, 0, 0]));
        assert_eq!(t.next_keyboard_report(), Some([0x02, 0, 0, 0, 0, 0, 0, 0]));
        assert_eq!(t.next_keyboard_report(), Some([0; 8]));
        assert_eq!(t.next_keyboard_report(), None);
    }

    #[test]
    fn autorepeat_is_ignored() {
        let mut t = Translator::default();
        key(&mut t, 30, 1);
        key(&mut t, 30, 2);
        key(&mut t, 30, 2);
        assert!(t.next_keyboard_report().is_some());
        assert_eq!(t.next_keyboard_report(), None);
    }

    #[test]
    fn seven_keys_roll_over() {
        let mut t = Translator::default();
        for code in [30, 48, 46, 32, 18, 33, 34] {
            key(&mut t, code, 1);
        }
        let last = std::iter::from_fn(|| t.next_keyboard_report()).last().unwrap();
        assert_eq!(&last[2..], &[ERROR_ROLLOVER; 6]);
    }

    #[test]
    fn release_all_clears_held_keys_and_buttons() {
        let mut t = Translator::default();
        key(&mut t, 29, 1);
        key(&mut t, 30, 1);
        t.handle(InputEvent::new(EV_KEY, BTN_LEFT, 1));
        while t.next_keyboard_report().is_some() {}
        t.next_mouse_report();

        t.release_all();
        assert_eq!(t.next_keyboard_report(), Some([0; 8]));
        assert_eq!(t.next_mouse_report(), Some([0; 7]));
    }

    #[test]
    fn mouse_motion_accumulates_until_polled() {
        let mut t = Translator::default();
        for _ in 0..3 {
            t.handle(InputEvent::new(EV_REL, REL_X, 5));
            t.handle(InputEvent::new(EV_REL, REL_Y, -2));
            t.handle(InputEvent::new(EV_SYN, SYN_REPORT, 0));
        }
        let r = t.next_mouse_report().unwrap();
        assert_eq!(i16::from_le_bytes([r[1], r[2]]), 15);
        assert_eq!(i16::from_le_bytes([r[3], r[4]]), -6);
        assert_eq!(t.next_mouse_report(), None);
    }

    #[test]
    fn scale_keeps_fractions() {
        // A 1600 DPI PC mouse and a 1000 DPI Bluetooth mouse: scale 1.6.
        let mut t = Translator::new(Translator::scale_for(1600.0, 1000.0, 1.0));
        let mut total = 0i32;
        for _ in 0..10 {
            t.handle(InputEvent::new(EV_REL, REL_X, 1));
            if let Some(r) = t.next_mouse_report() {
                total += i16::from_le_bytes([r[1], r[2]]) as i32;
            }
        }
        assert_eq!(total, 16, "slow motion must not be lost to rounding");
    }

    #[test]
    fn scale_below_one_keeps_fractions() {
        let mut t = Translator::new(0.25);
        let mut total = 0i32;
        for _ in 0..8 {
            t.handle(InputEvent::new(EV_REL, REL_X, -1));
            if let Some(r) = t.next_mouse_report() {
                total += i16::from_le_bytes([r[1], r[2]]) as i32;
            }
        }
        assert_eq!(total, -2);
    }

    #[test]
    fn huge_motion_is_split_across_reports() {
        let mut t = Translator::new(1.0);
        t.handle(InputEvent::new(EV_REL, REL_X, 40_000));
        let a = t.next_mouse_report().unwrap();
        let b = t.next_mouse_report().unwrap();
        let x = |r: MouseReport| i16::from_le_bytes([r[1], r[2]]) as i32;
        assert_eq!(x(a) + x(b), 40_000);
    }

    #[test]
    fn buttons_and_wheel() {
        let mut t = Translator::default();
        t.handle(InputEvent::new(EV_KEY, BTN_LEFT + 1, 1)); // right button
        t.handle(InputEvent::new(EV_REL, REL_WHEEL, -1));
        t.handle(InputEvent::new(EV_REL, REL_HWHEEL, 2));
        let r = t.next_mouse_report().unwrap();
        assert_eq!(r[0], 0b10);
        assert_eq!(r[5] as i8, -1);
        assert_eq!(r[6] as i8, 2);
        assert_eq!(t.next_mouse_report(), None);
    }
}
