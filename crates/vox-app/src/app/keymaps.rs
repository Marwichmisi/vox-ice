//! Hotkey name <-> egui::Key tables (remappable actions).
//! Extracted from app.rs; behaviour unchanged.

pub(super) fn key_from_name(name: &str) -> Option<egui::Key> {
    use egui::Key;
    // F-keys first (len > 1 keeps the plain 'F' letter binding).
    if name.len() > 1 {
        if let Some(fnum) = name.strip_prefix('F') {
            return match fnum.parse::<u32>().ok()? {
                1 => Some(Key::F1),
                2 => Some(Key::F2),
                3 => Some(Key::F3),
                4 => Some(Key::F4),
                5 => Some(Key::F5),
                6 => Some(Key::F6),
                7 => Some(Key::F7),
                8 => Some(Key::F8),
                9 => Some(Key::F9),
                10 => Some(Key::F10),
                11 => Some(Key::F11),
                12 => Some(Key::F12),
                _ => None,
            };
        }
    }
    Some(match name {
        "Space" => Key::Space,
        "Tab" => Key::Tab,
        "Backspace" => Key::Backspace,
        "Delete" => Key::Delete,
        "ArrowUp" => Key::ArrowUp,
        "ArrowDown" => Key::ArrowDown,
        "ArrowLeft" => Key::ArrowLeft,
        "ArrowRight" => Key::ArrowRight,
        "Plus" => Key::Plus,
        "Minus" => Key::Minus,
        "PageUp" => Key::PageUp,
        "PageDown" => Key::PageDown,
        "Home" => Key::Home,
        "End" => Key::End,
        "Escape" => Key::Escape,
        "Enter" => Key::Enter,
        "Comma" => Key::Comma,
        "Period" => Key::Period,
        "Colon" => Key::Colon,
        "Semicolon" => Key::Semicolon,
        "Backslash" => Key::Backslash,
        "Slash" => Key::Slash,
        "OpenBracket" => Key::OpenBracket,
        "CloseBracket" => Key::CloseBracket,
        "Backtick" => Key::Backtick,
        "Quote" => Key::Quote,
        _ => {
            if name.len() == 1 {
                let c = name.chars().next()?;
                match c {
                    'A' => Key::A,
                    'B' => Key::B,
                    'C' => Key::C,
                    'D' => Key::D,
                    'E' => Key::E,
                    'F' => Key::F,
                    'G' => Key::G,
                    'H' => Key::H,
                    'I' => Key::I,
                    'J' => Key::J,
                    'K' => Key::K,
                    'L' => Key::L,
                    'M' => Key::M,
                    'N' => Key::N,
                    'O' => Key::O,
                    'P' => Key::P,
                    'Q' => Key::Q,
                    'R' => Key::R,
                    'S' => Key::S,
                    'T' => Key::T,
                    'U' => Key::U,
                    'V' => Key::V,
                    'W' => Key::W,
                    'X' => Key::X,
                    'Y' => Key::Y,
                    'Z' => Key::Z,
                    '0' => Key::Num0,
                    '1' => Key::Num1,
                    '2' => Key::Num2,
                    '3' => Key::Num3,
                    '4' => Key::Num4,
                    '5' => Key::Num5,
                    '6' => Key::Num6,
                    '7' => Key::Num7,
                    '8' => Key::Num8,
                    '9' => Key::Num9,
                    _ => return None,
                }
            } else {
                return None;
            }
        }
    })
}

/// Inverse of `key_from_name` for the supported subset.
pub(super) fn key_name_of(k: egui::Key) -> String {
    use egui::Key;
    match k {
        Key::Space => "Space".into(),
        Key::Tab => "Tab".into(),
        Key::Backspace => "Backspace".into(),
        Key::Delete => "Delete".into(),
        Key::ArrowUp => "ArrowUp".into(),
        Key::ArrowDown => "ArrowDown".into(),
        Key::ArrowLeft => "ArrowLeft".into(),
        Key::ArrowRight => "ArrowRight".into(),
        Key::Plus => "Plus".into(),
        Key::Minus => "Minus".into(),
        Key::Num0 => "0".into(),
        Key::Num1 => "1".into(),
        Key::Num2 => "2".into(),
        Key::Num3 => "3".into(),
        Key::Num4 => "4".into(),
        Key::Num5 => "5".into(),
        Key::Num6 => "6".into(),
        Key::Num7 => "7".into(),
        Key::Num8 => "8".into(),
        Key::Num9 => "9".into(),
        other => format!("{other:?}"),
    }
}
