//! Connected input device discovery from `/sys/class/input`, per-kind setting filtering,
//! and duplicate-device helpers for `input.device` (UI-007).

use std::collections::{BTreeSet, HashMap};
use std::fs;
use std::path::Path;

use crate::list;
use crate::schema::Opt;
use crate::{Table, Value, value};

/// Linux evdev event type and code constants (`linux/input-event-codes.h`).
const EV_KEY: usize = 0x01;
const EV_REL: usize = 0x02;
const EV_ABS: usize = 0x03;

const REL_X: usize = 0x00;
const REL_Y: usize = 0x01;

const ABS_X: usize = 0x00;
const ABS_Y: usize = 0x01;
const ABS_MT_POSITION_X: usize = 0x35;
const ABS_MT_POSITION_Y: usize = 0x36;

/// Standard typing keys used to distinguish real keyboards from power/media buttons.
const KEY_Q: usize = 16;
const KEY_A: usize = 30;
const KEY_Z: usize = 44;

const BTN_LEFT: usize = 0x110;
const BTN_TOOL_PEN: usize = 0x140;
const BTN_TOOL_FINGER: usize = 0x145;

const INPUT_PROP_DIRECT: usize = 0x01;

/// Which kinds of input device an entry represents.
///
/// A single hardware name may expose more than one kind (for example, a combined keyboard and
/// touchpad). An empty set means the device's kind is unknown (for example, disconnected).
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DeviceKinds {
    pub keyboard: bool,
    pub mouse: bool,
    pub touchpad: bool,
}

impl DeviceKinds {
    pub fn is_empty(self) -> bool {
        !self.keyboard && !self.mouse && !self.touchpad
    }

    pub fn union(self, other: Self) -> Self {
        Self {
            keyboard: self.keyboard || other.keyboard,
            mouse: self.mouse || other.mouse,
            touchpad: self.touchpad || other.touchpad,
        }
    }

    /// Whether an `input.device[]` schema option fits this device kind.
    ///
    /// Unknown/disconnected devices (`self.is_empty()`) and unknown future options from a newer
    /// Umbriel are always allowed.
    pub fn fits_option(self, opt_path: &str) -> bool {
        if self.is_empty() {
            return true;
        }
        let Some(key) = opt_path.strip_prefix("input.device[].") else {
            return true;
        };
        match key {
            "name" | "enabled" => true,
            "layout" | "variant" | "model" | "options" | "repeat_delay" | "repeat_rate" => {
                self.keyboard
            }
            "sensitivity" | "accel_profile" | "natural_scroll" | "left_handed" => {
                self.mouse || self.touchpad
            }
            "scroll_button" | "scroll_button_lock" => self.mouse,
            "scroll_method"
            | "tap"
            | "tap_and_drag"
            | "drag_lock"
            | "tap_button_map"
            | "click_method"
            | "disable_while_typing" => self.touchpad,
            _ => true,
        }
    }
}

/// A connected input device discovered from sysfs.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InputDevice {
    pub name: String,
    pub kinds: DeviceKinds,
}

/// Reads connected keyboards, mice, and touchpads from `/sys/class/input`.
pub fn connected() -> Vec<InputDevice> {
    read_from(Path::new("/sys/class/input"))
}

/// Reads connected keyboards, mice, and touchpads from a sysfs-like `input` directory.
///
/// Missing or unreadable directories return an empty list instead of failing.
pub fn read_from(dir: &Path) -> Vec<InputDevice> {
    read_from_with_word_bits(dir, usize::BITS as usize)
}

fn read_from_with_word_bits(dir: &Path, word_bits: usize) -> Vec<InputDevice> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut by_name: HashMap<String, usize> = HashMap::new();
    let mut devices: Vec<InputDevice> = Vec::new();

    for entry in entries.flatten() {
        let file_name = entry.file_name();
        let Some(entry_name) = file_name.to_str() else {
            continue;
        };
        if !entry_name.starts_with("input") {
            continue;
        }
        let path = entry.path();
        let Ok(raw_name) = fs::read_to_string(path.join("name")) else {
            continue;
        };
        let name = raw_name.trim_end_matches(['\r', '\n']);
        if name.trim().is_empty() {
            continue;
        }

        let caps = path.join("capabilities");
        let ev = fs::read_to_string(caps.join("ev")).unwrap_or_default();
        let key = fs::read_to_string(caps.join("key")).unwrap_or_default();
        let rel = fs::read_to_string(caps.join("rel")).unwrap_or_default();
        let abs = fs::read_to_string(caps.join("abs")).unwrap_or_default();
        let props = fs::read_to_string(path.join("properties")).unwrap_or_default();

        let kinds = classify(&ev, &key, &rel, &abs, &props, word_bits);
        if kinds.is_empty() {
            continue;
        }

        if let Some(&idx) = by_name.get(name) {
            devices[idx].kinds = devices[idx].kinds.union(kinds);
        } else {
            by_name.insert(name.to_owned(), devices.len());
            devices.push(InputDevice {
                name: name.to_owned(),
                kinds,
            });
        }
    }

    devices.sort_by(|a, b| {
        a.name
            .to_lowercase()
            .cmp(&b.name.to_lowercase())
            .then_with(|| a.name.cmp(&b.name))
    });
    devices
}

fn classify(
    ev: &str,
    key: &str,
    rel: &str,
    abs: &str,
    props: &str,
    word_bits: usize,
) -> DeviceKinds {
    let ev_key = has_bit(ev, EV_KEY, word_bits);
    let ev_rel = has_bit(ev, EV_REL, word_bits);
    let ev_abs = has_bit(ev, EV_ABS, word_bits);

    let keyboard = ev_key
        && has_bit(key, KEY_Q, word_bits)
        && has_bit(key, KEY_A, word_bits)
        && has_bit(key, KEY_Z, word_bits);

    let has_abs_xy = (has_bit(abs, ABS_X, word_bits) && has_bit(abs, ABS_Y, word_bits))
        || (has_bit(abs, ABS_MT_POSITION_X, word_bits)
            && has_bit(abs, ABS_MT_POSITION_Y, word_bits));
    let touchpad = ev_abs
        && ev_key
        && has_abs_xy
        && has_bit(key, BTN_TOOL_FINGER, word_bits)
        && !has_bit(props, INPUT_PROP_DIRECT, word_bits)
        && !has_bit(key, BTN_TOOL_PEN, word_bits);

    let mouse = ev_rel
        && ev_key
        && has_bit(rel, REL_X, word_bits)
        && has_bit(rel, REL_Y, word_bits)
        && has_bit(key, BTN_LEFT, word_bits)
        && !touchpad;

    DeviceKinds {
        keyboard,
        mouse,
        touchpad,
    }
}

/// Tests whether `bit` is set in a sysfs hex bitmap (most-significant word first).
fn has_bit(bitmap: &str, bit: usize, word_bits: usize) -> bool {
    if word_bits == 0 {
        return false;
    }
    let word_index = bit / word_bits;
    let bit_offset = bit % word_bits;
    let Some(word) = bitmap.split_whitespace().rev().nth(word_index) else {
        return false;
    };
    let Ok(value) = u128::from_str_radix(word, 16) else {
        return false;
    };
    ((value >> bit_offset) & 1) != 0
}

/// Creates a new `input.device` entry for `name`.
pub fn entry_for_device(name: &str) -> Table {
    let mut entry = Table::new();
    value::set(&mut entry, &["name".into()], Value::String(name.to_owned()));
    entry
}

/// Creates a new blank `input.device` entry with `name` ready to be filled in.
pub fn blank_entry() -> Table {
    entry_for_device("")
}

/// Copies the device entry at `index` without duplicating its `name` (clearing `name` on the copy).
pub fn copy_entry(entries: &mut Vec<Table>, index: usize) -> Option<usize> {
    let copied = list::copy(entries, index)?;
    if let Some(entry) = entries.get_mut(copied) {
        value::set(entry, &["name".into()], Value::String(String::new()));
    }
    Some(copied)
}

/// Returns the non-empty device `name` of an `input.device` entry, if set.
pub fn entry_name(entry: &Table) -> Option<&str> {
    entry
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
}

/// Looks up the detected [`DeviceKinds`] for `name` among connected devices.
pub fn kinds_for_name(devices: &[InputDevice], name: Option<&str>) -> DeviceKinds {
    let Some(name) = name else {
        return DeviceKinds::default();
    };
    devices
        .iter()
        .find(|d| d.name == name)
        .map(|d| d.kinds)
        .unwrap_or_default()
}

/// Exact device names contributed by external include files (not in `saved`).
pub fn external_names(effective: &Table, saved: &Table) -> BTreeSet<String> {
    let path = vec!["input".to_owned(), "device".to_owned()];
    let mut counts: HashMap<String, usize> = HashMap::new();
    for entry in list::entries(effective, &path) {
        if let Some(name) = entry_name(&entry) {
            *counts.entry(name.to_owned()).or_insert(0) += 1;
        }
    }
    for entry in list::entries(saved, &path) {
        if let Some(name) = entry_name(&entry)
            && let Some(count) = counts.get_mut(name)
        {
            *count = count.saturating_sub(1);
        }
    }
    counts
        .into_iter()
        .filter_map(|(name, count)| (count > 0).then_some(name))
        .collect()
}

/// Whether `name` is already used by another entry in `entries` (excluding `exclude_index`)
/// or by an external include file. Matches Umbriel's case-sensitive duplicate check.
pub fn is_name_used(
    entries: &[Table],
    external: &BTreeSet<String>,
    name: &str,
    exclude_index: Option<usize>,
) -> bool {
    if name.is_empty() {
        return false;
    }
    if external.contains(name) {
        return true;
    }
    entries
        .iter()
        .enumerate()
        .any(|(i, entry)| Some(i) != exclude_index && entry_name(entry) == Some(name))
}

/// Connected devices that are not already used by another entry (excluding `exclude_index`)
/// or an external include file.
pub fn available_devices<'a>(
    devices: &'a [InputDevice],
    entries: &[Table],
    external: &BTreeSet<String>,
    exclude_index: Option<usize>,
) -> Vec<&'a InputDevice> {
    devices
        .iter()
        .filter(|d| !is_name_used(entries, external, &d.name, exclude_index))
        .collect()
}

/// Schema options not yet set on `entry` that fit the device's kind.
pub fn available_options<'a>(
    entry: &Table,
    options: &'a [Opt],
    devices: &[InputDevice],
) -> Vec<&'a Opt> {
    let kinds = kinds_for_name(devices, entry_name(entry));
    list::available_options(entry, "input.device", options)
        .into_iter()
        .filter(|opt| kinds.fits_option(&opt.path))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[allow(clippy::too_many_arguments)]
    fn write_device(
        root: &Path,
        node: &str,
        name: &str,
        ev: &str,
        key: &str,
        rel: &str,
        abs: &str,
        props: &str,
    ) {
        let dir = root.join(node);
        let caps = dir.join("capabilities");
        fs::create_dir_all(&caps).unwrap();
        fs::write(dir.join("name"), format!("{name}\n")).unwrap();
        fs::write(caps.join("ev"), format!("{ev}\n")).unwrap();
        fs::write(caps.join("key"), format!("{key}\n")).unwrap();
        fs::write(caps.join("rel"), format!("{rel}\n")).unwrap();
        fs::write(caps.join("abs"), format!("{abs}\n")).unwrap();
        if !props.is_empty() {
            fs::write(dir.join("properties"), format!("{props}\n")).unwrap();
        }
    }

    fn opt(path: &str) -> Opt {
        Opt {
            path: path.into(),
            kind: "bool".into(),
            format: None,
            min: None,
            max: None,
            values: Vec::new(),
            default: None,
        }
    }

    #[test]
    fn list04_read_from_classifies_connected_devices_and_skips_non_inputs() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path();

        // Real keyboard (AT Translated Set 2 keyboard capabilities from 64-bit Linux).
        write_device(
            root,
            "input3",
            "AT Translated Set 2 keyboard",
            "120013",
            "40000 0 0 0 0 402000001 ff803078f800d001 feffffdfffcfffff fffffffffffffffe",
            "0",
            "0",
            "",
        );
        // Real mouse.
        write_device(
            root,
            "input9",
            "Logitech MX Master 3",
            "17",
            "30000 0 0 0 0",
            "1943",
            "0",
            "",
        );
        // Real touchpad.
        write_device(
            root,
            "input10",
            "PNP0C50:0b 093A:0255 Touchpad",
            "1b",
            "e520 30000 0 0 0 0",
            "0",
            "2e0800000000003",
            "",
        );
        // Direct touchscreen (has INPUT_PROP_DIRECT = bit 1 -> hex 2) should NOT be a touchpad.
        write_device(
            root,
            "input11",
            "ELAN Touchscreen",
            "1b",
            "e520 30000 0 0 0 0",
            "0",
            "2e0800000000003",
            "2",
        );
        // Non-input devices (Lid Switch, Power Button, PC Speaker) should be skipped.
        write_device(root, "input0", "Lid Switch", "21", "0", "0", "0", "");
        write_device(
            root,
            "input1",
            "Power Button",
            "3",
            "8000 10000000000000 0",
            "0",
            "0",
            "",
        );
        write_device(root, "input6", "PC Speaker", "40001", "0", "0", "0", "");
        // Non-input directory name (`event3`) should be ignored.
        write_device(
            root,
            "event3",
            "Ignored Event Node",
            "17",
            "30000 0 0 0 0",
            "1943",
            "0",
            "",
        );
        // Two nodes sharing one name (keyboard + mouse dongle) merge their kinds.
        write_device(
            root,
            "input20",
            "Combo Receiver",
            "120013",
            "40000 0 0 0 0 402000001 ff803078f800d001 feffffdfffcfffff fffffffffffffffe",
            "0",
            "0",
            "",
        );
        write_device(
            root,
            "input21",
            "Combo Receiver",
            "17",
            "30000 0 0 0 0",
            "1943",
            "0",
            "",
        );

        let devices = read_from_with_word_bits(root, 64);
        assert_eq!(
            devices,
            vec![
                InputDevice {
                    name: "AT Translated Set 2 keyboard".into(),
                    kinds: DeviceKinds {
                        keyboard: true,
                        mouse: false,
                        touchpad: false,
                    },
                },
                InputDevice {
                    name: "Combo Receiver".into(),
                    kinds: DeviceKinds {
                        keyboard: true,
                        mouse: true,
                        touchpad: false,
                    },
                },
                InputDevice {
                    name: "Logitech MX Master 3".into(),
                    kinds: DeviceKinds {
                        keyboard: false,
                        mouse: true,
                        touchpad: false,
                    },
                },
                InputDevice {
                    name: "PNP0C50:0b 093A:0255 Touchpad".into(),
                    kinds: DeviceKinds {
                        keyboard: false,
                        mouse: false,
                        touchpad: true,
                    },
                },
            ]
        );
    }

    #[test]
    fn list04_available_options_filter_by_device_kind() {
        let schema = vec![
            opt("input.device[].name"),
            opt("input.device[].enabled"),
            opt("input.device[].layout"),
            opt("input.device[].repeat_delay"),
            opt("input.device[].sensitivity"),
            opt("input.device[].natural_scroll"),
            opt("input.device[].scroll_button"),
            opt("input.device[].tap"),
            opt("input.device[].disable_while_typing"),
            opt("input.device[].future_option"),
        ];
        let devices = vec![
            InputDevice {
                name: "My Keyboard".into(),
                kinds: DeviceKinds {
                    keyboard: true,
                    mouse: false,
                    touchpad: false,
                },
            },
            InputDevice {
                name: "My Mouse".into(),
                kinds: DeviceKinds {
                    keyboard: false,
                    mouse: true,
                    touchpad: false,
                },
            },
            InputDevice {
                name: "My Touchpad".into(),
                kinds: DeviceKinds {
                    keyboard: false,
                    mouse: false,
                    touchpad: true,
                },
            },
        ];

        let paths = |name: &str| -> Vec<&str> {
            let entry = entry_for_device(name);
            available_options(&entry, &schema, &devices)
                .into_iter()
                .map(|o| o.path.as_str())
                .collect()
        };

        assert_eq!(
            paths("My Keyboard"),
            vec![
                "input.device[].enabled",
                "input.device[].layout",
                "input.device[].repeat_delay",
                "input.device[].future_option",
            ]
        );
        assert_eq!(
            paths("My Mouse"),
            vec![
                "input.device[].enabled",
                "input.device[].sensitivity",
                "input.device[].natural_scroll",
                "input.device[].scroll_button",
                "input.device[].future_option",
            ]
        );
        assert_eq!(
            paths("My Touchpad"),
            vec![
                "input.device[].enabled",
                "input.device[].sensitivity",
                "input.device[].natural_scroll",
                "input.device[].tap",
                "input.device[].disable_while_typing",
                "input.device[].future_option",
            ]
        );
        // Disconnected/unknown device gets all remaining options.
        assert_eq!(paths("Disconnected Device").len(), schema.len() - 1);
    }

    #[test]
    fn list04_duplicate_detection_and_copy_prevent_duplicate_devices() {
        let devices = vec![
            InputDevice {
                name: "Keyboard A".into(),
                kinds: DeviceKinds {
                    keyboard: true,
                    ..Default::default()
                },
            },
            InputDevice {
                name: "Mouse B".into(),
                kinds: DeviceKinds {
                    mouse: true,
                    ..Default::default()
                },
            },
            InputDevice {
                name: "External Pad".into(),
                kinds: DeviceKinds {
                    touchpad: true,
                    ..Default::default()
                },
            },
        ];
        let mut entries = vec![entry_for_device("Keyboard A")];
        let external = BTreeSet::from(["External Pad".to_owned()]);

        // Adding a new entry omits Keyboard A and External Pad.
        let for_new: Vec<&str> = available_devices(&devices, &entries, &external, None)
            .into_iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(for_new, vec!["Mouse B"]);

        // Editing entry 0 still allows Keyboard A (its own name) and Mouse B, not External Pad.
        let for_existing: Vec<&str> = available_devices(&devices, &entries, &external, Some(0))
            .into_iter()
            .map(|d| d.name.as_str())
            .collect();
        assert_eq!(for_existing, vec!["Keyboard A", "Mouse B"]);

        // Case-sensitive exact check matches Umbriel.
        assert!(is_name_used(&entries, &external, "Keyboard A", None));
        assert!(!is_name_used(&entries, &external, "keyboard a", None));
        assert!(is_name_used(&entries, &external, "External Pad", Some(0)));

        // Copying an entry clears `name` so copying never creates a duplicate.
        let copied = copy_entry(&mut entries, 0).unwrap();
        assert_eq!(copied, 1);
        assert_eq!(entry_name(&entries[0]), Some("Keyboard A"));
        assert_eq!(entry_name(&entries[1]), None);
    }
}
