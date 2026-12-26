//! The window with the schema of an Umbriel this app does not know (REL-03).

use std::fs;
use std::time::Duration;

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{By, Queryable};
use serde_json::{Value as Json, json};

use super::tests::{scripted_umbriel, settle, wrapped_umbriel};
use super::*;

const NEWER: &str = include_str!("../../../core/tests/data/newer-schema.json");
const NO_EDITOR: &str = "This app cannot change this setting yet";

type Window = Harness<'static, App>;

/// Opens a managed configuration with a first monitor, which is never one of this computer.
fn open(temp: &tempfile::TempDir, umbriel: Umbriel, config: &str) -> (Store, Window) {
    let store = Store {
        config_dir: temp.path().join("config"),
        state_dir: temp.path().join("state"),
    };
    fs::create_dir_all(&store.config_dir).unwrap();
    fs::write(store.root(), config).unwrap();
    let sections = umbriel.schema().unwrap().sections();
    let plan = store.plan(&sections, &umbriel).unwrap();
    store.take_over(&plan).unwrap();
    let opened = store.clone();
    let mut ui = Harness::builder()
        .with_size([1000.0, 1400.0])
        .build_eframe(move |cc| {
            sidebar::install_icons(&cc.egui_ctx);
            let settings = super::tests::settings(&opened);
            App::new(umbriel, opened, settings, false, Text::new("en-US")).unwrap()
        });
    let monitor = json!({
        "name": "DP-1", "scale": 1.0, "transform": "normal", "position": { "x": 0, "y": 0 },
        "modes": [{ "width": 1920, "height": 1080, "refresh_mhz": 60000, "current": true }],
    });
    super::tests::made_up_session(ui.state_mut());
    ui.state_mut().monitors = vec![serde_json::from_value(monitor).unwrap()];
    ui.run();
    (store, ui)
}

/// Needs no Umbriel: the script answers with the changed schema and accepts every configuration.
pub(super) fn open_newer(config: &str) -> (tempfile::TempDir, Store, Window) {
    let temp = tempfile::tempdir().unwrap();
    let schema = temp.path().join("schema.json");
    fs::write(&schema, NEWER).unwrap();
    let script = format!(
        "#!/bin/sh\ncase \"$1 $2\" in\n\
         'config schema') cat '{}';;\n\
         'config validate') echo '{{\"valid\": true, \"diagnostics\": []}}';;\n\
         *) exit 1;;\nesac\n",
        schema.display()
    );
    let umbriel = scripted_umbriel(&temp, &script, Duration::from_secs(5));
    let (store, ui) = open(&temp, umbriel, config);
    (temp, store, ui)
}

pub(super) fn go_to(ui: &mut Window, section: &str) {
    ui.state_mut().section = section.to_owned();
    ui.run();
}

fn count(ui: &Window, label: &str) -> usize {
    ui.query_all_by_label(label).count()
}

#[test]
fn rel03_the_window_states_the_tested_versions() {
    let (_temp, _store, mut ui) = open_newer("");
    let tested = format!("Tested with Umbriel {}.", TESTED_VERSIONS.join(", "));
    ui.get_by_label(&tested);
    // It wraps inside the menu.
    let note = ui.get_by_label_contains("You have Umbriel 9.0.0.").rect();
    assert!(note.right() <= 290.0 && note.height() > 20.0, "{note:?}");

    ui.state_mut().schema.version = TESTED_VERSIONS[0].into();
    ui.run();
    ui.get_by_label(&tested);
    assert!(ui.query_by_label_contains("You have Umbriel").is_none());
}

#[test]
fn rel03_unknown_settings_and_types_are_shown() {
    let (_temp, _store, mut ui) = open_newer("");
    // Without the usual first section, another one is open.
    assert!(ui.state().pages.contains(&ui.state().section));
    for section in ui.state().pages.clone() {
        go_to(&mut ui, &section);
        assert_eq!(count(&ui, "Nothing to show."), 0, "{section}");
    }

    go_to(&mut ui, "future");
    for path in ["switch", "shape", "odd", "reversed", "numbered", "mixed"] {
        ui.get_by_label(&format!("future.{path}"));
    }
    ui.get(By::new().label("Switch").role(Role::CheckBox));
    // The polygon, the odd one, the numbered menu, and the collections of names and words.
    assert_eq!(count(&ui, NO_EDITOR), 5);
    // A default that is no number is not shown as one.
    assert_eq!(count(&ui, "Not set"), 1);

    go_to(&mut ui, "standalone");
    ui.get(By::new().label("Standalone").role(Role::CheckBox));

    go_to(&mut ui, "output");
    ui.get_by_label("Future glow");
    assert_eq!(count(&ui, NO_EDITOR), 1);
}

#[test]
fn rel03_unknown_settings_can_be_changed_and_saved() {
    let (_temp, store, mut ui) = open_newer("[future]\nshape = { sides = 5 }\n");
    go_to(&mut ui, "future");
    ui.get(By::new().label("Switch").role(Role::CheckBox))
        .click();
    ui.run();
    ui.get_by_label("Save").click();
    settle(&mut ui);
    ui.get_by_label("Saved.");
    let saved = fs::read_to_string(store.config_dir.join("sections/future.toml")).unwrap();
    let saved: Table = saved.parse().unwrap();
    let expected: Table = "[future]\nswitch = true\nshape = { sides = 5 }"
        .parse()
        .unwrap();
    assert_eq!(saved, expected);
}

#[test]
fn rel03_showing_a_value_outside_new_limits_does_not_change_it() {
    // The limit for the gap is 100.
    let (_temp, _store, mut ui) = open_newer("[layout]\ngap = 300\n[future]\nmixed = -4\n");
    for section in ["layout", "future"] {
        go_to(&mut ui, section);
        assert!(!ui.state().dirty(), "{section}");
    }
}

/// Presses Tab until the focus has been everywhere. Returns how often it was in a number box.
fn tab_through(ui: &mut Window) -> usize {
    let mut boxes = 0;
    for _ in 0..80 {
        ui.key_press(egui::Key::Tab);
        ui.run();
        let numbers = ui.query_all_by_role(Role::SpinButton);
        boxes += numbers.filter(|node| node.is_focused()).count();
    }
    boxes
}

#[test]
fn rel03_moving_the_focus_through_number_boxes_does_not_change_them() {
    // Outside the limits, or with more decimals than the boxes show.
    let (_temp, _store, mut ui) = open_newer(
        r#"
[layout]
gap = 300
ratio = 0.123456
font = "sans 900.25"
calibration_matrix = [1.123456, 0.0, 0.0, 0.0, 1.0, 0.0]
[future]
mixed = -4
[keybinds]
"Mod+T" = { action = "spawn foot", cooldown_ms = 9000 }
[animation.beziers]
mine = [1.5, 0.123456, -0.5, 1.0]
[animation.springs.jump]
stiffness = 20000.0
damping = 0.123456
[output.DP-1]
position = [5000, -5000]
scale = 20.0
"#,
    );
    ui.state_mut().groups.open_all();
    let before = ui.state().loaded.owned.clone();
    for (section, open, boxes) in [
        ("layout", None, 9),
        ("future", None, 2),
        ("keybinds", Some("More options"), 1),
        ("animation", Some("Edit "), 6),
        ("output", None, 3),
    ] {
        go_to(&mut ui, section);
        if section == "keybinds" {
            ui.get_by_label_contains("Mod+T: ").click();
            ui.run();
        }
        if let Some(open) = open {
            for _ in 0..ui.query_all_by_label_contains(open).count() {
                let entries: Vec<_> = ui.query_all_by_label_contains(open).collect();
                entries[0].click_accesskit();
                drop(entries);
                ui.run();
            }
        }
        assert_eq!(
            ui.query_all_by_role(Role::SpinButton).count(),
            boxes,
            "{section}"
        );
        let reached = tab_through(&mut ui);
        assert!(reached >= boxes, "{section}: {reached} boxes");
        assert_eq!(ui.state().loaded.owned, before, "{section}");
        assert!(!ui.state().dirty(), "{section}");
    }
}

#[test]
fn rel03_editing_a_value_outside_new_limits_keeps_to_them() {
    let edit = |change: &dyn Fn(&mut Window)| {
        let (_temp, _store, mut ui) = open_newer("[layout]\ngap = 300\n");
        go_to(&mut ui, "layout");
        ui.get(
            By::new()
                .label("Space between windows")
                .role(Role::SpinButton),
        )
        .click();
        ui.run();
        change(&mut ui);
        ui.run();
        ui.key_press(egui::Key::Tab);
        ui.run();
        ui.run();
        ui.state().loaded.owned["layout"]["gap"].as_integer()
    };
    let typed = |text: &'static str| {
        move |ui: &mut Window| {
            ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            ui.event(egui::Event::Text(text.into()));
        }
    };
    assert_eq!(edit(&typed("50")), Some(50));
    assert_eq!(edit(&typed("500")), Some(100));
    assert_eq!(edit(&typed("nothing")), Some(300));
    assert_eq!(edit(&|ui| ui.key_press(egui::Key::ArrowUp)), Some(100));
    assert_eq!(edit(&|ui| ui.key_press(egui::Key::ArrowDown)), Some(100));
}

#[test]
fn rel03_entries_keep_unknown_types_and_do_not_offer_them() {
    let (_temp, _store, mut ui) = open_newer(
        "[[window_rule]]\nfuture_shape = { sides = 5 }\nfuture_steps = [{ delay = 1 }]\n\
         [effects.preset.mine]\nkind = \"window\"\nshader = \"/x.glsl\"\nfuture_glow = 1\n",
    );
    let before = ui.state().loaded.owned.clone();
    go_to(&mut ui, "window_rule");
    ui.get_by_label_contains("Edit ").click();
    ui.run();
    assert_eq!(count(&ui, NO_EDITOR), 2);
    ui.get_by_label_contains("Add setting").click();
    ui.run();
    ui.get_by_label("Future mark");
    // Neither the other unknown type, nor settings with a placeholder in their path.
    assert_eq!(count(&ui, "Future variables"), 0);
    assert_eq!(count(&ui, "Delay"), 0);
    ui.key_press(egui::Key::Escape);
    ui.run();

    go_to(&mut ui, "effects");
    ui.get_by_label("Edit mine").click();
    ui.run();
    ui.get_by_label("Future glow");
    assert_eq!(count(&ui, NO_EDITOR), 1);
    assert_eq!(ui.state().loaded.owned, before);
}

/// Something in every collection, so that their editors have settings to show.
const FILLED: &str = r#"
[layout]
gap = 3
[keybinds]
"Mod+T" = "spawn foot"
[animation.beziers]
mine = [0.1, 0.2, 0.3, 0.4]
[animation.springs.jump]
stiffness = 300.0
damping = 0.8
[effects.preset.mine]
kind = "window"
shader = "/x.glsl"
[effects.pool.some]
kind = "window"
choose = ["mine"]
[output.DP-1]
scale = 1.5
[[window_rule]]
match = { app_id = "foot" }
blur = true
[[layer_rule]]
match = { namespace = "bar" }
[[input.device]]
name = "mouse"
[[workspace]]
name = "web"
[[scratchpad]]
name = "notes"
[[security_context_rule]]
match = { app_id = "foot" }
allow_globals = []
"#;

/// Changes every option of the installed schema in one way at a time, and opens every section.
#[test]
#[ignore = "needs the umbriel binary"]
fn rel03_no_change_of_the_schema_breaks_the_window() {
    type Change = fn(&mut serde_json::Map<String, Json>);
    let changes: &[(&str, Change)] = &[
        ("unknown types", |o| {
            // Without these there would be no pages left to look at.
            let kind = o["type"].as_str().unwrap();
            if !["table", "map", "array_of_tables"].contains(&kind) {
                o.insert("type".into(), "future".into());
            }
        }),
        ("types that are no text", |o| {
            o.insert("type".into(), json!(["int", "string"]));
        }),
        ("unknown formats", |o| {
            o.insert("format".into(), "future".into());
        }),
        ("no choices", |o| {
            o.remove("values");
        }),
        ("choices that are numbers", |o| {
            o.insert("values".into(), json!([1, 2]));
        }),
        ("no limits", |o| {
            o.remove("min");
            o.remove("max");
        }),
        ("no upper limits", |o| {
            o.remove("max");
        }),
        ("no lower limits", |o| {
            o.insert("max".into(), json!(-5));
            o.remove("min");
        }),
        ("reversed limits", |o| {
            o.insert("min".into(), json!(9));
            o.insert("max".into(), json!(-9));
        }),
        ("narrow limits", |o| {
            o.insert("min".into(), json!(-1));
            o.insert("max".into(), json!(-0.5));
            o.insert("default".into(), json!(-1));
        }),
        ("defaults of another type", |o| {
            o.insert("default".into(), json!({ "future": [null] }));
        }),
        ("no defaults", |o| {
            o.remove("default");
        }),
    ];
    let installed = std::process::Command::new("umbriel")
        .args(["config", "schema", "--json"])
        .output()
        .unwrap();
    let check = |name: &str, change: Change| {
        let mut schema: Json = serde_json::from_slice(&installed.stdout).unwrap();
        schema["version"] = "9.0.0".into();
        for opt in schema["options"].as_array_mut().unwrap() {
            change(opt.as_object_mut().unwrap());
        }
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("schema.json");
        fs::write(&file, schema.to_string()).unwrap();
        let body = format!(
            "[ \"$1 $2\" = 'config schema' ] && exec cat '{}'",
            file.display()
        );
        let umbriel = wrapped_umbriel(&temp, &body, Duration::from_secs(5));
        let (_store, mut ui) = open(&temp, umbriel, "[layout]\ngap = 3\n");
        let filled: Table = FILLED.parse().unwrap();
        ui.state_mut().loaded.owned = filled.clone();
        ui.state_mut().groups.open_all();
        for opt in &ui.state().schema.options {
            control::initial(opt);
        }
        let mut opened = 0;
        for section in ui.state().pages.clone() {
            go_to(&mut ui, &section);
            // Opens every entry. An open one says "Hide" instead.
            for _ in 0..ui.query_all_by_label_contains("Edit ").count() {
                // Some are outside the visible part, where a pointer cannot reach them.
                let entries: Vec<_> = ui.query_all_by_label_contains("Edit ").collect();
                entries[0].click_accesskit();
                drop(entries);
                ui.run();
                opened += 1;
            }
            assert_eq!(ui.query_all_by_label_contains("Edit ").count(), 0, "{name}");
        }
        // Two effects and two curves, and the six lists where they are still known to be lists.
        let lists = ui.state().schema.option("window_rule").unwrap().kind == "array_of_tables";
        assert_eq!(opened, if lists { 10 } else { 4 }, "{name}");
        // Looking at settings changes none, even where a value is outside the new limits.
        assert_eq!(ui.state().loaded.owned, filled, "{name}");
    };
    // A few at a time, because each one draws every page.
    for some in changes.chunks(4) {
        std::thread::scope(|scope| {
            for (name, change) in some {
                scope.spawn(|| check(name, *change));
            }
        });
    }
}
