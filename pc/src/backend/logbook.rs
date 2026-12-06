//! In-memory log shown in the UI, newest first, with a fixed size.

use serde::Serialize;
use std::collections::VecDeque;
use std::time::{SystemTime, UNIX_EPOCH};

const CAPACITY: usize = 500;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Level {
    Info,
    Warn,
    Error,
}

#[derive(Debug, Clone, Serialize)]
pub struct Entry {
    /// Unix time in milliseconds; the UI formats it in local time.
    pub time: u64,
    pub level: Level,
    pub message: String,
}

#[derive(Debug, Default)]
pub struct Logbook {
    entries: VecDeque<Entry>,
}

pub fn now_ms() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map(|d| d.as_millis() as u64).unwrap_or(0)
}

impl Logbook {
    pub fn push(&mut self, level: Level, message: impl Into<String>) {
        let message = message.into();
        // The status loop can report the same problem every few seconds.
        if let Some(last) = self.entries.front() {
            if last.level == level && last.message == message {
                return;
            }
        }
        if self.entries.len() == CAPACITY {
            self.entries.pop_back();
        }
        self.entries.push_front(Entry { time: now_ms(), level, message });
    }

    pub fn info(&mut self, m: impl Into<String>) {
        self.push(Level::Info, m)
    }
    pub fn warn(&mut self, m: impl Into<String>) {
        self.push(Level::Warn, m)
    }
    pub fn error(&mut self, m: impl Into<String>) {
        self.push(Level::Error, m)
    }

    pub fn entries(&self) -> Vec<Entry> {
        self.entries.iter().cloned().collect()
    }

    pub fn count(&self, level: Level) -> usize {
        self.entries.iter().filter(|e| e.level == level).count()
    }

    pub fn clear(&mut self) {
        self.entries.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn newest_first_and_deduplicated() {
        let mut l = Logbook::default();
        l.info("a");
        l.warn("b");
        l.warn("b");
        let e = l.entries();
        assert_eq!(e.len(), 2);
        assert_eq!(e[0].message, "b");
        assert_eq!(l.count(Level::Warn), 1);
    }

    #[test]
    fn capped() {
        let mut l = Logbook::default();
        for i in 0..CAPACITY + 10 {
            l.info(i.to_string());
        }
        assert_eq!(l.entries().len(), CAPACITY);
        assert_eq!(l.entries()[0].message, (CAPACITY + 9).to_string());
    }
}
