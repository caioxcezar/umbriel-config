//! The groups of "Windows", "Colors" and "Arrangement" (LOOK-12).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::tests::{close_window, closes, managed, named, owned, settle};
use super::*;

type Window = Harness<'static, App>;

/// Each page with the number of settings that are always visible, and its groups: the heading, the
/// table it holds and the number of settings in Umbriel 1.1.0.
type Page = (
    &'static str,
    usize,
    &'static [(&'static str, &'static str, usize)],
);
const PAGES: [Page; 3] = [
    (
        "appearance",
        6,
        &[
            ("Blur", "blur", 9),
            ("Shadows", "shadow", 4),
            ("Tab bar", "tab_bar", 14),
            ("Title bar", "title_bar", 14),
        ],
    ),
    (
        "colors",
        10,
        &[
            ("Borders", "border", 3),
            ("Tab bar", "tab_bar", 8),
            ("Title bar", "title_bar", 13),
            ("Overview", "overview", 3),
        ],
    ),
    (
        "layout",
        5,
        &[
            ("Scrolling", "scrolling", 5),
            ("Splits", "dwindle", 2),
            ("Main window", "master", 4),
            ("Stacking", "stacking", 9),
            ("Tabs", "tabs", 5),
            ("Reserved space", "struts", 4),
        ],
    ),
];

fn go_to(ui: &mut Window, section: &str) {
    ui.state_mut().section = section.into();
    ui.run();
}

fn open(config: &str, section: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(config);
    // Higher than the window, so that everything can be clicked.
    ui.set_size(egui::vec2(960.0, 5000.0));
    go_to(&mut ui, section);
    (temp, store, ui)
}

/// The heading of a group. The menu has a button "Overview" too, but only headings say whether they are
/// open.
fn find_heading<'a>(ui: &'a Window, name: &str) -> Option<egui_kittest::Node<'a>> {
    let mut found = ui
        .query_all_by_role(Role::Button)
        .filter(|node| node.accesskit_node().label().as_deref() == Some(name))
        .filter(|node| node.accesskit_node().data().is_expanded().is_some());
    let first = found.next();
    assert!(found.next().is_none(), "one heading {name}");
    first
}

fn heading<'a>(ui: &'a Window, name: &str) -> egui_kittest::Node<'a> {
    find_heading(ui, name).unwrap_or_else(|| panic!("no heading {name}"))
}

fn click(ui: &mut Window, name: &str) {
    heading(ui, name).click();
    ui.run();
}

fn expanded(ui: &Window, name: &str) -> bool {
    heading(ui, name).accesskit_node().data().is_expanded() == Some(true)
}

fn shows(ui: &Window, path: &str) -> bool {
    !named(ui, path).is_empty()
}

/// The settings of the schema directly in this table, or at any depth in it.
fn settings_in(ui: &Window, table: &str, deep: bool) -> Vec<String> {
    let prefix = format!("{table}.");
    let paths = ui.state().schema.editable().map(|opt| opt.path.clone());
    paths
        .filter(|path| {
            let rest = path.strip_prefix(&prefix);
            rest.is_some_and(|rest| deep || !rest.contains('.'))
        })
        .collect()
}

/// Which headings of this page are open.
fn open_groups(ui: &Window, page: &Page) -> Vec<&'static str> {
    let names = page.2.iter().map(|(name, ..)| *name);
    names.filter(|name| expanded(ui, name)).collect()
}

fn add_setting(ui: &mut Window, path: &str) {
    let mut newer = ui.state().schema.option("layout.gap").unwrap().clone();
    newer.path = path.into();
    ui.state_mut().schema.options.push(newer);
}

/// Types over what this field holds, without leaving it.
fn type_into(ui: &mut Window, role: Role, field: &str, text: &str) {
    ui.get_by_role_and_label(role, field).click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
}

/// Closes a group with the pointer, or as a screen reader does, which leaves the focus in the field.
fn close(ui: &mut Window, name: &str, pointer: bool) {
    let node = heading(ui, name);
    if pointer {
        node.click();
    } else {
        node.click_accesskit();
    }
    ui.run();
    assert!(!expanded(ui, name), "{name}");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_pages_show_general_settings_and_groups() {
    let (_temp, _store, mut ui) = open("", "appearance");
    for page in PAGES {
        let (section, general, groups) = page;
        go_to(&mut ui, section);
        for name in open_groups(&ui, &page) {
            click(&mut ui, name);
        }
        let always = settings_in(&ui, section, false);
        assert_eq!(always.len(), general, "{section}");
        let total: usize = groups.iter().map(|(_, _, count)| count).sum();
        assert_eq!(settings_in(&ui, section, true).len(), general + total);

        let mut above = 0.0;
        for path in &always {
            let row = named(&ui, path);
            assert_eq!(row.len(), 1, "{path}");
            above = f32::max(above, row[0].rect().bottom());
        }
        for (name, table, count) in groups {
            let heading = heading(&ui, name).rect();
            assert!(heading.top() >= above, "{name} is in its place");
            above = heading.bottom();

            let inside = settings_in(&ui, &format!("{section}.{table}"), true);
            assert_eq!(inside.len(), *count, "{section}.{table}");
            assert!(!inside.iter().any(|path| shows(&ui, path)), "{name}");
            click(&mut ui, name);
            assert_eq!(open_groups(&ui, &page), [*name]);
            for path in &inside {
                assert_eq!(named(&ui, path).len(), 1, "{path}");
            }
            assert!(always.iter().all(|path| shows(&ui, path)));
            click(&mut ui, name);
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_groups_of_windows_and_colors_are_closed_at_first() {
    let (_temp, _store, mut ui) = open("", "appearance");
    for page in &PAGES[..2] {
        go_to(&mut ui, page.0);
        assert!(open_groups(&ui, page).is_empty(), "{}", page.0);
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_group_of_the_chosen_arrangement_is_open_at_first() {
    for (mode, group) in [
        (None, "Scrolling"),
        (Some("scrolling"), "Scrolling"),
        (Some("dwindle"), "Splits"),
        (Some("master"), "Main window"),
        (Some("stacking"), "Stacking"),
    ] {
        let config = mode.map(|mode| format!("[layout]\nmode = \"{mode}\"\n"));
        let (_temp, _store, ui) = open(&config.unwrap_or_default(), "layout");
        // The other headings are there too, or this would fail.
        assert_eq!(open_groups(&ui, &PAGES[2]), [group], "{mode:?}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_the_first_look_at_arrangement_decides_what_is_open() {
    let path = ["layout", "mode"].map(str::to_owned);
    let choose = |ui: &mut Window, mode: &str| {
        value::set(&mut ui.state_mut().loaded.owned, &path, mode.into());
        ui.run();
    };
    let (_temp, _store, mut ui) = open("", "appearance");
    // Nor does a search count, which has no groups.
    ui.state_mut().section = "layout".into();
    ui.state_mut().search = "gap".into();
    ui.run();
    choose(&mut ui, "master");
    ui.state_mut().search.clear();
    ui.run();
    assert_eq!(open_groups(&ui, &PAGES[2]), ["Main window"]);

    // From then on, only people open and close groups.
    choose(&mut ui, "stacking");
    assert_eq!(open_groups(&ui, &PAGES[2]), ["Main window"]);
    click(&mut ui, "Main window");
    click(&mut ui, "Tabs");
    go_to(&mut ui, "colors");
    go_to(&mut ui, "layout");
    assert_eq!(open_groups(&ui, &PAGES[2]), ["Tabs"]);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_an_arrangement_from_an_external_file_counts_and_an_unknown_one_opens_nothing() {
    for (mode, expected) in [("master", vec!["Main window"]), ("spiral", vec![])] {
        let (_temp, _store, mut ui) = open("", "appearance");
        let path = ["layout", "mode"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.effective, &path, mode.into());
        go_to(&mut ui, "layout");
        assert_eq!(open_groups(&ui, &PAGES[2]), expected, "{mode}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_settings_of_a_newer_umbriel_are_not_lost() {
    let (_temp, _store, mut ui) = open("", "appearance");
    for (section, _, groups) in PAGES {
        go_to(&mut ui, section);
        // Directly on the page, in an unknown table, and in one whose name only begins alike.
        let visible = [
            format!("{section}.zz_future"),
            format!("{section}.zz_table.future"),
            format!("{section}.{}_more.future", groups[1].1),
        ];
        let grouped = groups.iter().map(|(name, table, _)| {
            let inside = format!("{section}.{table}");
            let paths = [
                format!("{inside}.zz_future"),
                format!("{inside}.zz_table.future"),
            ];
            (*name, paths)
        });
        let grouped: Vec<_> = grouped.collect();
        for path in visible.iter().chain(grouped.iter().flat_map(|(_, p)| p)) {
            add_setting(&mut ui, path);
        }
        ui.run();
        for path in &visible {
            assert!(shows(&ui, path), "{path}");
        }
        for (name, paths) in &grouped {
            let is_open = expanded(&ui, name);
            assert!(paths.iter().all(|path| shows(&ui, path) == is_open));
            if !is_open {
                click(&mut ui, name);
            }
            assert!(paths.iter().all(|path| shows(&ui, path)), "{name}");
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_closing_keeps_an_unfinished_edit() {
    let config = "[appearance.tab_bar]\ntitle_format = \"a\"\n[colors.border]\nfocused = \"#FF0000FF\"\n[layout.struts]\ntop = 3\n";
    for pointer in [true, false] {
        let (_temp, store, mut ui) = open(config, "appearance");
        for (section, heading, table, key, role, field, typed, expected) in [
            (
                "appearance",
                "Tab bar",
                "tab_bar",
                "title_format",
                Role::TextInput,
                "Tab text",
                "b",
                Value::from("b"),
            ),
            (
                "colors",
                "Borders",
                "border",
                "focused",
                Role::TextInput,
                "Active window border color",
                "#00FF00FF",
                "#00FF00FF".into(),
            ),
            (
                "layout",
                "Reserved space",
                "struts",
                "top",
                Role::SpinButton,
                "Reserved space, top",
                "12",
                12.into(),
            ),
        ] {
            let path = [section, table, key];
            go_to(&mut ui, section);
            click(&mut ui, heading);
            let before = owned(&ui, &path);
            type_into(&mut ui, role, field, typed);
            assert_eq!(owned(&ui, &path), before, "{field} is still being typed");
            close(&mut ui, heading, pointer);
            assert_eq!(owned(&ui, &path), Some(expected.clone()), "{field}");
            click(&mut ui, heading);
            assert_eq!(owned(&ui, &path), Some(expected), "{field}");
        }
        ui.get_by_label("Save").click();
        settle(&mut ui);
        let saved = store.load().unwrap().owned;
        assert_eq!(saved["appearance"]["tab_bar"]["title_format"], "b".into());
        assert_eq!(saved["colors"]["border"]["focused"], "#00FF00FF".into());
        assert_eq!(saved["layout"]["struts"]["top"], 12.into());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_closing_keeps_a_color_from_the_open_picker() {
    for pointer in [true, false] {
        let (_temp, _store, mut ui) = open("[colors.border]\nfocused = \"#FF0000FF\"\n", "colors");
        click(&mut ui, "Borders");
        ui.get_by_role_and_label(Role::ColorWell, "Active window border color")
            .click();
        ui.run();
        ui.get_by_role_and_label(Role::Slider, "Hue").focus();
        ui.run();
        for _ in 0..60 {
            ui.key_press(egui::Key::ArrowRight);
            ui.run();
        }
        let path = ["colors", "border", "focused"];
        assert_eq!(owned(&ui, &path), Some("#FF0000FF".into()));
        close(&mut ui, "Borders", pointer);
        assert_eq!(owned(&ui, &path), Some("#FFFF00FF".into()));
        assert!(!shows(&ui, "colors.border.focused"));
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_changes_in_closed_groups_are_asked_about_and_saved() {
    let config = "[appearance.tab_bar]\ntitle_format = \"a\"\n";
    let (_temp, store, mut ui) = open(config, "appearance");
    click(&mut ui, "Tab bar");
    type_into(&mut ui, Role::TextInput, "Tab text", "b");
    click(&mut ui, "Tab bar");
    assert!(!close_window(&mut ui));
    ui.get_by_label("Save and close").click();
    assert!(closes(&mut ui));
    let saved = store.load().unwrap().owned;
    assert_eq!(saved["appearance"]["tab_bar"]["title_format"], "b".into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_search_ignores_closed_groups() {
    let (_temp, _store, mut ui) = open("", "appearance");
    for (section, _, groups) in PAGES {
        go_to(&mut ui, section);
        for (name, table, _) in groups {
            if expanded(&ui, name) {
                click(&mut ui, name);
            }
            let table = format!("{section}.{table}");
            let inside = settings_in(&ui, &table, true);
            assert!(!inside.iter().any(|path| shows(&ui, path)));
            ui.state_mut().search = format!("{table}.");
            ui.run();
            assert!(inside.iter().all(|path| shows(&ui, path)), "{table}");
            assert!(find_heading(&ui, name).is_none(), "{name}");
            ui.state_mut().search.clear();
            ui.run();
            assert!(!inside.iter().any(|path| shows(&ui, path)));
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look12_headings_work_with_the_keyboard_and_say_their_state() {
    let (_temp, _store, mut ui) = open("", "appearance");
    for (section, _, groups) in PAGES {
        go_to(&mut ui, section);
        for (name, ..) in groups {
            let focused = |ui: &Window| heading(ui, name).is_focused();
            for _ in 0..120 {
                if focused(&ui) {
                    break;
                }
                ui.key_press(egui::Key::Tab);
                ui.run();
            }
            assert!(focused(&ui), "Tab reaches {name}");
            let before = expanded(&ui, name);
            for (key, open) in [(egui::Key::Enter, !before), (egui::Key::Space, before)] {
                ui.key_press(key);
                ui.run();
                assert_eq!(expanded(&ui, name), open, "{name}");
                assert!(focused(&ui), "{name} keeps the focus");
            }
        }
    }
}

#[test]
fn look12_group_names_are_translated() {
    for (page, groups) in [
        (
            "appearance",
            &["blur", "shadows", "tab-bar", "title-bar"][..],
        ),
        ("colors", &["borders", "tab-bar", "title-bar", "overview"]),
        (
            "layout",
            &[
                "scrolling",
                "splits",
                "main-window",
                "stacking",
                "tabs",
                "reserved-space",
            ],
        ),
    ] {
        for group in groups {
            for id in [
                format!("{page}-group-{group}"),
                format!("{page}-group-{group}-help"),
            ] {
                let text = |language| Text::new(language).optional(&id);
                assert!(text("en-US").is_some(), "{id}");
                assert_ne!(text("en-US"), text("pt-BR"), "{id}");
            }
        }
    }
}
