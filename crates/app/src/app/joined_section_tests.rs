//! Sections that share a page with another one (LOOK-15).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::newer_umbriel::open_newer;
use super::tests::{managed, named, settle};
use super::*;

type Window = Harness<'static, App>;

/// Each page with its sections: the key and the heading. The first has none.
const PAGES: [(&str, &[(&str, &str)]); 2] = [
    (
        "workspaces",
        &[("workspaces", ""), ("workspace", "Named workspaces")],
    ),
    (
        "general",
        &[
            ("general", ""),
            ("events", "Laptop lid"),
            ("screencast", "Screen sharing"),
        ],
    ),
];

fn open(config: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(config);
    // Higher than the window, so that everything can be clicked.
    ui.set_size(egui::vec2(960.0, 3000.0));
    ui.run();
    (temp, store, ui)
}

/// Opens a page by its entry in the menu.
fn choose(ui: &mut Window, section: &str) {
    let name = ui.state().text.section(section).0;
    let entries: Vec<_> = ui
        .query_all_by_role_and_label(Role::Button, &name)
        .collect();
    assert_eq!(entries.len(), 1, "{name}");
    entries[0].click();
    drop(entries);
    ui.run();
    assert_eq!(ui.state().section, section);
}

fn settings_of(ui: &Window, section: &str) -> Vec<String> {
    let paths = ui.state().schema.editable().map(|opt| opt.path.clone());
    paths
        .filter(|path| path.split('.').next() == Some(section))
        .collect()
}

/// Every setting is shown once, below the heading of its section.
fn check_pages(ui: &mut Window) {
    for (page, sections) in PAGES {
        choose(ui, page);
        let mut above = 0.0;
        for (section, heading) in sections {
            if !heading.is_empty() {
                let heading = ui.get_by_role_and_label(Role::Label, heading).rect();
                assert!(heading.top() >= above, "{section} is in its place");
                above = heading.top();
            }
            let settings = settings_of(ui, section);
            assert!(!settings.is_empty(), "{section}");
            let mut bottom = above;
            for path in settings {
                let row = named(ui, &path);
                assert_eq!(row.len(), 1, "{path}");
                assert!(row[0].rect().top() >= above, "{path} is in its section");
                bottom = f32::max(bottom, row[0].rect().bottom());
            }
            above = bottom;
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look15_joined_sections_are_on_the_page_of_another() {
    let (_temp, _store, mut ui) = open("");
    let is_button = |ui: &Window, name: &str| {
        let found = ui.query_all_by_role_and_label(Role::Button, name);
        found.count() > 0
    };
    for name in ["Named workspaces", "Laptop lid", "Screen sharing"] {
        assert!(!is_button(&ui, name), "{name}");
    }
    assert_eq!(ui.state().pages.len() + 3, ui.state().sections.len());
    check_pages(&mut ui);
}

/// Settings without text come last in the schema, but not on the page.
#[test]
#[ignore = "needs the umbriel binary"]
fn look15_newer_settings_stay_in_their_section() {
    let (_temp, _store, mut ui) = open("");
    for path in ["general.newer", "workspaces.newer", "events.newer"] {
        let schema = &mut ui.state_mut().schema;
        let mut newer = schema.option("general.show_cheatsheet").unwrap().clone();
        newer.path = path.into();
        schema.options.push(newer);
    }
    check_pages(&mut ui);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look15_search_finds_the_moved_settings_without_headings() {
    let (_temp, _store, mut ui) = open("");
    for section in ["workspace", "events", "screencast"] {
        for path in settings_of(&ui, section) {
            for words in [path.clone(), ui.state().text.setting(&path).0] {
                ui.state_mut().search = words.clone();
                ui.run();
                assert_eq!(named(&ui, &path).len(), 1, "{words}");
                for heading in ["Laptop lid", "Screen sharing"] {
                    assert!(ui.query_by_label(heading).is_none(), "{words}");
                }
            }
        }
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look15_moved_settings_are_saved_where_they_were() {
    let config = "[events]\nlid_close = \"overview-toggle\"\n[[workspace]]\nname = \"Web\"\n";
    let (_temp, store, mut ui) = open(config);
    choose(&mut ui, "workspaces");
    ui.get_by_role_and_label(Role::Button, "Edit Web");
    choose(&mut ui, "general");
    let name = ui
        .state()
        .text
        .setting("screencast.disable_dynamic_confirmation")
        .0;
    ui.get_by_role_and_label(Role::CheckBox, &name).click();
    ui.run();
    ui.get_by_label("Save").click();
    settle(&mut ui);
    assert_eq!(ui.state().message, "Saved.");
    let saved = |section: &str| -> Table {
        let file = store.config_dir.join(format!("sections/{section}.toml"));
        std::fs::read_to_string(file).unwrap().parse().unwrap()
    };
    let expected = |text: &str| -> Table { text.parse().unwrap() };
    assert_eq!(
        saved("screencast"),
        expected("[screencast]\ndisable_dynamic_confirmation = true")
    );
    assert_eq!(
        saved("events"),
        expected("[events]\nlid_close = \"overview-toggle\"")
    );
    assert_eq!(
        saved("workspace"),
        expected("[[workspace]]\nname = \"Web\"")
    );
}

#[test]
fn look15_unknown_sections_keep_their_own_entry() {
    let (_temp, _store, mut ui) = open_newer("");
    choose(&mut ui, "future");
    choose(&mut ui, "standalone");
}

#[test]
fn look15_texts_are_in_every_language() {
    for (language, _) in Text::languages() {
        let text = Text::new(language);
        for section in ["workspaces", "general", "workspace", "events", "screencast"] {
            let (name, description) = text.section(section);
            assert!(!name.is_empty() && !description.is_empty(), "{language}");
        }
    }
    let pt = Text::new("pt-BR");
    assert_eq!(pt.section("events").0, "Tampa do notebook");
    assert!(pt.section("general").1.contains("tampa"));
}
