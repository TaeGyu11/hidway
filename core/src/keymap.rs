//! Linux evdev key codes (`KEY_*`) to USB HID Keyboard/Keypad page (0x07) usages.

/// What a single evdev key becomes on the USB side.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HidKey {
    /// A modifier: the value is the bit in the report's modifier byte.
    Modifier(u8),
    /// A regular key: the value is the Keyboard page usage id.
    Usage(u8),
}

/// Maps an evdev key code to its HID equivalent. Returns `None` for codes the
/// virtual keyboard does not carry (mouse buttons, unknown keys).
pub fn map_key(code: u16) -> Option<HidKey> {
    use HidKey::*;
    let k = match code {
        // Modifiers (bit order fixed by the HID boot keyboard report).
        29 => Modifier(0x01),  // KEY_LEFTCTRL
        42 => Modifier(0x02),  // KEY_LEFTSHIFT
        56 => Modifier(0x04),  // KEY_LEFTALT
        125 => Modifier(0x08), // KEY_LEFTMETA
        97 => Modifier(0x10),  // KEY_RIGHTCTRL
        54 => Modifier(0x20),  // KEY_RIGHTSHIFT
        100 => Modifier(0x40), // KEY_RIGHTALT
        126 => Modifier(0x80), // KEY_RIGHTMETA

        // Letters. evdev follows the QWERTY rows, HID is alphabetical.
        30 => Usage(0x04), // A
        48 => Usage(0x05), // B
        46 => Usage(0x06), // C
        32 => Usage(0x07), // D
        18 => Usage(0x08), // E
        33 => Usage(0x09), // F
        34 => Usage(0x0a), // G
        35 => Usage(0x0b), // H
        23 => Usage(0x0c), // I
        36 => Usage(0x0d), // J
        37 => Usage(0x0e), // K
        38 => Usage(0x0f), // L
        50 => Usage(0x10), // M
        49 => Usage(0x11), // N
        24 => Usage(0x12), // O
        25 => Usage(0x13), // P
        16 => Usage(0x14), // Q
        19 => Usage(0x15), // R
        31 => Usage(0x16), // S
        20 => Usage(0x17), // T
        22 => Usage(0x18), // U
        47 => Usage(0x19), // V
        17 => Usage(0x1a), // W
        45 => Usage(0x1b), // X
        21 => Usage(0x1c), // Y
        44 => Usage(0x1d), // Z

        // Number row: KEY_1..KEY_9 = 2..10, KEY_0 = 11.
        2..=10 => Usage(0x1e + (code - 2) as u8),
        11 => Usage(0x27),

        28 => Usage(0x28), // ENTER
        1 => Usage(0x29),  // ESC
        14 => Usage(0x2a), // BACKSPACE
        15 => Usage(0x2b), // TAB
        57 => Usage(0x2c), // SPACE
        12 => Usage(0x2d), // MINUS
        13 => Usage(0x2e), // EQUAL
        26 => Usage(0x2f), // LEFTBRACE
        27 => Usage(0x30), // RIGHTBRACE
        43 => Usage(0x31), // BACKSLASH
        39 => Usage(0x33), // SEMICOLON
        40 => Usage(0x34), // APOSTROPHE
        41 => Usage(0x35), // GRAVE
        51 => Usage(0x36), // COMMA
        52 => Usage(0x37), // DOT
        53 => Usage(0x38), // SLASH
        58 => Usage(0x39), // CAPSLOCK

        // F1..F10 = 59..68, F11 = 87, F12 = 88, F13..F24 = 183..194.
        59..=68 => Usage(0x3a + (code - 59) as u8),
        87 => Usage(0x44),
        88 => Usage(0x45),
        183..=194 => Usage(0x68 + (code - 183) as u8),

        99 => Usage(0x46),  // SYSRQ / Print Screen
        70 => Usage(0x47),  // SCROLLLOCK
        119 => Usage(0x48), // PAUSE
        110 => Usage(0x49), // INSERT
        102 => Usage(0x4a), // HOME
        104 => Usage(0x4b), // PAGEUP
        111 => Usage(0x4c), // DELETE
        107 => Usage(0x4d), // END
        109 => Usage(0x4e), // PAGEDOWN
        106 => Usage(0x4f), // RIGHT
        105 => Usage(0x50), // LEFT
        108 => Usage(0x51), // DOWN
        103 => Usage(0x52), // UP

        // Keypad.
        69 => Usage(0x53), // NUMLOCK
        98 => Usage(0x54), // KPSLASH
        55 => Usage(0x55), // KPASTERISK
        74 => Usage(0x56), // KPMINUS
        78 => Usage(0x57), // KPPLUS
        96 => Usage(0x58), // KPENTER
        79 => Usage(0x59), // KP1
        80 => Usage(0x5a), // KP2
        81 => Usage(0x5b), // KP3
        75 => Usage(0x5c), // KP4
        76 => Usage(0x5d), // KP5
        77 => Usage(0x5e), // KP6
        71 => Usage(0x5f), // KP7
        72 => Usage(0x60), // KP8
        73 => Usage(0x61), // KP9
        82 => Usage(0x62), // KP0
        83 => Usage(0x63), // KPDOT
        117 => Usage(0x67), // KPEQUAL
        121 => Usage(0x85), // KPCOMMA

        86 => Usage(0x64),  // KEY_102ND (non-US backslash)
        127 => Usage(0x65), // COMPOSE / Application (menu key)
        116 => Usage(0x66), // POWER

        // Korean keyboards: 한/영 and 한자 keys.
        122 => Usage(0x90), // KEY_HANGEUL -> LANG1
        123 => Usage(0x91), // KEY_HANJA   -> LANG2

        // Japanese keyboards.
        89 => Usage(0x87), // RO -> International1
        93 => Usage(0x88), // KATAKANAHIRAGANA -> International2
        124 => Usage(0x89), // YEN -> International3
        92 => Usage(0x8a), // HENKAN -> International4
        94 => Usage(0x8b), // MUHENKAN -> International5

        // Media keys on the keyboard page. Windows honours these on some
        // stacks only; a Consumer Control interface is planned for phase 2.
        113 => Usage(0x7f), // MUTE
        115 => Usage(0x80), // VOLUMEUP
        114 => Usage(0x81), // VOLUMEDOWN

        _ => return None,
    };
    Some(k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn letters_and_digits() {
        assert_eq!(map_key(30), Some(HidKey::Usage(0x04))); // A
        assert_eq!(map_key(44), Some(HidKey::Usage(0x1d))); // Z
        assert_eq!(map_key(2), Some(HidKey::Usage(0x1e))); // 1
        assert_eq!(map_key(10), Some(HidKey::Usage(0x26))); // 9
        assert_eq!(map_key(11), Some(HidKey::Usage(0x27))); // 0
    }

    #[test]
    fn function_keys() {
        assert_eq!(map_key(59), Some(HidKey::Usage(0x3a))); // F1
        assert_eq!(map_key(68), Some(HidKey::Usage(0x43))); // F10
        assert_eq!(map_key(88), Some(HidKey::Usage(0x45))); // F12
        assert_eq!(map_key(194), Some(HidKey::Usage(0x73))); // F24
    }

    #[test]
    fn korean_keys() {
        assert_eq!(map_key(122), Some(HidKey::Usage(0x90)));
        assert_eq!(map_key(123), Some(HidKey::Usage(0x91)));
    }

    #[test]
    fn modifiers_and_unknown() {
        assert_eq!(map_key(42), Some(HidKey::Modifier(0x02)));
        assert_eq!(map_key(126), Some(HidKey::Modifier(0x80)));
        assert_eq!(map_key(0x110), None); // BTN_LEFT is not a keyboard key
    }

    #[test]
    fn every_letter_is_unique() {
        let mut seen = std::collections::HashSet::new();
        for code in 0u16..256 {
            if let Some(HidKey::Usage(u)) = map_key(code) {
                assert!(seen.insert(u), "usage {u:#x} mapped twice");
            }
        }
    }
}
