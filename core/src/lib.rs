//! Core of the Bluetooth HID relay.
//!
//! Pipeline: evdev events (`evdev`) -> HID reports (`hid`) -> USB/IP server (`usbip`).
//! `hid` knows nothing about the transport, so another transport (for example a
//! hardware USB dongle) can replace `usbip` later.

pub mod descriptors;
pub mod evdev;
pub mod hid;
pub mod keymap;
pub mod usbip;
