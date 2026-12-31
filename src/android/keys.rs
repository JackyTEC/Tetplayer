//! Android key codes to egui's, for keyboards with real keys: a Bluetooth
//! keyboard, or the computer's own in an emulator.

use egui::{Key, Modifiers};

pub fn key(code: i32) -> Option<Key> {
    Some(match code {
        7 => Key::Num0,
        8 => Key::Num1,
        9 => Key::Num2,
        10 => Key::Num3,
        11 => Key::Num4,
        12 => Key::Num5,
        13 => Key::Num6,
        14 => Key::Num7,
        15 => Key::Num8,
        16 => Key::Num9,
        19 => Key::ArrowUp,
        20 => Key::ArrowDown,
        21 => Key::ArrowLeft,
        22 => Key::ArrowRight,
        // A to Z.
        29..=54 => {
            let c = (b'A' + (code - 29) as u8) as char;
            return Key::from_name(&c.to_string());
        }
        61 => Key::Tab,
        62 => Key::Space,
        66 | 160 => Key::Enter,
        67 => Key::Backspace,
        92 => Key::PageUp,
        93 => Key::PageDown,
        111 => Key::Escape,
        112 => Key::Delete,
        122 => Key::Home,
        123 => Key::End,
        _ => return None,
    })
}

/// From the bits of `KeyEvent.getMetaState`.
pub fn modifiers(meta: i32) -> Modifiers {
    let ctrl = meta & 0x1000 != 0;
    Modifiers {
        alt: meta & 0x02 != 0,
        ctrl,
        shift: meta & 0x01 != 0,
        mac_cmd: false,
        command: ctrl,
    }
}
