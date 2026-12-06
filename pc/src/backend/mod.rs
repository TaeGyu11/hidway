//! PC-side logic of HIDway, kept free of any UI code.
//!
//! The desktop shell (`main.rs`) only calls [`Controller`] and serialises its
//! results; everything here can be tested without a window.

pub mod config;
pub mod controller;
pub mod logbook;
pub mod runner;
pub mod tailscale;
pub mod usbip;

pub use controller::{Controller, LinkState, Status};
