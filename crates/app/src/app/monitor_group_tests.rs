//! The groups of "Monitors" (LOOK-13).

use eframe::egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use egui_kittest::{Harness, Node};

use super::tests::{close_window, closes, managed, monitor, named, owned, settle};
use super::*;

type Window = Harness<'static, App>;

const BASIC: [&str; 6] = [
    "enabled",
    "mode",
    "scale",
    "transform",
    "position",
    "focus_at_startup",
];
const GROUPS: [(&str, &[&str]); 4] = [
    (
        "Color and HDR",
        &[
            "hdr",
            "sdr_white",
            "sdr_transfer",
            "sdr_gamut",
            "color_profile",
            "bit_depth",
        ],
    ),
    ("Performance", &["vrr", "tearing", "direct_scanout"]),
    (
        "Workspaces and layout",
        &[
            "workspaces",
            "min_workspaces",
            "cyclic_workspaces",
            "workspace_axis",
            "layout.mode",
            "layout.scrolling.default_extent_fraction",
        ],
    ),
    ("Effects", &["screen_effect", "screen_cast_effect"]),
];

/// Sets something for both monitors, so that their config paths have these names.
const BOTH: &str = "[output.DP-1]\nsdr_white = 200\n[output.DP-2]\nsdr_white = 300\n";
const WHITE: [&str; 3] = ["output", "DP-1", "sdr_white"];

fn open(config: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(config);
    // Higher than the window, so that everything can be clicked.
    ui.set_size(egui::vec2(960.0, 4000.0));
    ui.state_mut().section = "output".into();
    ui.run();
    (temp, store, ui)
}

/// The heading of a group. The menu has an "Effects" too, but only headings say whether they are open.
fn find_heading<'a>(ui: &'a Window, name: &str) -> Option<Node<'a>> {
    ui.query_all_by_role(Role::Button)
        .filter(|node| node.accesskit_node().label().as_deref() == Some(name))
        .find(|node| node.accesskit_node().data().is_expanded().is_some())
}

fn heading<'a>(ui: &'a Window, name: &str) -> Node<'a> {
    find_heading(ui, name).unwrap_or_else(|| panic!("no heading {name}"))
}

fn click(ui: &mut Window, name: &str) {
    heading(ui, name).click();
    ui.run();
}

fn expanded(ui: &Window, name: &str) -> bool {
    heading(ui, name).accesskit_node().data().is_expanded() == Some(true)
}

fn open_groups(ui: &Window) -> Vec<&'static str> {
    let names = GROUPS.iter().map(|(name, _)| *name);
    names.filter(|name| expanded(ui, name)).collect()
}

/// Where the row of this setting of a monitor is, if it is shown.
fn row(ui: &Window, monitor: &str, key: &str) -> Option<egui::Rect> {
    let rows = named(ui, &format!("output.{monitor}.{key}"));
    assert!(rows.len() <= 1, "{key} is shown once");
    rows.first().map(|row| row.rect())
}

/// The button of a monitor below the picture, which has one with the same name.
fn choose(ui: &mut Window, monitor: &str) {
    let mut buttons: Vec<_> = ui.get_all_by_label(monitor).collect();
    buttons.sort_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    buttons.last().unwrap().click();
    drop(buttons);
    ui.run();
}

fn type_white(ui: &mut Window, text: &str) {
    ui.get_by_role_and_label(Role::SpinButton, "Normal brightness in HDR")
        .click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
}

fn number(ui: &Window, path: &[&str]) -> Option<f64> {
    let value = owned(ui, path)?;
    value.as_float().or(value.as_integer().map(|n| n as f64))
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look13_page_shows_basic_settings_and_groups_below_the_picture() {
    let (_temp, _store, mut ui) = open(BOTH);
    assert!(open_groups(&ui).is_empty(), "all are closed at first");
    let known: usize = GROUPS.iter().map(|(_, keys)| keys.len()).sum();
    let all = ui.state().schema.per_monitor().count();
    assert_eq!(all, BASIC.len() + known, "every setting has its place");

    let picture = ui.get_all_by_label("DP-1").map(|node| node.rect().bottom());
    let mut above = picture.fold(0.0, f32::max);
    for key in BASIC {
        let row = row(&ui, "DP-1", key).unwrap_or_else(|| panic!("{key} is visible"));
        assert!(row.top() >= above, "{key} is in its place");
        above = row.bottom();
    }
    for (name, keys) in GROUPS {
        let place = heading(&ui, name).rect();
        assert!(place.top() >= above, "{name} is in its place");
        above = place.bottom();
        assert!(keys.iter().all(|key| row(&ui, "DP-1", key).is_none()));
        click(&mut ui, name);
        assert_eq!(open_groups(&ui), [name]);
        for key in keys {
            let row = row(&ui, "DP-1", key).unwrap_or_else(|| panic!("{key} is in {name}"));
            assert!(row.top() >= above, "{key} is below {name}");
        }
        click(&mut ui, name);
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look13_choosing_another_monitor_keeps_the_same_groups_open() {
    // One that is off and one that is not connected have the same groups.
    let config = format!("{BOTH}enabled = false\n[output.DP-9]\nscale = 1.0\n");
    let (_temp, _store, mut ui) = open(&config);
    click(&mut ui, "Color and HDR");
    click(&mut ui, "Effects");
    for (button, monitor) in [
        ("DP-2, off", "DP-2"),
        ("DP-9, not connected", "DP-9"),
        ("DP-1", "DP-1"),
    ] {
        choose(&mut ui, button);
        assert_eq!(open_groups(&ui), ["Color and HDR", "Effects"], "{monitor}");
        assert!(row(&ui, monitor, "hdr").is_some(), "{monitor}");
        assert!(row(&ui, monitor, "screen_effect").is_some(), "{monitor}");
        assert!(row(&ui, monitor, "vrr").is_none(), "{monitor}");
    }
    // Nor does connecting or removing one, or a look at another page.
    ui.state_mut().set_monitors(vec![monitor("DP-2", 0)]);
    ui.run();
    assert_eq!(open_groups(&ui), ["Color and HDR", "Effects"]);
    ui.state_mut().section = "layout".into();
    ui.run();
    ui.state_mut().section = "output".into();
    ui.run();
    assert_eq!(open_groups(&ui), ["Color and HDR", "Effects"]);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look13_settings_of_a_newer_umbriel_are_visible() {
    let (_temp, _store, mut ui) = open(BOTH);
    // Also next to settings that are in a group, and with a name that only begins alike.
    let newer = ["zz_future", "layout.zz_future", "hdr_more", "zz.enabled"];
    for key in newer {
        let scale = ui.state().schema.option("output.<name>.scale");
        let mut opt = scale.unwrap().clone();
        opt.path = format!("output.<name>.{key}");
        ui.state_mut().schema.options.push(opt);
    }
    ui.run();
    assert!(open_groups(&ui).is_empty());
    let first = heading(&ui, GROUPS[0].0).rect().top();
    for key in newer {
        let row = row(&ui, "DP-1", key).unwrap_or_else(|| panic!("{key} is visible"));
        assert!(row.bottom() <= first, "{key} is above the groups");
    }
    // With one monitor on, only its own on/off setting is left out.
    ui.state_mut().set_monitors(vec![monitor("DP-1", 0)]);
    ui.run();
    assert!(row(&ui, "DP-1", "enabled").is_none());
    assert!(row(&ui, "DP-1", "zz.enabled").is_some());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look13_closing_a_group_keeps_an_unfinished_edit() {
    // With the pointer, or as a screen reader does, which leaves the focus in the field.
    for pointer in [true, false] {
        let (_temp, store, mut ui) = open(BOTH);
        click(&mut ui, "Color and HDR");
        type_white(&mut ui, "250");
        assert_eq!(number(&ui, &WHITE), Some(200.0), "still being typed");
        let node = heading(&ui, "Color and HDR");
        if pointer {
            node.click();
        } else {
            node.click_accesskit();
        }
        ui.run();
        assert!(open_groups(&ui).is_empty());
        assert!(row(&ui, "DP-1", "sdr_white").is_none());
        assert_eq!(number(&ui, &WHITE), Some(250.0));

        // The change in the closed group is asked about and saved.
        assert!(!close_window(&mut ui));
        ui.get_by_label("Save and close").click();
        assert!(!closes(&mut ui));
        ui.get_by_label("Keep changes").click();
        assert!(closes(&mut ui));
        let path = WHITE.map(str::to_owned);
        let saved = store.load().unwrap().owned;
        assert_eq!(value::get(&saved, &path), owned(&ui, &WHITE).as_ref());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look13_choosing_another_monitor_keeps_an_unfinished_edit_in_a_group() {
    let (_temp, _store, mut ui) = open(BOTH);
    click(&mut ui, "Color and HDR");
    type_white(&mut ui, "250");
    choose(&mut ui, "DP-2");
    assert_eq!(number(&ui, &WHITE), Some(250.0));
    assert_eq!(number(&ui, &["output", "DP-2", "sdr_white"]), Some(300.0));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look13_keeping_or_undoing_a_change_in_a_closed_group_works() {
    for (answer, expected) in [("Keep changes", 250.0), ("Undo", 200.0)] {
        let (_temp, store, mut ui) = open(BOTH);
        click(&mut ui, "Performance");
        click(&mut ui, "Color and HDR");
        type_white(&mut ui, "250");
        click(&mut ui, "Color and HDR");
        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label(answer).click();
        settle(&mut ui);
        assert_eq!(number(&ui, &WHITE), Some(expected), "{answer}");
        assert!(!ui.state().dirty(), "{answer}");
        assert_eq!(store.load().unwrap().owned, ui.state().loaded.owned);
        assert_eq!(open_groups(&ui), ["Performance"], "{answer}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look13_search_shows_all_settings_without_headings() {
    let (_temp, _store, mut ui) = open(BOTH);
    ui.state_mut().search = "monitors".into();
    ui.run();
    for (name, keys) in GROUPS {
        assert!(find_heading(&ui, name).is_none(), "{name}");
        assert!(keys.iter().all(|key| row(&ui, "DP-1", key).is_some()));
    }
    ui.state_mut().search.clear();
    ui.run();
    assert!(open_groups(&ui).is_empty());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look13_headings_work_with_the_keyboard_and_say_their_state() {
    let (_temp, _store, mut ui) = open(BOTH);
    for (name, _) in GROUPS {
        let focused = |ui: &Window| heading(ui, name).is_focused();
        for _ in 0..120 {
            if focused(&ui) {
                break;
            }
            ui.key_press(egui::Key::Tab);
            ui.run();
        }
        assert!(focused(&ui), "Tab reaches {name}");
        for (key, open) in [(egui::Key::Enter, true), (egui::Key::Space, false)] {
            ui.key_press(key);
            ui.run();
            assert_eq!(expanded(&ui, name), open, "{name}");
            assert!(focused(&ui), "{name} keeps the focus");
        }
    }
}

#[test]
fn look13_group_names_are_translated() {
    for group in ["color", "performance", "workspaces", "effects"] {
        for id in [
            format!("output-group-{group}"),
            format!("output-group-{group}-help"),
        ] {
            let text = |language| Text::new(language).optional(&id);
            assert!(text("en-US").is_some(), "{id}");
            assert_ne!(text("en-US"), text("pt-BR"), "{id}");
        }
    }
}
