//! USB and HID descriptors of the virtual composite device:
//! interface 0 = boot keyboard (EP 0x81), interface 1 = mouse (EP 0x82).

/// pid.codes test VID/PID. Must be replaced with an assigned PID before release.
pub const VENDOR_ID: u16 = 0x1209;
pub const PRODUCT_ID: u16 = 0x0001;
pub const BCD_DEVICE: u16 = 0x0100;

pub const KEYBOARD_EP: u8 = 0x81;
pub const MOUSE_EP: u8 = 0x82;
pub const KEYBOARD_REPORT_LEN: usize = 8;
pub const MOUSE_REPORT_LEN: usize = 7;

/// Boot-compatible keyboard: modifiers, reserved, 6 key slots, 5 LED bits out.
/// Key usages go up to 0xFF so LANG1/LANG2 (0x90/0x91) are valid.
pub const KEYBOARD_REPORT_DESC: &[u8] = &[
    0x05, 0x01, // Usage Page (Generic Desktop)
    0x09, 0x06, // Usage (Keyboard)
    0xA1, 0x01, // Collection (Application)
    0x05, 0x07, //   Usage Page (Keyboard/Keypad)
    0x19, 0xE0, //   Usage Minimum (Left Control)
    0x29, 0xE7, //   Usage Maximum (Right GUI)
    0x15, 0x00, //   Logical Minimum (0)
    0x25, 0x01, //   Logical Maximum (1)
    0x75, 0x01, //   Report Size (1)
    0x95, 0x08, //   Report Count (8)
    0x81, 0x02, //   Input (Data, Var, Abs) - modifiers
    0x95, 0x01, //   Report Count (1)
    0x75, 0x08, //   Report Size (8)
    0x81, 0x01, //   Input (Const) - reserved
    0x95, 0x05, //   Report Count (5)
    0x75, 0x01, //   Report Size (1)
    0x05, 0x08, //   Usage Page (LEDs)
    0x19, 0x01, //   Usage Minimum (Num Lock)
    0x29, 0x05, //   Usage Maximum (Kana)
    0x91, 0x02, //   Output (Data, Var, Abs) - LEDs
    0x95, 0x01, //   Report Count (1)
    0x75, 0x03, //   Report Size (3)
    0x91, 0x01, //   Output (Const) - padding
    0x95, 0x06, //   Report Count (6)
    0x75, 0x08, //   Report Size (8)
    0x15, 0x00, //   Logical Minimum (0)
    0x26, 0xFF, 0x00, // Logical Maximum (255)
    0x05, 0x07, //   Usage Page (Keyboard/Keypad)
    0x19, 0x00, //   Usage Minimum (0)
    0x2A, 0xFF, 0x00, // Usage Maximum (255)
    0x81, 0x00, //   Input (Data, Array) - key slots
    0xC0, // End Collection
];

/// Mouse: 5 buttons, 16-bit relative X/Y, 8-bit wheel and horizontal wheel (AC Pan).
pub const MOUSE_REPORT_DESC: &[u8] = &[
    0x05, 0x01, // Usage Page (Generic Desktop)
    0x09, 0x02, // Usage (Mouse)
    0xA1, 0x01, // Collection (Application)
    0x09, 0x01, //   Usage (Pointer)
    0xA1, 0x00, //   Collection (Physical)
    0x05, 0x09, //     Usage Page (Button)
    0x19, 0x01, //     Usage Minimum (1)
    0x29, 0x05, //     Usage Maximum (5)
    0x15, 0x00, //     Logical Minimum (0)
    0x25, 0x01, //     Logical Maximum (1)
    0x95, 0x05, //     Report Count (5)
    0x75, 0x01, //     Report Size (1)
    0x81, 0x02, //     Input (Data, Var, Abs)
    0x95, 0x01, //     Report Count (1)
    0x75, 0x03, //     Report Size (3)
    0x81, 0x01, //     Input (Const)
    0x05, 0x01, //     Usage Page (Generic Desktop)
    0x09, 0x30, //     Usage (X)
    0x09, 0x31, //     Usage (Y)
    0x16, 0x01, 0x80, // Logical Minimum (-32767)
    0x26, 0xFF, 0x7F, // Logical Maximum (32767)
    0x75, 0x10, //     Report Size (16)
    0x95, 0x02, //     Report Count (2)
    0x81, 0x06, //     Input (Data, Var, Rel)
    0x09, 0x38, //     Usage (Wheel)
    0x15, 0x81, //     Logical Minimum (-127)
    0x25, 0x7F, //     Logical Maximum (127)
    0x75, 0x08, //     Report Size (8)
    0x95, 0x01, //     Report Count (1)
    0x81, 0x06, //     Input (Data, Var, Rel)
    0x05, 0x0C, //     Usage Page (Consumer)
    0x0A, 0x38, 0x02, // Usage (AC Pan)
    0x15, 0x81, //     Logical Minimum (-127)
    0x25, 0x7F, //     Logical Maximum (127)
    0x75, 0x08, //     Report Size (8)
    0x95, 0x01, //     Report Count (1)
    0x81, 0x06, //     Input (Data, Var, Rel)
    0xC0, //   End Collection
    0xC0, // End Collection
];

pub fn device_descriptor() -> [u8; 18] {
    let [vl, vh] = VENDOR_ID.to_le_bytes();
    let [pl, ph] = PRODUCT_ID.to_le_bytes();
    let [bl, bh] = BCD_DEVICE.to_le_bytes();
    [
        18, 0x01, // bLength, DEVICE
        0x00, 0x02, // bcdUSB 2.00
        0x00, 0x00, 0x00, // class/subclass/protocol defined per interface
        64, // bMaxPacketSize0
        vl, vh, pl, ph, bl, bh,
        1, 2, 3, // iManufacturer, iProduct, iSerialNumber
        1, // bNumConfigurations
    ]
}

fn hid_descriptor(report_len: usize) -> [u8; 9] {
    let [l, h] = (report_len as u16).to_le_bytes();
    [9, 0x21, 0x11, 0x01, 0x00, 0x01, 0x22, l, h]
}

pub fn config_descriptor() -> Vec<u8> {
    let mut body = Vec::new();
    // Interface 0: boot keyboard.
    body.extend_from_slice(&[9, 0x04, 0, 0, 1, 0x03, 0x01, 0x01, 0]);
    body.extend_from_slice(&hid_descriptor(KEYBOARD_REPORT_DESC.len()));
    body.extend_from_slice(&[7, 0x05, KEYBOARD_EP, 0x03, KEYBOARD_REPORT_LEN as u8, 0, 1]);
    // Interface 1: mouse (report protocol only, so no boot subclass).
    body.extend_from_slice(&[9, 0x04, 1, 0, 1, 0x03, 0x00, 0x00, 0]);
    body.extend_from_slice(&hid_descriptor(MOUSE_REPORT_DESC.len()));
    body.extend_from_slice(&[7, 0x05, MOUSE_EP, 0x03, 8, 0, 1]);

    let total = (9 + body.len()) as u16;
    let [tl, th] = total.to_le_bytes();
    let mut out = vec![9, 0x02, tl, th, 2, 1, 0, 0xA0, 50]; // bus powered, remote wakeup, 100 mA
    out.extend(body);
    out
}

/// String descriptor `index`: 0 = language list, 1 = manufacturer, 2 = product, 3 = serial.
pub fn string_descriptor(index: u8, product: &str, serial: &str) -> Option<Vec<u8>> {
    let text = match index {
        0 => return Some(vec![4, 0x03, 0x09, 0x04]), // en-US
        1 => "BT Relay",
        2 => product,
        3 => serial,
        _ => return None,
    };
    let utf16: Vec<u16> = text.encode_utf16().take(126).collect();
    let mut out = vec![(2 + utf16.len() * 2) as u8, 0x03];
    for c in utf16 {
        out.extend_from_slice(&c.to_le_bytes());
    }
    Some(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn config_total_length_matches() {
        let c = config_descriptor();
        assert_eq!(u16::from_le_bytes([c[2], c[3]]) as usize, c.len());
        assert_eq!(c.len(), 59);
    }

    #[test]
    fn hid_descriptors_point_at_report_lengths() {
        let c = config_descriptor();
        // HID descriptor of interface 0 starts after config(9) + interface(9).
        let kb = &c[18..27];
        assert_eq!(u16::from_le_bytes([kb[7], kb[8]]) as usize, KEYBOARD_REPORT_DESC.len());
        let ms = &c[43..52];
        assert_eq!(ms[1], 0x21);
        assert_eq!(u16::from_le_bytes([ms[7], ms[8]]) as usize, MOUSE_REPORT_DESC.len());
    }

    #[test]
    fn string_descriptor_utf16() {
        let s = string_descriptor(2, "K380 via BT Relay", "1").unwrap();
        assert_eq!(s[0] as usize, s.len());
        assert_eq!(s[1], 0x03);
        assert_eq!(&s[2..4], &[b'K', 0]);
    }
}
