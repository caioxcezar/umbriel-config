//! The action picker (UI-004), used through the screen corners.

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::tests::{close_window, closes, managed, owned, settle};
use super::*;

type Window = Harness<'static, App>;

const KEY: [&str; 3] = ["hot_corners", "top_left", "action"];
const INCOMPLETE: &str = "Not used yet, because something is missing.";
const QUESTION: &str = "You have unsaved changes";

/// A configuration whose top left corner has this action.
fn corner(action: &str) -> (tempfile::TempDir, Store, Window) {
    corner_with(action, "")
}

fn corner_with(action: &str, rest: &str) -> (tempfile::TempDir, Store, Window) {
    let action = Value::from(action);
    let config = format!("[hot_corners.top_left]\nenabled = true\naction = {action}\n{rest}");
    let (temp, store, mut ui) = managed(&config);
    ui.state_mut().search = KEY.join(".");
    ui.run();
    (temp, store, ui)
}

fn action(ui: &Window) -> String {
    let value = owned(ui, &KEY).expect("an action");
    value.as_str().unwrap().to_owned()
}

fn menu(ui: &mut Window, place: usize) {
    ui.get_all_by_role(Role::ComboBox)
        .nth(place)
        .unwrap()
        .click();
    ui.run();
}

fn click(ui: &mut Window, label: &str) {
    ui.get_by_label(label).click();
    settle(ui);
}

/// Picks by typing into the search field, which has the focus when the menu opens.
fn pick(ui: &mut Window, name: &str) {
    menu(ui, 0);
    ui.event(egui::Event::Text(name.into()));
    ui.run();
    // First into view, then the click itself.
    for scroll in [true, false] {
        let row = format!("{name}\n");
        let rows: Vec<_> = ui.get_all_by_label_contains(&row).collect();
        let exact = rows
            .iter()
            .find(|r| r.accesskit_node().label().unwrap().starts_with(&row))
            .expect("the action in the list");
        if scroll {
            exact.scroll_to_me();
        } else {
            exact.click();
        }
        drop(rows);
        ui.run();
    }
}

/// Types into the last text field, which is the one of the argument.
fn write(ui: &mut Window, text: &str) {
    ui.get_all_by_role(Role::TextInput).last().unwrap().click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
}

fn enter(ui: &mut Window, text: &str) {
    write(ui, text);
    ui.key_press(egui::Key::Enter);
    ui.run();
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_a_corner_action_is_found_by_name_and_saved() {
    let (_temp, store, mut ui) = corner("overview-open");
    let shown = ui.get_by_role(Role::ComboBox).value();
    assert_eq!(shown.as_deref(), Some("Open the overview"));
    menu(&mut ui, 0);
    ui.get_by_label("Move and resize");
    // Words from the name, the description and Umbriel's own name are found.
    for words in ["desktop minimize", "show-desktop"] {
        ui.event(egui::Event::Text(words.into()));
        ui.run();
        assert!(ui.query_by_label("Move and resize").is_none());
        ui.get_by_label_contains("Show the desktop\n");
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
    }
    ui.event(egui::Event::Text("qqq".into()));
    ui.run();
    ui.get_by_label("Nothing to show.");
    ui.key_press(egui::Key::Escape);
    ui.run();
    assert_eq!(action(&ui), "overview-open");

    pick(&mut ui, "Show the desktop");
    assert_eq!(action(&ui), "workspace-toggle-show-desktop");
    assert!(
        ui.query_by_label("Top left corner action: Search actions")
            .is_none()
    );
    click(&mut ui, "Save");
    ui.get_by_label("Saved.");
    let saved = store.load().unwrap().owned;
    assert_eq!(
        saved["hot_corners"]["top_left"]["action"],
        "workspace-toggle-show-desktop".into()
    );
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_running_a_program_asks_for_the_command() {
    let (_temp, _store, mut ui) = corner("overview-open");
    pick(&mut ui, "Run a program");
    ui.get_by_label(INCOMPLETE);
    // Nothing is written until there is a command.
    assert_eq!(action(&ui), "overview-open");
    assert!(!ui.state().dirty());
    enter(&mut ui, "  foot -e \"a b\"  $HOME ");
    assert_eq!(action(&ui), "spawn foot -e \"a b\"  $HOME");
    assert!(ui.query_by_label(INCOMPLETE).is_none());
    assert!(
        ui.query_by_label("Top left corner action: Cancel")
            .is_none()
    );
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_an_unfinished_choice_can_be_cancelled_or_left() {
    let (_temp, _store, mut ui) = corner("overview-open");
    for leave in [
        "Top left corner action: Cancel",
        "Discard",
        "Graphics cards",
    ] {
        pick(&mut ui, "Run a program");
        if leave == "Discard" {
            // Only possible with another change.
            let path = ["layout", "gap"].map(str::to_owned);
            value::set(&mut ui.state_mut().loaded.owned, &path, 9.into());
            ui.run();
        }
        click(&mut ui, leave);
        ui.state_mut().search = KEY.join(".");
        ui.run();
        assert!(ui.query_by_label(INCOMPLETE).is_none(), "{leave}");
        assert_eq!(action(&ui), "overview-open");
        assert!(!ui.state().dirty());
    }
    // Text that was being written when the user cancelled is not used either.
    pick(&mut ui, "Run a program");
    write(&mut ui, "foot");
    click(&mut ui, "Top left corner action: Cancel");
    assert_eq!(action(&ui), "overview-open");
    assert!(ui.query_by_label(INCOMPLETE).is_none());

    pick(&mut ui, "Run a program");
    assert!(close_window(&mut ui));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_a_command_being_typed_counts_when_closing() {
    let (_temp, store, mut ui) = corner("overview-open");
    pick(&mut ui, "Run a program");
    write(&mut ui, "foot");
    assert!(!close_window(&mut ui));
    ui.get_by_label(QUESTION);
    ui.get_by_label("Save and close").click();
    assert!(closes(&mut ui));
    let saved = store.load().unwrap().owned;
    assert_eq!(
        saved["hot_corners"]["top_left"]["action"],
        "spawn foot".into()
    );
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_workspaces_are_chosen_by_name_or_position() {
    let (_temp, _store, mut ui) =
        corner_with("overview-open", "[[workspace]]\nname = \"my web\"\n");
    pick(&mut ui, "Go to a workspace");
    ui.get_by_label(INCOMPLETE);
    menu(&mut ui, 2);
    click(&mut ui, "my web");
    assert_eq!(action(&ui), "workspace-switch 'my web'");
    click(
        &mut ui,
        "Top left corner action: Create it if it does not exist",
    );
    assert_eq!(action(&ui), "workspace-switch 'my web' --create");

    menu(&mut ui, 1);
    click(&mut ui, "By position");
    assert_eq!(action(&ui), "workspace-switch --index 1");
    ui.get_by_role(Role::Slider);
    ui.get_by_role(Role::SpinButton).click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text("3".into()));
    ui.key_press(egui::Key::Enter);
    ui.run();
    assert_eq!(action(&ui), "workspace-switch --index 3");
    menu(&mut ui, 2);
    click(&mut ui, "DP-2");
    assert_eq!(action(&ui), "workspace-switch --index 3 --output DP-2");
    menu(&mut ui, 2);
    click(&mut ui, "The one in use");
    assert_eq!(action(&ui), "workspace-switch --index 3");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_parts_of_the_screen_are_percentages() {
    let (_temp, _store, mut ui) = corner("window-modify-width-left +0.07");
    let number = ui.get_by_role(Role::SpinButton);
    assert_eq!(number.value().as_deref(), Some("7%"));
    number.click();
    ui.run();
    ui.key_press(egui::Key::Enter);
    ui.run();
    // Looking at it changes nothing.
    assert_eq!(action(&ui), "window-modify-width-left +0.07");
    for (typed, expected) in [("-12.5", "-0.125"), ("500", "0.9")] {
        ui.get_by_role(Role::SpinButton).click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text(typed.into()));
        ui.key_press(egui::Key::Enter);
        ui.run();
        assert_eq!(action(&ui), format!("window-modify-width-left {expected}"));
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_arrangements_take_turns_in_the_chosen_order() {
    let (_temp, _store, mut ui) = corner("workspace-set-layout master");
    menu(&mut ui, 1);
    click(&mut ui, "Take turns");
    assert_eq!(action(&ui), "workspace-set-layout toggle");
    click(&mut ui, "Top left corner action: Main window");
    // One alone cannot take turns.
    ui.get_by_label(INCOMPLETE);
    assert_eq!(action(&ui), "workspace-set-layout toggle");
    click(&mut ui, "Top left corner action: Splits");
    assert_eq!(action(&ui), "workspace-set-layout toggle master dwindle");
    click(&mut ui, "Top left corner action: Move up");
    assert_eq!(action(&ui), "workspace-set-layout toggle dwindle master");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_picking_the_same_action_keeps_its_arguments() {
    for (name, text) in [
        ("Open the overview", "overview-open  spread"),
        ("Close a window", "window-close 12"),
        ("Go to a workspace", "workspace-switch --index 3"),
    ] {
        let (_temp, _store, mut ui) = corner(text);
        pick(&mut ui, name);
        assert_eq!(action(&ui), text);
        assert!(!ui.state().dirty());
        assert!(
            ui.query_by_label("Top left corner action: Cancel")
                .is_none()
        );

        // Also on the way back from a choice that was not used.
        pick(&mut ui, "Run a program");
        ui.get_by_label(INCOMPLETE);
        pick(&mut ui, name);
        assert_eq!(action(&ui), text);
        assert!(ui.query_by_label(INCOMPLETE).is_none());
        menu(&mut ui, 0);
        click(&mut ui, "Write it as text…");
        pick(&mut ui, name);
        assert_eq!(action(&ui), text);
        assert!(!ui.state().dirty());
        assert!(
            ui.query_by_label("Top left corner action: Cancel")
                .is_none()
        );
    }
    // An unfinished choice stays as it is, too.
    let (_temp, _store, mut ui) = corner("overview-open");
    pick(&mut ui, "Go to a workspace");
    menu(&mut ui, 1);
    click(&mut ui, "By position");
    assert_eq!(action(&ui), "workspace-switch --index 1");
    menu(&mut ui, 1);
    click(&mut ui, "By name");
    ui.get_by_label(INCOMPLETE);
    pick(&mut ui, "Go to a workspace");
    ui.get_by_label(INCOMPLETE);
    assert_eq!(action(&ui), "workspace-switch --index 1");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_choosing_the_same_argument_changes_nothing() {
    let text = "workspace-switch  web";
    let (_temp, _store, mut ui) = corner_with(text, "[[workspace]]\nname = \"web\"\n");
    menu(&mut ui, 2);
    click(&mut ui, "Custom…");
    menu(&mut ui, 2);
    click(&mut ui, "web");
    assert_eq!(action(&ui), text);
    assert!(!ui.state().dirty());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_sets_of_shortcuts_that_exist_are_offered() {
    let binds = r#"
[keybinds]
"Mod+R" = "submap resize"
"Mod+T" = { action = "window-close", submap = "missing" }
"submap[resize],H" = { action = "window-close", submap = "reset" }
"submap[resize],Mod+L" = "window-close"
"submap[my screens],J" = "window-close"
"submap[reset],K" = "window-close"
"#;
    let (_temp, _store, mut ui) = corner_with("submap reset", binds);
    menu(&mut ui, 1);
    for name in ["resize", "my screens"] {
        assert_eq!(ui.query_all_by_label(name).count(), 1, "{name}");
    }
    for name in ["reset", "missing"] {
        assert!(ui.query_by_label(name).is_none(), "{name}");
    }
    click(&mut ui, "my screens");
    assert_eq!(action(&ui), "submap 'my screens'");
    menu(&mut ui, 1);
    click(&mut ui, "Back to the previous set");
    assert_eq!(action(&ui), "submap reset");
}

/// Umbriel ignores an action without the name as soon as scratchpads are defined.
#[test]
#[ignore = "needs the umbriel binary"]
fn key01_defined_scratchpads_must_be_named() {
    let (_temp, _store, mut ui) = corner("overview-open");
    pick(&mut ui, "Show or hide a scratchpad");
    assert_eq!(action(&ui), "scratchpad-toggle");

    let (_temp, _store, mut ui) =
        corner_with("overview-open", "[[scratchpad]]\nname = \"music\"\n");
    pick(&mut ui, "Show or hide a scratchpad");
    ui.get_by_label(INCOMPLETE);
    assert_eq!(action(&ui), "overview-open");
    menu(&mut ui, 1);
    click(&mut ui, "music");
    assert_eq!(action(&ui), "scratchpad-toggle music");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_an_unknown_action_is_kept_and_edited_as_text() {
    let (_temp, _store, mut ui) = corner("overview-open");
    // As if written by a newer Umbriel, which this one would not load.
    let path = KEY.map(str::to_owned);
    let unknown = "window-do-magic  --twice";
    value::set(&mut ui.state_mut().loaded.owned, &path, unknown.into());
    value::set(&mut ui.state_mut().saved, &path, unknown.into());
    ui.run();
    let shown = ui.get_by_role(Role::ComboBox).value();
    assert_eq!(shown.as_deref(), Some("Written as text"));
    let field = ui.get_all_by_role(Role::TextInput).last().unwrap();
    assert_eq!(field.value().as_deref(), Some(unknown));
    assert!(!ui.state().dirty());
    enter(&mut ui, "window-do-magic --once");
    assert_eq!(action(&ui), "window-do-magic --once");
    // Empty text is no action.
    enter(&mut ui, "");
    assert_eq!(action(&ui), "window-do-magic --once");
    // Text the app knows gets its controls back.
    enter(&mut ui, "dpms-off DP-1");
    assert_eq!(action(&ui), "dpms-off DP-1");
    let shown = ui.get_all_by_role(Role::ComboBox).next().unwrap().value();
    assert_eq!(shown.as_deref(), Some("Turn the screen off"));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_a_known_action_can_be_written_as_text() {
    let (_temp, _store, mut ui) = corner("overview-open");
    menu(&mut ui, 0);
    click(&mut ui, "Write it as text…");
    enter(&mut ui, "overview-open spread");
    assert_eq!(action(&ui), "overview-open spread");
    click(
        &mut ui,
        "Top left corner action: Show windows instead of workspaces",
    );
    assert_eq!(action(&ui), "overview-open");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_a_corner_without_an_action_starts_with_one() {
    let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
    ui.state_mut().search = KEY.join(".");
    ui.run();
    click(&mut ui, "Top left corner action: Set");
    assert_eq!(action(&ui), "overview-open");
    click(&mut ui, "Top left corner action: Reset");
    assert_eq!(owned(&ui, &KEY), None);
    ui.get_by_label("Not set");
}

/// At the size the window opens with.
#[test]
#[ignore = "needs the umbriel binary"]
fn key01_long_help_leaves_room_for_reset() {
    let (_temp, _store, mut ui) = corner("window-close");
    ui.set_size(egui::vec2(960.0, 680.0));
    ui.run();
    ui.get_by_label_contains("Leave empty for the window in use.");
    let reset = ui.get_by_label("Top left corner action: Reset").rect();
    assert!(reset.right() <= 960.0, "{reset:?}");
}

/// Without names, screen readers would only say what kind of control it is.
#[test]
#[ignore = "needs the umbriel binary"]
fn key01_every_control_has_a_name() {
    let (_temp, _store, mut ui) = corner("overview-open");
    let actions = ui.state().actions.clone();
    for action in actions.iter() {
        for form in 0..action.forms.len() {
            let mut call = umbriel_config_core::action::Call::new(action.clone());
            call.choose_form(form);
            for (value, part) in call.values.iter_mut().zip(&action.forms[form]) {
                if value.is_empty() && !part.optional {
                    *value = vec!["off".into()];
                }
            }
            let path = KEY.map(str::to_owned);
            let text = call.text().unwrap();
            value::set(&mut ui.state_mut().loaded.owned, &path, text.clone().into());
            ui.run();
            for role in [
                Role::ComboBox,
                Role::Slider,
                Role::SpinButton,
                Role::TextInput,
                Role::CheckBox,
            ] {
                for node in ui.query_all_by_role(role) {
                    let node = node.accesskit_node();
                    // The search field of the whole window, which only has a hint.
                    let named = node.label().is_some_and(|name| !name.is_empty())
                        || node.labelled_by().next().is_some()
                        || node.value().is_some_and(|value| value == KEY.join("."));
                    assert!(named, "{text}: {role:?}");
                }
            }
        }
    }
}
