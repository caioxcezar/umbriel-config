//! Choosing colors in the window (LOOK-05).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::tests::{close_window, closes, managed, owned, settle};
use super::*;

type Window = Harness<'static, App>;

const NAME: &str = "Main accent color";
const AREA: &str = "Saturation and brightness";

fn open(color: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(&format!("[colors]\naccent_primary = \"{color}\"\n"));
    ui.state_mut().search = "colors.accent_primary".into();
    ui.run();
    (temp, store, ui)
}

fn open_picker(ui: &mut Window) {
    ui.get_by_role_and_label(Role::ColorWell, NAME).click();
    ui.run();
    ui.get_by_label(AREA);
}

fn color(ui: &Window) -> String {
    let color = owned(ui, &["colors", "accent_primary"]).unwrap();
    color.as_str().unwrap().to_owned()
}

fn press(ui: &mut Window, key: egui::Key, times: usize) {
    for _ in 0..times {
        ui.key_press(key);
        ui.run();
    }
}

fn focused(ui: &Window, role: Role, name: &str) -> bool {
    ui.get_by_role_and_label(role, name).is_focused()
}

/// Presses the pointer in the area, at a place from 0 to 1.
fn press_area(ui: &mut Window, x: f32, y: f32) -> egui::Pos2 {
    let rect = ui.get_by_label(AREA).rect();
    let at = rect.lerp_inside(egui::vec2(x, y));
    ui.event(egui::Event::PointerMoved(at));
    ui.event(button(at, true));
    ui.step();
    ui.step();
    at
}

fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
    egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::default(),
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look05_the_keyboard_alone_opens_changes_and_closes() {
    let (_temp, store, mut ui) = open("#FF0000FF");
    ui.get_by_role_and_label(Role::ColorWell, NAME).focus();
    ui.run();
    press(&mut ui, egui::Key::Enter, 1);
    for name in ["Hue", "Saturation", "Brightness", "Opacity"] {
        press(&mut ui, egui::Key::Tab, 1);
        assert!(focused(&ui, Role::Slider, name), "{name}");
        press(&mut ui, egui::Key::Tab, 1);
        assert!(focused(&ui, Role::SpinButton, name), "{name}");
    }
    ui.get_by_role_and_label(Role::Slider, "Saturation").focus();
    ui.run();
    press(&mut ui, egui::Key::ArrowLeft, 20);
    // Like other sliders, it applies when the user is done.
    assert_eq!(color(&ui), "#FF0000FF");
    press(&mut ui, egui::Key::Escape, 1);
    assert_eq!(color(&ui), "#FF3333FF");
    assert!(ui.query_by_label(AREA).is_none());
    assert!(focused(&ui, Role::ColorWell, NAME));

    ui.get_by_label("Save").click();
    settle(&mut ui);
    assert_eq!(
        store.load().unwrap().owned["colors"]["accent_primary"],
        "#FF3333FF".into()
    );
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look05_the_pointer_chooses_in_the_area_when_it_lets_go() {
    let (_temp, _store, mut ui) = open("#0000FFFF");
    open_picker(&mut ui);
    let at = press_area(&mut ui, 0.0, 0.0);
    assert_eq!(color(&ui), "#0000FFFF");
    ui.event(button(at, false));
    ui.run();
    assert_eq!(color(&ui), "#FFFFFFFF");
    // White has no hue, but the picker still knows it was blue.
    let at = press_area(&mut ui, 1.0, 0.0);
    ui.event(button(at, false));
    ui.run();
    assert_eq!(color(&ui), "#0000FFFF");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look05_a_number_can_be_typed_and_the_rest_stays_exact() {
    let (_temp, _store, mut ui) = open("#7fc8ff00");
    open_picker(&mut ui);
    assert!(!ui.state().dirty());
    ui.get_by_role_and_label(Role::SpinButton, "Opacity")
        .click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text("50".into()));
    ui.run();
    press(&mut ui, egui::Key::Enter, 1);
    assert_eq!(color(&ui), "#7FC8FF80");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look05_looking_at_a_color_does_not_change_it() {
    let (_temp, _store, mut ui) = open("#123");
    open_picker(&mut ui);
    press(&mut ui, egui::Key::Tab, 6);
    press(&mut ui, egui::Key::Escape, 1);
    assert_eq!(color(&ui), "#123");
    assert!(close_window(&mut ui));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look05_an_edit_in_the_open_picker_is_kept_on_closing() {
    let (_temp, store, mut ui) = open("#FF0000FF");
    open_picker(&mut ui);
    ui.get_by_role_and_label(Role::Slider, "Hue").focus();
    ui.run();
    press(&mut ui, egui::Key::ArrowRight, 60);
    assert!(!ui.state().dirty());
    assert!(!close_window(&mut ui));
    ui.get_by_label("Save and close").click();
    assert!(closes(&mut ui));
    assert_eq!(
        store.load().unwrap().owned["colors"]["accent_primary"],
        "#FFFF00FF".into()
    );
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look05_every_control_in_the_picker_has_a_name() {
    let (_temp, _store, mut ui) = open("#FF0000FF");
    open_picker(&mut ui);
    let roles = [
        Role::Slider,
        Role::SpinButton,
        Role::ColorWell,
        Role::Canvas,
    ];
    let mut found = 0;
    for node in ui.root().children_recursive() {
        let node = node.accesskit_node();
        if roles.contains(&node.role()) {
            found += 1;
            assert!(node.label().is_some_and(|name| !name.is_empty()));
        }
    }
    assert_eq!(found, 10);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look05_a_color_in_a_list_entry_has_the_same_picker() {
    let rule = "match.app_id = \"foot\"\nborder_color_focused = \"#FF0000FF\"\nborder_color_outer = \"#00FF00FF\"\n";
    let (_temp, _store, mut ui) = managed(&format!("[[window_rule]]\n{rule}"));
    ui.state_mut().section = "window_rule".into();
    ui.run();
    ui.get_by_label_contains("Edit foot").click();
    ui.run();
    ui.get_by_role_and_label(Role::ColorWell, "Focused border color")
        .click();
    ui.run();
    ui.get_by_role_and_label(Role::Slider, "Hue").focus();
    ui.run();
    press(&mut ui, egui::Key::ArrowRight, 60);
    press(&mut ui, egui::Key::Escape, 1);
    let rules = owned(&ui, &["window_rule"]).unwrap();
    assert_eq!(rules[0]["border_color_focused"], "#FFFF00FF".into());
    assert_eq!(rules[0]["border_color_outer"], "#00FF00FF".into());
}
