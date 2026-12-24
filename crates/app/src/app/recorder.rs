//! Shared key (and optional pointer) chord recorder used by keyboard shortcuts (UI-003) and
//! app shortcuts (UI-010).

use std::collections::BTreeSet;

use eframe::egui;
use umbriel_config_core::keybinds::{self, Modifier};

use crate::text::Text;

pub(crate) struct Recording<T> {
    pub(crate) target: T,
    pub(crate) modifiers: BTreeSet<Modifier>,
    /// Skip input on the frame that opened recording so clicking "Record" is not captured.
    pub(crate) just_started: bool,
}

impl<T> Recording<T> {
    pub(crate) fn start(target: T) -> Self {
        Self {
            target,
            modifiers: BTreeSet::new(),
            just_started: true,
        }
    }
}

pub(crate) enum Outcome {
    Captured(String),
    Cancelled,
    Active,
}

/// Draws the chord recorder UI and processes keyboard (and optionally mouse/wheel) input.
pub(crate) fn show<T>(
    ui: &mut egui::Ui,
    text: &Text,
    rec: &mut Recording<T>,
    allow_pointer: bool,
) -> Outcome {
    let mut captured = None;
    let mut cancelled = false;

    egui::Frame::group(ui.style()).show(ui, |ui| {
        ui.horizontal_wrapped(|ui| {
            ui.label(text.get("shortcut-record-modifiers"));
            for (modifier, id) in [
                (Modifier::Mod, "shortcut-mod"),
                (Modifier::Super, "shortcut-super"),
                (Modifier::Ctrl, "shortcut-ctrl"),
                (Modifier::Alt, "shortcut-alt"),
                (Modifier::Shift, "shortcut-shift"),
            ] {
                let mut on = rec.modifiers.contains(&modifier);
                if ui.checkbox(&mut on, text.get(id)).changed() {
                    if on {
                        rec.modifiers.insert(modifier);
                    } else {
                        rec.modifiers.remove(&modifier);
                    }
                }
            }
        });

        let prompt = if allow_pointer {
            text.get("shortcut-record-prompt")
        } else {
            text.get("app-shortcut-record-prompt")
        };
        let capture = ui.add(egui::Button::new(prompt));
        let cancel = ui.small_button(text.get("cancel"));
        if cancel.clicked() {
            cancelled = true;
        }

        if rec.just_started {
            rec.just_started = false;
        } else if !cancelled {
            let super_held =
                ui.input(|i| i.key_down(egui::Key::SuperLeft) || i.key_down(egui::Key::SuperRight));
            let current_modifiers = ui.input(|i| i.modifiers);
            let pointer_in_capture = ui.input(|i| {
                i.pointer
                    .hover_pos()
                    .is_some_and(|p| capture.rect.contains(p))
            });
            let events = ui.input(|i| i.events.clone());
            let mut consumed_key: Option<(egui::Modifiers, egui::Key)> = None;
            let mut consumed_index: Option<usize> = None;
            for (index, event) in events.into_iter().enumerate() {
                match event {
                    egui::Event::Key {
                        key,
                        pressed: true,
                        modifiers,
                        ..
                    } => {
                        if is_modifier_key(key) {
                            continue;
                        }
                        let mods = collect_modifiers(&rec.modifiers, modifiers, super_held);
                        if key == egui::Key::Escape && mods.is_empty() {
                            cancelled = true;
                            consumed_key = Some((modifiers, key));
                            break;
                        }
                        if let Some(name) = key_name(key) {
                            captured = Some(keybinds::format_chord(&mods, name));
                            consumed_key = Some((modifiers, key));
                            break;
                        }
                    }
                    egui::Event::Copy
                    | egui::Event::Cut
                    | egui::Event::Paste(_)
                    | egui::Event::PasteImage(_) => {
                        let key = match event {
                            egui::Event::Copy => "C",
                            egui::Event::Cut => "X",
                            egui::Event::Paste(_) | egui::Event::PasteImage(_) => "V",
                            _ => unreachable!(),
                        };
                        let mut mods =
                            collect_modifiers(&rec.modifiers, current_modifiers, super_held);
                        if !mods.contains(&Modifier::Ctrl) {
                            mods.push(Modifier::Ctrl);
                        }
                        captured = Some(keybinds::format_chord(&mods, key));
                        consumed_index = Some(index);
                        break;
                    }
                    egui::Event::PointerButton {
                        pos,
                        button,
                        pressed: true,
                        modifiers,
                    } if allow_pointer && capture.rect.contains(pos) => {
                        let mods = collect_modifiers(&rec.modifiers, modifiers, super_held);
                        captured = Some(keybinds::format_chord(&mods, mouse_button_name(button)));
                        break;
                    }
                    egui::Event::MouseWheel {
                        delta, modifiers, ..
                    } if allow_pointer
                        && (capture.hovered() || pointer_in_capture)
                        && delta != egui::Vec2::ZERO =>
                    {
                        let mods = collect_modifiers(&rec.modifiers, modifiers, super_held);
                        captured = Some(keybinds::format_chord(&mods, wheel_name(delta)));
                        break;
                    }
                    _ => {}
                }
            }
            if let Some((modifiers, key)) = consumed_key {
                ui.input_mut(|i| {
                    i.consume_key(modifiers, key);
                });
            } else if let Some(index) = consumed_index {
                ui.input_mut(|i| {
                    if index < i.events.len() {
                        i.events.remove(index);
                    }
                });
            }
        }
    });

    if let Some(chord) = captured {
        Outcome::Captured(chord)
    } else if cancelled {
        Outcome::Cancelled
    } else {
        Outcome::Active
    }
}

fn collect_modifiers(
    toggled: &BTreeSet<Modifier>,
    event_mods: egui::Modifiers,
    super_held: bool,
) -> Vec<Modifier> {
    let mut mods: BTreeSet<Modifier> = toggled.clone();
    if event_mods.ctrl {
        mods.insert(Modifier::Ctrl);
    }
    if event_mods.alt {
        mods.insert(Modifier::Alt);
    }
    if event_mods.shift {
        mods.insert(Modifier::Shift);
    }
    if event_mods.mac_cmd || super_held {
        mods.insert(Modifier::Super);
    }
    mods.into_iter().collect()
}

fn is_modifier_key(key: egui::Key) -> bool {
    matches!(
        key,
        egui::Key::ShiftLeft
            | egui::Key::ShiftRight
            | egui::Key::ControlLeft
            | egui::Key::ControlRight
            | egui::Key::AltLeft
            | egui::Key::AltRight
            | egui::Key::SuperLeft
            | egui::Key::SuperRight
    )
}

fn mouse_button_name(button: egui::PointerButton) -> &'static str {
    match button {
        egui::PointerButton::Primary => "MouseLeft",
        egui::PointerButton::Secondary => "MouseRight",
        egui::PointerButton::Middle => "MouseMiddle",
        egui::PointerButton::Extra1 => "MouseBack",
        egui::PointerButton::Extra2 => "MouseForward",
    }
}

fn wheel_name(delta: egui::Vec2) -> &'static str {
    if delta.y.abs() >= delta.x.abs() {
        if delta.y > 0.0 {
            "WheelUp"
        } else {
            "WheelDown"
        }
    } else if delta.x > 0.0 {
        "WheelLeft"
    } else {
        "WheelRight"
    }
}

/// Maps an `egui::Key` to the XKB keysym name accepted by Umbriel.
fn key_name(key: egui::Key) -> Option<&'static str> {
    use egui::Key;
    Some(match key {
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::ArrowUp => "Up",
        Key::Escape => "Escape",
        Key::Tab => "Tab",
        Key::Backspace => "BackSpace",
        Key::Enter => "Return",
        Key::Space => "Space",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "Page_Up",
        Key::PageDown => "Page_Down",
        Key::Colon => "Colon",
        Key::Comma => "Comma",
        Key::Backslash => "Backslash",
        Key::Slash => "Slash",
        Key::Pipe => "Bar",
        Key::Questionmark => "Question",
        Key::Exclamationmark => "Exclam",
        Key::OpenBracket => "BracketLeft",
        Key::CloseBracket => "BracketRight",
        Key::OpenCurlyBracket => "BraceLeft",
        Key::CloseCurlyBracket => "BraceRight",
        Key::Backtick => "Grave",
        Key::Minus => "Minus",
        Key::Period => "Period",
        Key::Plus => "Plus",
        Key::Equals => "Equal",
        Key::Semicolon => "Semicolon",
        Key::Quote => "Apostrophe",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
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
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::F13 => "F13",
        Key::F14 => "F14",
        Key::F15 => "F15",
        Key::F16 => "F16",
        Key::F17 => "F17",
        Key::F18 => "F18",
        Key::F19 => "F19",
        Key::F20 => "F20",
        Key::F21 => "F21",
        Key::F22 => "F22",
        Key::F23 => "F23",
        Key::F24 => "F24",
        Key::F25 => "F25",
        Key::F26 => "F26",
        Key::F27 => "F27",
        Key::F28 => "F28",
        Key::F29 => "F29",
        Key::F30 => "F30",
        Key::F31 => "F31",
        Key::F32 => "F32",
        Key::F33 => "F33",
        Key::F34 => "F34",
        Key::F35 => "F35",
        Key::BrowserBack => "XF86Back",
        Key::BrowserForward => "XF86Forward",
        Key::BrowserRefresh => "XF86Reload",
        Key::BrowserSearch => "XF86Search",
        Key::BrowserHome => "XF86HomePage",
        Key::BrowserFavorites => "XF86Favorites",
        Key::BrowserStop => "XF86Stop",
        Key::MediaPlayPause => "XF86AudioPlay",
        Key::MediaTrackNext => "XF86AudioNext",
        Key::MediaTrackPrevious => "XF86AudioPrev",
        Key::MediaStop => "XF86AudioStop",
        Key::AudioVolumeMute => "XF86AudioMute",
        Key::AudioVolumeDown => "XF86AudioLowerVolume",
        Key::AudioVolumeUp => "XF86AudioRaiseVolume",
        Key::LaunchMail => "XF86Mail",
        Key::LaunchApp1 => "XF86Launch1",
        Key::LaunchApp2 => "XF86Launch2",
        Key::CapsLock => "Caps_Lock",
        Key::NumLock => "Num_Lock",
        Key::ScrollLock => "Scroll_Lock",
        Key::PrintScreen => "Print",
        Key::Pause => "Pause",
        Key::Menu => "Menu",
        Key::Eject => "XF86Eject",
        Key::Help => "Help",
        Key::Power => "XF86PowerOff",
        Key::Sleep => "XF86Sleep",
        Key::Clear => "Clear",
        _ => return None,
    })
}
