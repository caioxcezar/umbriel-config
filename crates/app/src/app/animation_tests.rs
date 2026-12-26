//! The groups and rows of "Animations" (LOOK-10).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::tests::{close_window, closes, managed, named, owned, settle};
use super::*;

type Window = Harness<'static, App>;

const HEADINGS: [&str; 3] = ["Windows", "Desktop", "Curves and springs"];
const GENERAL: [&str; 3] = [
    "animation.enabled",
    "animation.duration_ms",
    "animation.curve",
];
/// The names of the rows, as in the table of UI-001.
const WINDOWS: [&str; 10] = [
    "Window opening animation",
    "Window closing animation",
    "Window moving animation",
    "Window resizing animation",
    "Window minimizing animation",
    "Window fading animation",
    "Wobbly windows",
    "Border fade animation",
    "Inactive window shade animation",
    "Dialog shade animation",
];
const DESKTOP: [&str; 4] = [
    "Workspace switching animation",
    "Overview animation",
    "Scratchpad animation",
    "Panel animation",
];

fn open(config: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(config);
    // Higher than the window, so that everything can be clicked.
    ui.set_size(egui::vec2(960.0, 9000.0));
    ui.state_mut().section = "animation".into();
    ui.run();
    (temp, store, ui)
}

fn click(ui: &mut Window, button: &str) {
    ui.get_by_role_and_label(Role::Button, button).click();
    ui.run();
}

/// The heading of a group. The menu has a "Windows" too, further left.
fn heading<'a>(ui: &'a Window, name: &'a str) -> egui_kittest::Node<'a> {
    let mut found = ui.query_all_by_role_and_label(Role::Button, name);
    found
        .find(|node| node.accesskit_node().data().is_expanded().is_some())
        .expect(name)
}

fn click_heading(ui: &mut Window, name: &str) {
    heading(ui, name).click();
    ui.run();
}

fn shows(ui: &Window, label: &str) -> bool {
    ui.query_all_by_label(label).next().is_some()
}

fn top(ui: &Window, label: &str) -> f32 {
    ui.query_all_by_label(label)
        .next()
        .expect(label)
        .rect()
        .top()
}

fn shows_setting(ui: &Window, path: &str) -> bool {
    !named(ui, path).is_empty()
}

fn top_of_setting(ui: &Window, path: &str) -> f32 {
    named(ui, path).first().expect(path).rect().top()
}

fn type_into(ui: &mut Window, role: Role, field: &str, text: &str) {
    ui.get_by_role_and_label(role, field).click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
}

/// Clicks with the pointer, or as a screen reader does, which leaves the focus in the field.
fn press(ui: &mut Window, pointer: bool, find: impl Fn(&Window) -> egui_kittest::Node<'_>) {
    let node = find(ui);
    if pointer {
        node.click();
    } else {
        node.click_accesskit();
    }
    ui.run();
}

/// Adds a setting of a newer Umbriel, made from one it is like.
fn add_newer(ui: &mut Window, like: &str, path: &str) {
    let mut newer = ui.state().schema.option(like).unwrap().clone();
    newer.path = path.into();
    ui.state_mut().schema.options.push(newer);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_general_settings_are_above_the_groups() {
    let (_temp, _store, mut ui) = open("");
    click_heading(&mut ui, "Windows");
    for path in GENERAL {
        assert!(top_of_setting(&ui, path) < heading(&ui, "Windows").rect().top());
    }
    let tops = HEADINGS.map(|name| heading(&ui, name).rect().top());
    assert!(tops.is_sorted(), "{tops:?}");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_each_group_has_its_animations() {
    let (_temp, _store, mut ui) = open("");
    // At first, only the windows are open.
    assert!(shows(&ui, "Edit Window opening animation"));
    assert!(!shows(&ui, "Edit Overview animation") && !shows(&ui, "Add curve"));
    click_heading(&mut ui, "Windows");
    for (group, rows) in [("Windows", &WINDOWS[..]), ("Desktop", &DESKTOP[..])] {
        click_heading(&mut ui, group);
        let start = heading(&ui, group).rect().top();
        let mut last = start;
        for row in rows {
            ui.get_by_role_and_label(Role::CheckBox, row);
            let place = top(&ui, &format!("Edit {row}"));
            assert!(place > last, "{row}");
            last = place;
        }
        let buttons = ui.query_all_by_label_contains("Edit ").count();
        assert_eq!(buttons, rows.len(), "{group}");
        click_heading(&mut ui, group);
    }
    click_heading(&mut ui, "Curves and springs");
    assert!(shows(&ui, "Add curve") && shows(&ui, "Add spring"));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_edit_shows_all_other_settings_of_the_animation() {
    let (_temp, _store, mut ui) = open("[animation.windows_in]\nscale = 0.3\nenabled = false\n");
    let inside = |ui: &Window, animation: &str| -> Vec<String> {
        let start = format!("animation.{animation}.");
        let all = ui.state().schema.editable();
        let paths = all.map(|opt| opt.path.clone());
        paths.filter(|path| path.starts_with(&start)).collect()
    };
    let paths = inside(&ui, "windows_in");
    assert_eq!(paths.len(), 6);
    let is_switch = |path: &str| path.ends_with(".enabled") || path.ends_with(".physics");
    for path in &paths {
        assert_eq!(shows_setting(&ui, path), is_switch(path), "{path}");
    }
    // The on/off setting can be reset in the row, and the others once they are shown.
    assert_eq!(ui.query_all_by_label("Reset").count(), 1);
    click(&mut ui, "Edit Window opening animation");
    assert_eq!(ui.query_all_by_label("Reset").count(), 2);
    for path in &paths {
        assert_eq!(named(&ui, path).len(), 1, "{path}");
        let (_, description) = ui.state().text.setting(path);
        assert!(shows(&ui, &description), "{path}");
    }
    // Another animation stays closed.
    assert!(!shows_setting(&ui, "animation.windows_out.scale"));

    click(&mut ui, "Edit Wobbly windows");
    for path in inside(&ui, "windows_drag") {
        assert_eq!(named(&ui, &path).len(), 1, "{path}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_the_checkbox_of_a_row_turns_the_animation_on_and_off() {
    let (_temp, _store, mut ui) = open("");
    for (row, path) in [
        ("Border fade animation", ["animation", "border", "enabled"]),
        ("Wobbly windows", ["animation", "windows_drag", "physics"]),
    ] {
        let before = control::default(ui.state().schema.option(&path.join(".")).unwrap());
        ui.get_by_role_and_label(Role::CheckBox, row).click();
        ui.run();
        let now = owned(&ui, &path).unwrap().as_bool();
        assert_eq!(now.map(|on| !on), before.unwrap().as_bool(), "{row}");
        ui.get_by_label("Reset").click();
        ui.run();
        assert_eq!(owned(&ui, &path), None);
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_no_setting_is_lost() {
    let (_temp, _store, mut ui) = open("");
    let like = "animation.windows_in.scale";
    for path in [
        "animation.windows_in.zz_future",
        "animation.windows_in.deep.zz_future",
        "animation.overview.zz_future",
        "animation.zz_future",
        "animation.new_kind.zz_future",
    ] {
        add_newer(&mut ui, like, path);
    }
    // One whose on/off setting has a type this app does not know.
    let options = &mut ui.state_mut().schema.options;
    let switch = options
        .iter_mut()
        .find(|o| o.path == "animation.layers.enabled");
    switch.unwrap().kind = "future".into();
    ui.run();
    // Those without a known animation are visible right away, above the groups.
    for path in ["animation.zz_future", "animation.new_kind.zz_future"] {
        assert!(
            top_of_setting(&ui, path) < heading(&ui, "Windows").rect().top(),
            "{path}"
        );
    }
    assert!(!shows_setting(&ui, "animation.windows_in.zz_future"));
    ui.state_mut().groups.open_all();
    ui.run();
    let paths: Vec<_> = ui
        .state()
        .schema
        .editable()
        .map(|o| o.path.clone())
        .collect();
    let mut seen = 0;
    for path in paths.iter().filter(|path| path.starts_with("animation.")) {
        assert_eq!(named(&ui, path).len(), 1, "{path}");
        seen += 1;
    }
    assert!(seen > 70, "{seen}");
    let (new, next) = (
        "animation.windows_in.zz_future",
        "Hide Window closing animation",
    );
    assert!(top_of_setting(&ui, new) > top(&ui, "Hide Window opening animation"));
    assert!(top_of_setting(&ui, new) < top(&ui, next));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_the_summary_tells_what_applies() {
    let own = "Umbriel’s own curve";
    let summary = |config: &str, row: &str| {
        let (_temp, _store, mut ui) = open(config);
        click_heading(&mut ui, "Desktop");
        let button = ui.get_by_label(&format!("Edit {row}")).rect();
        let beside = |rect: egui::Rect| {
            rect.left() > button.right() && rect.y_range().intersects(button.y_range())
        };
        let labels = ui.query_all_by_role(Role::Label);
        let mut beside = labels.filter(|node| beside(node.rect()));
        let label = beside.next().expect("a summary").accesskit_node();
        label.value().or_else(|| label.label()).unwrap()
    };
    let windows = "Window opening animation";
    let silk = "[animation.springs.silk]\nstiffness = 300.0\ndamping = 0.8\n";
    for (config, row, expected) in [
        // Its default is a spring, which has no duration to set.
        ("", windows, own.to_owned()),
        (
            "[animation.windows_in]\nduration_ms = 400\n",
            windows,
            own.into(),
        ),
        ("", "Panel animation", format!("250 ms, {own}")),
        // The general settings apply to animations without their own.
        (
            "[animation]\nduration_ms = 400\n",
            "Panel animation",
            format!("400 ms, {own}"),
        ),
        (
            "[animation]\ncurve = \"linear\"\n",
            windows,
            "250 ms, Even speed".into(),
        ),
        (
            "[animation]\nduration_ms = 400\ncurve = \"linear\"\n\
             [animation.windows_in]\nduration_ms = 90\ncurve = \"over-shoot\"\n",
            windows,
            "90 ms, Goes a little too far".into(),
        ),
        (
            &format!("[animation]\nduration_ms = 400\ncurve = \"Silk\"\n{silk}"),
            windows,
            "silk".into(),
        ),
        (
            "",
            "Wobbly windows",
            "Wobble stiffness: 36, Wobble fade: 6.5".into(),
        ),
    ] {
        assert_eq!(summary(config, row), expected, "{config}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_closing_keeps_an_unfinished_edit() {
    let path = ["animation", "windows_in", "duration_ms"];
    let row = "Window opening animation";
    for pointer in [true, false] {
        // Closing the animation, its group, and both one after the other.
        for (animation, group) in [(true, false), (false, true), (true, true)] {
            let (_temp, store, mut ui) = open("[animation.windows_in]\nduration_ms = 300\n");
            click(&mut ui, &format!("Edit {row}"));
            type_into(&mut ui, Role::SpinButton, "Window opening duration", "450");
            assert_eq!(owned(&ui, &path), Some(300.into()));
            if animation {
                press(&mut ui, pointer, |ui| {
                    ui.get_by_label("Hide Window opening animation")
                });
                assert!(!shows(&ui, "Window opening duration"));
            }
            if group {
                press(&mut ui, pointer, |ui| heading(ui, "Windows"));
                assert!(!shows(&ui, row));
            }
            assert_eq!(owned(&ui, &path), Some(450.into()));
            ui.get_by_label("Save").click();
            settle(&mut ui);
            let saved = store.load().unwrap().owned;
            assert_eq!(saved["animation"]["windows_in"]["duration_ms"], 450.into());
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_closing_the_curves_keeps_an_unfinished_spring() {
    let config = "[animation.springs.snap]\nstiffness = 300.0\ndamping = 0.8\n";
    for pointer in [true, false] {
        let (_temp, _store, mut ui) = open(config);
        click_heading(&mut ui, "Curves and springs");
        click(&mut ui, "Edit curve “snap”");
        type_into(&mut ui, Role::SpinButton, "Damping", "0.5");
        press(&mut ui, pointer, |ui| heading(ui, "Curves and springs"));
        assert!(!shows(&ui, "Hide curve “snap”"));
        let damping = owned(&ui, &["animation", "springs", "snap", "damping"]);
        assert_eq!(damping, Some(0.5.into()), "pointer: {pointer}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_changes_in_closed_groups_are_asked_about_and_saved() {
    let (_temp, store, mut ui) = open("");
    ui.get_by_role_and_label(Role::CheckBox, "Border fade animation")
        .click();
    ui.run();
    click_heading(&mut ui, "Windows");
    assert!(!close_window(&mut ui));
    ui.get_by_label("Save and close").click();
    assert!(closes(&mut ui));
    let saved = store.load().unwrap().owned;
    assert_eq!(saved["animation"]["border"]["enabled"], false.into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_search_ignores_closed_groups_and_animations() {
    let (_temp, _store, mut ui) = open("");
    click_heading(&mut ui, "Windows");
    for path in [
        "animation.windows_in.scale",
        "animation.overview.workspace_curve",
        "animation.windows_drag.physics",
        "animation.beziers",
    ] {
        ui.state_mut().search = path.into();
        ui.run();
        assert!(shows_setting(&ui, path), "{path}");
        assert!(!shows(&ui, "Curves and springs"));
    }
    ui.state_mut().search.clear();
    ui.run();
    assert!(!shows(&ui, "Edit Window opening animation") && shows(&ui, "Curves and springs"));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look10_groups_and_rows_work_with_the_keyboard_and_say_their_state() {
    type Find = fn(&Window) -> egui_kittest::Node<'_>;
    let row: Find = |ui| {
        let mut buttons = ui.query_all_by_label_contains("Window opening animation");
        let button = buttons.find(|node| node.accesskit_node().role() == Role::Button);
        button.expect("the button of the row")
    };
    let (_temp, _store, mut ui) = open("");
    let expanded = |ui: &Window, find: Find| {
        let state = find(ui).accesskit_node().data().is_expanded();
        state.expect("it says whether it is open")
    };
    let finds: [(Find, bool); 3] = [
        (row, false),
        (|ui| heading(ui, "Windows"), true),
        (|ui| heading(ui, "Curves and springs"), false),
    ];
    for (find, open) in finds {
        assert_eq!(expanded(&ui, find), open);
        for _ in 0..100 {
            if find(&ui).is_focused() {
                break;
            }
            ui.key_press(egui::Key::Tab);
            ui.run();
        }
        assert!(find(&ui).is_focused(), "Tab reaches it");
        for (key, open) in [(egui::Key::Enter, !open), (egui::Key::Space, open)] {
            ui.key_press(key);
            ui.run();
            assert_eq!(expanded(&ui, find), open);
            assert!(find(&ui).is_focused(), "it keeps the focus");
        }
    }
}

#[test]
fn look10_texts_are_translated() {
    let ids = [
        "animation-group-windows",
        "animation-group-windows-help",
        "animation-group-desktop",
        "animation-group-desktop-help",
        "animation-group-curves",
        "animation-group-curves-help",
        "animation-curve-standard",
    ];
    let [english, portuguese] = ["en-US", "pt-BR"].map(Text::new);
    for id in ids {
        assert_ne!(english.get(id), portuguese.get(id), "{id}");
    }
}
