//! The groups of "Mouse and keyboard" (LOOK-07).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::tests::{close_window, closes, managed, named, owned, settle};
use super::*;

type Window = Harness<'static, App>;

const GENERAL: &str = "General settings";
const DEVICES: &str = "Settings per device";
/// Shown inside the groups.
const IN_GENERAL: &str = "input.keyboard.model";
const IN_DEVICES: &str = "Add connected device…";

fn open(config: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(config);
    // Higher than the window, so that everything can be clicked.
    ui.set_size(egui::vec2(960.0, 6000.0));
    ui.state_mut().section = "input".into();
    ui.run();
    (temp, store, ui)
}

fn click(ui: &mut Window, button: &str) {
    ui.get_by_role_and_label(Role::Button, button).click();
    ui.run();
}

/// Whether this text is shown, or the setting with this config path.
fn shows(ui: &Window, label: &str) -> bool {
    ui.query_all_by_label(label).next().is_some() || !named(ui, label).is_empty()
}

fn expanded(ui: &Window, heading: &str) -> bool {
    let heading = ui.get_by_role_and_label(Role::Button, heading);
    let expanded = heading.accesskit_node().data().is_expanded();
    expanded.expect("the heading says whether it is open")
}

/// Types over what the text field with this name holds, without leaving it.
fn type_into(ui: &mut Window, field: &str, text: &str) {
    ui.get_by_role_and_label(Role::TextInput, field).click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_groups_open_and_close() {
    let (_temp, _store, mut ui) = open("");
    assert!(shows(&ui, IN_GENERAL) && !shows(&ui, IN_DEVICES));
    click(&mut ui, DEVICES);
    assert!(shows(&ui, IN_GENERAL) && shows(&ui, IN_DEVICES));
    click(&mut ui, GENERAL);
    assert!(!shows(&ui, IN_GENERAL) && shows(&ui, IN_DEVICES));
    // They stay like that while another section is open.
    for section in ["layout", "input"] {
        ui.state_mut().section = section.into();
        ui.run();
    }
    assert!(!shows(&ui, IN_GENERAL) && shows(&ui, IN_DEVICES));
    click(&mut ui, DEVICES);
    assert!(!shows(&ui, IN_GENERAL) && !shows(&ui, IN_DEVICES));
    click(&mut ui, GENERAL);
    assert!(shows(&ui, IN_GENERAL));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_general_group_holds_every_other_setting() {
    let (_temp, _store, mut ui) = open("");
    // One of a newer Umbriel, which comes after the devices.
    let mut newer = ui.state().schema.option("input.device").unwrap().clone();
    newer.path = "input.zz_future".into();
    newer.kind = "bool".into();
    ui.state_mut().schema.options.push(newer);
    ui.run();
    let paths: Vec<String> = ui
        .state()
        .schema
        .editable()
        .map(|opt| opt.path.clone())
        .filter(|path| path.starts_with("input.") && path != "input.device")
        .collect();
    assert!(paths.len() > 50);
    for path in &paths {
        assert!(shows(&ui, path), "{path}");
    }
    click(&mut ui, GENERAL);
    click(&mut ui, DEVICES);
    for path in &paths {
        assert!(!shows(&ui, path), "{path}");
    }
    assert!(shows(&ui, IN_DEVICES));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_every_list_says_once_what_it_is() {
    let (_temp, _store, mut ui) = open("");
    // A list of a newer Umbriel, which no heading of a group names.
    let mut newer = ui.state().schema.option("input.device").unwrap().clone();
    newer.path = "input.gadget".into();
    ui.state_mut().schema.options.push(newer);
    ui.run();
    let count = |ui: &Window, label: &str| ui.query_all_by_label(label).count();
    assert_eq!((count(&ui, "Gadget"), count(&ui, "Add entry")), (1, 1));
    click(&mut ui, DEVICES);
    assert_eq!((count(&ui, "Gadget"), count(&ui, "Add entry")), (1, 2));
    assert_eq!(count(&ui, DEVICES), 1);
    click(&mut ui, GENERAL);
    assert_eq!((count(&ui, "Gadget"), count(&ui, "Add entry")), (0, 1));
    // Without headings, both lists have their own title.
    for (search, title) in [("gadget", "Gadget"), ("input.device", DEVICES)] {
        ui.state_mut().search = search.into();
        ui.run();
        assert_eq!(count(&ui, title), 1, "{search}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_both_headings_are_visible_when_closed() {
    let (_temp, _store, mut ui) = open("");
    click(&mut ui, GENERAL);
    // The size the window opens with.
    ui.set_size(egui::vec2(960.0, 680.0));
    ui.run();
    for heading in [GENERAL, DEVICES] {
        let place = ui.get_by_role_and_label(Role::Button, heading).rect();
        assert!(place.top() >= 0.0 && place.bottom() <= 680.0, "{place:?}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_closing_keeps_an_unfinished_edit() {
    let config = "[[input.device]]\nname = \"Board\"\nmodel = \"pc104\"\n";
    // With the pointer, and as a screen reader does, which leaves the focus in the field.
    for pointer in [true, false] {
        let (_temp, store, mut ui) = open(config);
        let close = |ui: &mut Window, heading: &str| {
            let node = ui.get_by_role_and_label(Role::Button, heading);
            if pointer {
                node.click();
            } else {
                node.click_accesskit();
            }
            ui.run();
            assert!(!expanded(ui, heading));
        };
        let path = ["input", "keyboard", "model"];
        value::set(
            &mut ui.state_mut().loaded.owned,
            &path.map(str::to_owned),
            "pc101".into(),
        );
        ui.run();
        type_into(&mut ui, "Keyboard model", "pc105");
        assert_eq!(owned(&ui, &path), Some("pc101".into()));
        close(&mut ui, GENERAL);
        assert_eq!(owned(&ui, &path), Some("pc105".into()));

        click(&mut ui, DEVICES);
        ui.get_by_label_contains("Edit Board").click();
        ui.run();
        type_into(&mut ui, "Keyboard model", "pc102");
        close(&mut ui, DEVICES);
        let device = |table: &Table| table["input"]["device"][0]["model"].clone();
        assert_eq!(device(&ui.state().loaded.owned), "pc102".into());

        ui.get_by_label("Save").click();
        settle(&mut ui);
        let saved = store.load().unwrap().owned;
        assert_eq!(device(&saved), "pc102".into());
        assert_eq!(saved["input"]["keyboard"]["model"], "pc105".into());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_closing_keeps_a_number_being_typed() {
    let path = ["input", "keyboard", "repeat_delay"];
    for pointer in [true, false] {
        let (_temp, _store, mut ui) = open("[input.keyboard]\nrepeat_delay = 300\n");
        ui.get_by_role_and_label(Role::SpinButton, "Key repeat delay")
            .click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("450".into()));
        ui.run();
        assert_eq!(owned(&ui, &path), Some(300.into()));
        let heading = ui.get_by_role_and_label(Role::Button, GENERAL);
        if pointer {
            heading.click();
        } else {
            heading.click_accesskit();
        }
        ui.run();
        assert!(!shows(&ui, IN_GENERAL));
        assert_eq!(owned(&ui, &path), Some(450.into()));
        click(&mut ui, GENERAL);
        assert_eq!(owned(&ui, &path), Some(450.into()));
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_changes_in_closed_groups_are_asked_about_and_saved() {
    let (_temp, store, mut ui) = open("[input.keyboard]\nmodel = \"pc104\"\n");
    type_into(&mut ui, "Keyboard model", "pc105");
    click(&mut ui, GENERAL);
    assert!(!close_window(&mut ui));
    ui.get_by_label("Save and close").click();
    assert!(closes(&mut ui));
    let saved = store.load().unwrap().owned;
    assert_eq!(saved["input"]["keyboard"]["model"], "pc105".into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_search_ignores_closed_groups() {
    let (_temp, _store, mut ui) = open("");
    click(&mut ui, GENERAL);
    ui.state_mut().search = "keyboard".into();
    ui.run();
    assert!(shows(&ui, IN_GENERAL) && shows(&ui, IN_DEVICES));
    assert!(!shows(&ui, GENERAL));
    ui.state_mut().search.clear();
    ui.run();
    assert!(!shows(&ui, IN_GENERAL) && !shows(&ui, IN_DEVICES));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_headings_work_with_the_keyboard_and_say_their_state() {
    let (_temp, _store, mut ui) = open("");
    assert!(expanded(&ui, GENERAL) && !expanded(&ui, DEVICES));
    for (heading, open) in [(GENERAL, false), (DEVICES, true)] {
        let focused = |ui: &Window| ui.get_by_role_and_label(Role::Button, heading).is_focused();
        for _ in 0..60 {
            if focused(&ui) {
                break;
            }
            ui.key_press(egui::Key::Tab);
            ui.run();
        }
        assert!(focused(&ui), "Tab reaches {heading}");
        for (key, open) in [
            (egui::Key::Enter, open),
            (egui::Key::Space, !open),
            (egui::Key::Enter, open),
        ] {
            ui.key_press(key);
            ui.run();
            assert_eq!(expanded(&ui, heading), open);
            assert!(focused(&ui), "{heading} keeps the focus");
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look07_other_sections_have_no_groups() {
    let (_temp, _store, mut ui) = open("");
    for section in ui.state().sections.clone() {
        ui.state_mut().section = section.clone();
        ui.run();
        assert_eq!(shows(&ui, GENERAL), section == "input", "{section}");
    }
}

#[test]
fn look07_group_name_is_translated() {
    for (language, _) in Text::languages() {
        for id in ["input-group-general", "input-group-general-help"] {
            assert!(Text::has(language) && Text::new(language).optional(id).is_some());
        }
    }
    let name = |language| Text::new(language).get("input-group-general");
    assert_eq!(name("en-US"), GENERAL);
    assert_eq!(name("pt-BR"), "Configurações gerais");
}
