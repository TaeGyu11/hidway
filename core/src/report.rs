//! Progress events of `hidway serve`, printed either as plain text for people
//! or as one JSON object per line for the Android app (`--json`).
//!
//! The JSON is written by hand to keep the core free of dependencies.

use std::fmt::Write;

#[derive(Debug, Clone, PartialEq)]
pub enum Event {
    Start { version: String, port: u16, scale: f64 },
    Listening { addr: String },
    /// An input device changed state: `open`, `grabbed`, `grab_failed`, `gone` or `error`.
    Device { path: String, name: String, kind: String, state: String, detail: String },
    Attached { peer: String },
    Detached,
    Leds { num: bool, caps: bool, scroll: bool },
    Waiting { detail: String },
    Error { message: String },
}

impl Event {
    pub fn to_json(&self) -> String {
        let mut o = Obj::new(self.name());
        match self {
            Event::Start { version, port, scale } => {
                o.str("version", version);
                o.raw("port", &port.to_string());
                o.raw("scale", &format!("{scale:.4}"));
            }
            Event::Listening { addr } => o.str("addr", addr),
            Event::Device { path, name, kind, state, detail } => {
                o.str("path", path);
                o.str("name", name);
                o.str("kind", kind);
                o.str("state", state);
                o.str("detail", detail);
            }
            Event::Attached { peer } => o.str("peer", peer),
            Event::Detached => {}
            Event::Leds { num, caps, scroll } => {
                o.raw("num", &num.to_string());
                o.raw("caps", &caps.to_string());
                o.raw("scroll", &scroll.to_string());
            }
            Event::Waiting { detail } => o.str("detail", detail),
            Event::Error { message } => o.str("message", message),
        }
        o.finish()
    }

    pub fn to_text(&self) -> String {
        match self {
            Event::Start { version, port, scale } => format!(
                "hidway {version}, scale {scale:.3}; on the PC run: usbip attach -r <phone ip> -b {} (port {port})",
                crate::usbip::BUSID
            ),
            Event::Listening { addr } => format!("listening on {addr}"),
            Event::Device { path, name, state, detail, .. } => {
                let mut s = format!("{path}: {state} \"{name}\"");
                if !detail.is_empty() {
                    let _ = write!(s, " ({detail})");
                }
                s
            }
            Event::Attached { peer } => format!("attached by {peer}"),
            Event::Detached => "detached".into(),
            Event::Leds { num, caps, scroll } => {
                format!("leds: num={} caps={} scroll={}", *num as u8, *caps as u8, *scroll as u8)
            }
            Event::Waiting { detail } => detail.clone(),
            Event::Error { message } => format!("error: {message}"),
        }
    }

    fn name(&self) -> &'static str {
        match self {
            Event::Start { .. } => "start",
            Event::Listening { .. } => "listening",
            Event::Device { .. } => "device",
            Event::Attached { .. } => "attached",
            Event::Detached => "detached",
            Event::Leds { .. } => "leds",
            Event::Waiting { .. } => "waiting",
            Event::Error { .. } => "error",
        }
    }
}

struct Obj(String);

impl Obj {
    fn new(ev: &str) -> Self {
        let mut o = Obj(String::from("{"));
        o.str("ev", ev);
        o
    }
    fn key(&mut self, k: &str) {
        if self.0.len() > 1 {
            self.0.push(',');
        }
        self.0.push('"');
        self.0.push_str(k);
        self.0.push_str("\":");
    }
    fn raw(&mut self, k: &str, v: &str) {
        self.key(k);
        self.0.push_str(v);
    }
    fn str(&mut self, k: &str, v: &str) {
        self.key(k);
        self.0.push_str(&quote(v));
    }
    fn finish(mut self) -> String {
        self.0.push('}');
        self.0
    }
}

/// JSON string literal for `s`.
pub fn quote(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn quotes_special_characters() {
        assert_eq!(quote("a\"b\\c\nd\u{1}"), r#""a\"b\\c\nd\u0001""#);
        assert_eq!(quote("한글 키보드"), "\"한글 키보드\"");
    }

    #[test]
    fn events_are_single_line_json() {
        let e = Event::Device {
            path: "/dev/input/event7".into(),
            name: "Logi \"K380\"".into(),
            kind: "keyboard".into(),
            state: "grabbed".into(),
            detail: String::new(),
        };
        assert_eq!(
            e.to_json(),
            r#"{"ev":"device","path":"/dev/input/event7","name":"Logi \"K380\"","kind":"keyboard","state":"grabbed","detail":""}"#
        );
        assert_eq!(Event::Detached.to_json(), r#"{"ev":"detached"}"#);
        let s = Event::Start { version: "0.1.0".into(), port: 3240, scale: 1.5 }.to_json();
        assert_eq!(s, r#"{"ev":"start","version":"0.1.0","port":3240,"scale":1.5000}"#);
        assert_eq!(
            Event::Leds { num: true, caps: false, scroll: false }.to_json(),
            r#"{"ev":"leds","num":true,"caps":false,"scroll":false}"#
        );
    }

    #[test]
    fn text_form_is_readable() {
        assert_eq!(Event::Attached { peer: "100.1.2.3:5000".into() }.to_text(), "attached by 100.1.2.3:5000");
    }
}
