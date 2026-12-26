//! The rows of "Screen corners" (LOOK-14).

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};

use super::tests::{close_window, closes, managed, named, owned, settings, settle};
use super::*;

type Window = Harness<'static, App>;

/// The tables of the corners and their English names, in the order on the page.
const CORNERS: [(&str, &str); 4] = [
    ("top_left", "Top left corner"),
    ("top_right", "Top right corner"),
    ("bottom_left", "Bottom left corner"),
    ("bottom_right", "Bottom right corner"),
];
const KEYS: [&str; 3] = ["enabled", "action", "delay_ms"];
const ALL: &str = "enabled = true\naction = \"overview-toggle\"\ndelay_ms = 200\n";

/// Every setting of every corner.
fn everything() -> String {
    let tables = CORNERS.map(|(corner, _)| format!("[hot_corners.{corner}]\n{ALL}"));
    tables.concat()
}

fn show(ui: &mut Window, width: f32) {
    // Higher than the window, so that everything can be clicked.
    ui.set_size(egui::vec2(width, 4000.0));
    ui.state_mut().section = "hot_corners".into();
    ui.run();
}

fn open(config: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(config);
    show(&mut ui, 960.0);
    (temp, store, ui)
}

/// Where the name of a setting is, which is shown once.
fn place(ui: &Window, corner: &str, key: &str) -> egui::Rect {
    let path = format!("hot_corners.{corner}.{key}");
    let names = named(ui, &path);
    assert_eq!(names.len(), 1, "{path}");
    names[0].rect()
}

/// The controls of the page and not those of the menu or the bar at the top.
fn controls(ui: &Window) -> Vec<Node<'_>> {
    let roles = [
        Role::Button,
        Role::CheckBox,
        Role::ComboBox,
        Role::Slider,
        Role::SpinButton,
        Role::TextInput,
    ];
    let page = named(ui, "hot_corners.top_left.enabled")[0].rect().left() - 1.0;
    let top = named(ui, "hot_corners.top_left.enabled")[0].rect().top() - 20.0;
    let inside = |node: &Node<'_>| {
        // The window itself has no place, so its role comes first.
        roles.contains(&node.accesskit_node().role())
            && node.rect().left() > page
            && node.rect().top() > top
    };
    ui.root().children_recursive().filter(inside).collect()
}

fn label(node: &Node<'_>) -> String {
    let node = node.accesskit_node();
    let own = node.label().filter(|label| !label.is_empty());
    own.unwrap_or_else(|| {
        let names = node.labelled_by().filter_map(|name| name.value());
        names.collect()
    })
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look14_page_has_one_row_per_corner_with_its_three_settings() {
    let (_temp, _store, ui) = open(&everything());
    let starts = CORNERS.map(|(corner, _)| place(&ui, corner, "enabled").top());
    assert!(starts.is_sorted(), "{starts:?}");
    for (i, (corner, name)) in CORNERS.iter().enumerate() {
        let end = starts.get(i + 1).copied().unwrap_or(f32::MAX);
        for key in KEYS {
            let top = place(&ui, corner, key).top();
            assert!(top >= starts[i] && top < end, "{corner} {key}");
        }
        ui.get_by_role_and_label(Role::CheckBox, name);
        ui.get_by_role_and_label(Role::ComboBox, &format!("{name} action"));
        ui.get_by_role_and_label(Role::Slider, &format!("{name} delay"));
        ui.get_by_role_and_label(Role::SpinButton, &format!("{name} delay"));
    }
    // The action and delay have no rows of their own, which would show their descriptions.
    let help = ui.query_all_by_label_contains("Do something when the pointer reaches");
    assert_eq!(help.count(), CORNERS.len());
    assert!(ui.query_by_label_contains("Milliseconds to wait").is_none());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look14_controls_change_and_save_their_own_corner() {
    let (_temp, store, mut ui) = open(&everything());
    ui.get_by_role_and_label(Role::CheckBox, "Bottom left corner")
        .click();
    ui.run();
    ui.get_by_role_and_label(Role::SpinButton, "Top right corner delay")
        .click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text("750".into()));
    ui.run();
    // The delay is still being typed.
    assert!(!close_window(&mut ui));
    ui.get_by_label("Save and close").click();
    assert!(closes(&mut ui));
    let saved = store.load().unwrap().owned;
    for (corner, _) in CORNERS {
        let table = &saved["hot_corners"][corner];
        assert_eq!(table["enabled"], (corner != "bottom_left").into());
        let delay = if corner == "top_right" { 750 } else { 200 };
        assert_eq!(table["delay_ms"], delay.into(), "{corner}");
        assert_eq!(table["action"], "overview-toggle".into());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look14_each_setting_is_reset_on_its_own() {
    let (_temp, _store, mut ui) = open(&everything());
    for (corner, name) in CORNERS {
        let spoken = [
            name.into(),
            format!("{name} action"),
            format!("{name} delay"),
        ];
        for (i, setting) in spoken.iter().enumerate() {
            let reset = format!("{setting}: Reset");
            ui.get_by_label(&reset).click();
            ui.run();
            assert!(ui.query_by_label(&reset).is_none());
            for (j, key) in KEYS.iter().enumerate() {
                let value = owned(&ui, &["hot_corners", corner, key]);
                assert_eq!(value.is_none(), j <= i, "{corner} {key} after {setting}");
            }
        }
        // Without a default, an action can be set again.
        ui.get_by_label(&format!("{name} action: Set")).click();
        ui.run();
        assert!(owned(&ui, &["hot_corners", corner, "action"]).is_some());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look14_each_setting_shows_when_another_file_sets_it() {
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("external.toml");
    let include = format!("[include]\nfiles = [{file:?}]\n");
    let values = ["true", "\"overview-toggle\"", "200"];
    for (key, value) in KEYS.iter().zip(values) {
        std::fs::write(&file, format!("[hot_corners.top_right]\n{key} = {value}\n")).unwrap();
        let (_temp, _store, ui) = open(&include);
        let mark = ui.get_by_label("Set by another file").rect();
        // Beside or below the name of this setting, and above what comes next.
        let start = place(&ui, "top_right", key).top();
        assert!(mark.bottom() > start, "{key}");
        let next = match *key {
            "enabled" => place(&ui, "top_right", "action"),
            "action" => place(&ui, "top_right", "delay_ms"),
            _ => place(&ui, "bottom_left", "enabled"),
        };
        assert!(mark.top() < next.top(), "{key}");
        assert!(ui.query_by_label_contains(": Reset").is_none());
    }
}

/// Opens the window in a language.
fn in_language(language: &'static str, store: &Store) -> Window {
    let store = store.clone();
    Harness::builder()
        .with_size([960.0, 4000.0])
        .build_eframe(move |cc| {
            sidebar::install_icons(&cc.egui_ctx);
            let settings = settings(&store);
            let text = Text::new(language);
            App::new(Umbriel::default(), store, settings, false, text).unwrap()
        })
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look14_controls_wrap_in_every_width_and_language() {
    let config = everything().replace("overview-toggle", "window-modify-width-left +0.07");
    let (_temp, store, _) = managed(&config);
    for language in ["en-US", "pt-BR"] {
        let mut ui = in_language(language, &store);
        for width in [480.0, 560.0, 640.0, 800.0, 960.0, 1300.0, 1900.0] {
            show(&mut ui, width);
            let controls = controls(&ui);
            // Per corner: a checkbox, two menus or sliders with boxes, and three to reset.
            assert!(controls.len() >= 4 * 8, "{}", controls.len());
            for (i, one) in controls.iter().enumerate() {
                let rect = one.rect();
                let name = label(one);
                assert!(rect.right() <= width, "{language} {width}: {name} {rect:?}");
                for other in &controls[..i] {
                    let both = rect.shrink(1.0).intersect(other.rect().shrink(1.0));
                    let other = label(other);
                    assert!(!both.is_positive(), "{width}: {name} / {other}");
                }
            }
            drop(controls);
            for text in ui.query_all_by_role(Role::Label) {
                let rect = text.rect();
                assert!(rect.right() <= width, "{language} {width}: {text:?}");
            }
            let [name, action, delay] = KEYS.map(|key| place(&ui, "top_left", key));
            assert_eq!(action.left() > name.right(), width >= 960.0, "{width}");
            assert_eq!(delay.left() > action.right(), width >= 1300.0, "{width}");
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look14_a_search_finds_each_of_the_three_settings() {
    let (_temp, _store, mut ui) = open(&everything());
    for (corner, name) in CORNERS {
        for (key, setting) in KEYS.iter().zip(["", " action", " delay"]) {
            let path = format!("hot_corners.{corner}.{key}");
            for search in [&path, &format!("{name}{setting}")] {
                ui.state_mut().search = search.clone();
                ui.run();
                assert_eq!(named(&ui, &path).len(), 1, "{search}");
                ui.get_by_label(&format!("{name}{setting}: Reset"));
            }
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look14_settings_of_a_newer_umbriel_are_shown() {
    let (_temp, _store, mut ui) = open("");
    let newer = [
        "hot_corners.top_left.zz_future",
        "hot_corners.top_left.deep.zz_future",
        "hot_corners.zz_future",
        "hot_corners.top.enabled",
    ];
    let options = &mut ui.state_mut().schema.options;
    let like = |opt: &&Opt| opt.path == "hot_corners.top_left.delay_ms";
    let like = options.iter().find(like).unwrap().clone();
    // Before the others, so that only the page decides where they are.
    for path in newer {
        let path = path.into();
        options.insert(
            0,
            Opt {
                path,
                ..like.clone()
            },
        );
    }
    // One whose type this app does not know.
    let action = |opt: &&mut Opt| opt.path == "hot_corners.top_right.action";
    options.iter_mut().find(action).unwrap().kind = "future".into();
    ui.run();
    let top = |ui: &Window, path: &str| {
        let names = named(ui, path);
        assert_eq!(names.len(), 1, "{path}");
        // They have no name of their own, so the path is visible.
        ui.get_by_label(path);
        names[0].rect().top()
    };
    let second = place(&ui, "top_right", "enabled").top();
    for path in &newer[..2] {
        let top = top(&ui, path);
        assert!(top > place(&ui, "top_left", "delay_ms").top() && top < second);
    }
    for path in &newer[2..] {
        assert!(top(&ui, path) > place(&ui, "bottom_right", "delay_ms").top());
    }
    ui.get_by_label("This app cannot change this setting yet");

    // A corner without its on/off setting keeps its name and the others.
    let options = &mut ui.state_mut().schema.options;
    options.retain(|opt| opt.path != "hot_corners.bottom_left.enabled");
    ui.run();
    place(&ui, "bottom_left", "action");
    ui.get_by_label("Bottom left corner");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look14_every_control_is_named_after_its_corner() {
    for action in [
        "overview-open spread",
        "spawn foot",
        "workspace-switch --index 3",
        "workspace-set-layout toggle master dwindle",
        "window-modify-width-left +0.07",
    ] {
        let config = everything().replace("overview-toggle", action);
        let (_temp, store, _) = managed(&config);
        for language in ["en-US", "pt-BR"] {
            let mut ui = in_language(language, &store);
            show(&mut ui, 960.0);
            let text = Text::new(language);
            let names =
                CORNERS.map(|(corner, _)| text.setting(&format!("hot_corners.{corner}.enabled")).0);
            let starts = CORNERS.map(|(corner, _)| place(&ui, corner, "enabled").top() - 20.0);
            for node in controls(&ui) {
                let top = node.rect().center().y;
                let row = starts.iter().rposition(|start| *start < top).unwrap();
                let name = label(&node).to_lowercase();
                assert!(
                    name.contains(&names[row].to_lowercase()),
                    "{action}: {name}"
                );
            }
        }
    }
    // Also what is only there while an action is chosen.
    let (_temp, _store, mut ui) = open(&everything());
    ui.get_by_role_and_label(Role::ComboBox, "Top right corner action")
        .click();
    ui.run();
    ui.get_by_label("Top right corner action: Search actions");
    ui.event(egui::Event::Text("Run a program".into()));
    ui.run();
    ui.get_by_label_contains("Run a program\n").click();
    settle(&mut ui);
    ui.get_by_label("Top right corner action: Cancel");
    ui.get_by_role_and_label(Role::TextInput, "Top right corner action: Command");
}

#[test]
fn look14_texts_are_translated() {
    let [english, portuguese] = ["en-US", "pt-BR"].map(Text::new);
    for id in ["corner-action", "corner-delay"] {
        assert_ne!(english.get(id), portuguese.get(id), "{id}");
    }
}
