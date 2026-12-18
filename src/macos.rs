//! macOS front end: a global keyboard event tap and the shared audio engine.

use crate::audio::{self, Msg, VOLUME};
use crate::{keys, pack};
use rdev::{grab, Button, Event, EventType, Key};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::Arc;
use std::time::Duration;

const USAGE: &str = "usage: clickity PACK.zip [--mouse MOUSEPACK.zip] [--volume 0-200] [--demo | --check]";

fn sound_key(key: Key) -> Option<u8> {
    let name = match key {
        Key::Escape => "Escape",
        Key::Num1 => "Digit1",
        Key::Num2 => "Digit2",
        Key::Num3 => "Digit3",
        Key::Num4 => "Digit4",
        Key::Num5 => "Digit5",
        Key::Num6 => "Digit6",
        Key::Num7 => "Digit7",
        Key::Num8 => "Digit8",
        Key::Num9 => "Digit9",
        Key::Num0 => "Digit0",
        Key::Minus => "Minus",
        Key::Equal => "Equal",
        Key::Backspace => "Backspace",
        Key::Tab => "Tab",
        Key::KeyQ => "KeyQ",
        Key::KeyW => "KeyW",
        Key::KeyE => "KeyE",
        Key::KeyR => "KeyR",
        Key::KeyT => "KeyT",
        Key::KeyY => "KeyY",
        Key::KeyU => "KeyU",
        Key::KeyI => "KeyI",
        Key::KeyO => "KeyO",
        Key::KeyP => "KeyP",
        Key::LeftBracket => "BracketLeft",
        Key::RightBracket => "BracketRight",
        Key::Return => "Enter",
        Key::ControlLeft => "ControlLeft",
        Key::KeyA => "KeyA",
        Key::KeyS => "KeyS",
        Key::KeyD => "KeyD",
        Key::KeyF => "KeyF",
        Key::KeyG => "KeyG",
        Key::KeyH => "KeyH",
        Key::KeyJ => "KeyJ",
        Key::KeyK => "KeyK",
        Key::KeyL => "KeyL",
        Key::SemiColon => "Semicolon",
        Key::Quote => "Quote",
        Key::BackQuote => "Backquote",
        Key::ShiftLeft => "ShiftLeft",
        Key::BackSlash => "Backslash",
        Key::KeyZ => "KeyZ",
        Key::KeyX => "KeyX",
        Key::KeyC => "KeyC",
        Key::KeyV => "KeyV",
        Key::KeyB => "KeyB",
        Key::KeyN => "KeyN",
        Key::KeyM => "KeyM",
        Key::Comma => "Comma",
        Key::Dot => "Period",
        Key::Slash => "Slash",
        Key::ShiftRight => "ShiftRight",
        Key::KpMultiply => "NumpadMultiply",
        Key::Alt => "AltLeft",
        Key::Space => "Space",
        Key::CapsLock => "CapsLock",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::NumLock => "NumLock",
        Key::ScrollLock => "ScrollLock",
        Key::Kp7 => "Numpad7",
        Key::Kp8 => "Numpad8",
        Key::Kp9 => "Numpad9",
        Key::KpMinus => "NumpadSubtract",
        Key::Kp4 => "Numpad4",
        Key::Kp5 => "Numpad5",
        Key::Kp6 => "Numpad6",
        Key::KpPlus => "NumpadAdd",
        Key::Kp1 => "Numpad1",
        Key::Kp2 => "Numpad2",
        Key::Kp3 => "Numpad3",
        Key::Kp0 => "Numpad0",
        Key::KpDelete => "NumpadDecimal",
        Key::IntlBackslash => "IntlBackslash",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::KpReturn => "NumpadEnter",
        Key::ControlRight => "ControlRight",
        Key::KpDivide => "NumpadDivide",
        Key::PrintScreen => "PrintScreen",
        Key::AltGr => "AltRight",
        Key::Pause => "Pause",
        Key::Home => "Home",
        Key::UpArrow => "ArrowUp",
        Key::PageUp => "PageUp",
        Key::LeftArrow => "ArrowLeft",
        Key::RightArrow => "ArrowRight",
        Key::End => "End",
        Key::DownArrow => "ArrowDown",
        Key::PageDown => "PageDown",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::MetaLeft => "MetaLeft",
        Key::MetaRight => "MetaRight",
        _ => return None,
    };
    keys::from_name(name)
}

fn mouse_button(button: Button) -> Option<u8> {
    Some(match button {
        Button::Left => keys::MOUSE_LEFT,
        Button::Right => keys::MOUSE_RIGHT,
        Button::Middle => keys::MOUSE_MIDDLE,
        Button::Unknown(_) => return None,
    })
}

pub fn run() {
    let mut args = std::env::args_os().skip(1);
    let (mut path, mut demo, mut check, mut mouse_path) = (None, false, false, None);
    while let Some(arg) = args.next() {
        match arg.to_str() {
            Some("--mouse") => mouse_path = args.next().map(PathBuf::from),
            Some("--volume") => {
                let volume = args.next().and_then(|v| v.to_str()?.parse::<u32>().ok());
                let Some(volume) = volume.filter(|v| *v <= 200) else {
                    eprintln!("volume must be between 0 and 200");
                    std::process::exit(2);
                };
                VOLUME.store(volume, Ordering::Relaxed);
            }
            Some("--demo") => demo = true,
            Some("--check") => check = true,
            Some("-h" | "--help") => return println!("{USAGE}"),
            _ => path = Some(arg),
        }
    }

    let Some(path) = path else {
        eprintln!("{USAGE}");
        std::process::exit(2);
    };
    let path = PathBuf::from(path);
    let pack = match pack::load(&path) {
        Ok(pack) => Arc::new(pack),
        Err(error) => {
            eprintln!("error: {error}");
            std::process::exit(1);
        }
    };
    println!(
        "{}: {} keys, {} sounds, {} KB of audio in memory",
        pack.name,
        pack.defined_keys(),
        pack.clips.len(),
        pack.pcm_bytes() / 1024
    );
    if check {
        return;
    }

    let tx = audio::start();
    if pack.defines_mouse() && !pack.defines_keyboard() {
        let _ = tx.send(Msg::LoadMouse(pack));
    } else {
        let _ = tx.send(Msg::LoadKb(pack));
    }
    if let Some(mpath) = &mouse_path {
        match pack::load(mpath) {
            Ok(mp) => {
                let _ = tx.send(Msg::LoadMouse(Arc::new(mp)));
            }
            Err(e) => eprintln!("error: {e}"),
        }
    }
    if demo {
        for name in ["KeyH", "KeyE", "KeyL", "KeyL", "KeyO", "Space", "Enter"] {
            let key = keys::from_name(name).unwrap();
            for pressed in [true, false] {
                let _ = tx.send(Msg::Key { key, pressed });
                std::thread::sleep(Duration::from_millis(90));
            }
        }
    }

    // `grab` needs an `Fn` callback, so the held-key flags use atomics instead of `&mut`.
    let held: [AtomicBool; 256] = std::array::from_fn(|_| AtomicBool::new(false));
    let callback = move |event: Event| -> Option<Event> {
        let (code, pressed) = match &event.event_type {
            EventType::KeyPress(key) => match sound_key(*key) {
                Some(code) => (code, true),
                None => return Some(event),
            },
            EventType::KeyRelease(key) => match sound_key(*key) {
                Some(code) => (code, false),
                None => return Some(event),
            },
            EventType::ButtonPress(button) => match mouse_button(*button) {
                Some(code) => (code, true),
                None => return Some(event),
            },
            EventType::ButtonRelease(button) => match mouse_button(*button) {
                Some(code) => (code, false),
                None => return Some(event),
            },
            _ => return Some(event),
        };
        let repeat = held[code as usize].swap(pressed, Ordering::Relaxed) && pressed;
        if !repeat {
            let _ = tx.send(Msg::Key { key: code, pressed });
        }
        Some(event)
    };
    if let Err(error) = grab(callback) {
        eprintln!(
            "keyboard monitoring failed: {error:?}\nAllow the app that launched Clickity (such as Terminal) in System Settings > Privacy & Security > Accessibility, then run it again."
        );
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    use super::{mouse_button, sound_key};
    use rdev::{Button, Key};

    #[test]
    fn maps_standard_and_extended_keys() {
        assert_eq!(sound_key(Key::KeyA), crate::keys::from_name("KeyA"));
        assert_eq!(sound_key(Key::Return), crate::keys::from_name("Enter"));
        assert_eq!(
            sound_key(Key::KpReturn),
            crate::keys::from_name("NumpadEnter")
        );
        assert_eq!(sound_key(Key::UpArrow), crate::keys::from_name("ArrowUp"));
    }

    #[test]
    fn maps_mouse_buttons() {
        assert_eq!(mouse_button(Button::Left), Some(crate::keys::MOUSE_LEFT));
        assert_eq!(mouse_button(Button::Right), Some(crate::keys::MOUSE_RIGHT));
        assert_eq!(mouse_button(Button::Middle), Some(crate::keys::MOUSE_MIDDLE));
        assert_eq!(mouse_button(Button::Unknown(8)), None);
    }
}