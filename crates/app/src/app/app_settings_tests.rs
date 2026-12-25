//! Tests of the page with the options of this app itself (UI-016).

use std::fs;

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::tests::{close_window, closes, managed, owned, settings, settle};
use super::*;

type Window = Harness<'static, App>;

const PAGE: &str = "App settings";
const LANGUAGE_NAMES: [&str; 4] = ["System default", "English", "Português (Brasil)", "Zzz"];

/// Every file in a folder with its contents.
fn contents(dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    let mut found = Vec::new();
    for entry in fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            found.extend(contents(&path));
        } else {
            found.push((path.clone(), fs::read(path).unwrap()));
        }
    }
    found.sort();
    found
}

fn open_page(ui: &mut Window) {
    ui.get_by_label(PAGE).click();
    ui.run();
}

fn choose_language(ui: &mut Window, menu: &str, name: &str) {
    ui.get_by_role_and_label(Role::ComboBox, menu).click();
    ui.run();
    ui.get_by_role_and_label(Role::Button, name).click();
    ui.run();
}

/// Types into the number box without leaving it.
fn type_number(ui: &mut Window, number: &str) {
    ui.get_by_role(Role::SpinButton).click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(number.into()));
    ui.run();
}

/// Sets up again and returns the message.
fn set_up_again(ui: &mut Window, store: &Store) -> String {
    let app = ui.state();
    let plan = store.plan(&app.sections, &app.umbriel).unwrap();
    let ctx = ui.ctx.clone();
    ui.state_mut().take_over(&ctx, &plan);
    settle(ui);
    ui.state().message.clone()
}

/// A configuration the app does not manage yet.
fn before_setup() -> (tempfile::TempDir, Store, Window) {
    let temp = tempfile::tempdir().unwrap();
    let store = Store {
        config_dir: temp.path().join("config"),
        state_dir: temp.path().join("state"),
    };
    fs::create_dir_all(&store.config_dir).unwrap();
    fs::write(store.root(), "[layout]\ngap = 3\n").unwrap();
    let ui = open(&store);
    (temp, store, ui)
}

/// Opens the app as `main` does, in the stored language. Without one it is English, whatever the
/// language of the session that runs the tests.
fn open(store: &Store) -> Window {
    let store = store.clone();
    Harness::builder()
        .with_size([1000.0, 1400.0])
        .build_eframe(move |cc| {
            sidebar::install_icons(&cc.egui_ctx);
            let settings = settings(&store);
            let text = Text::of(settings.language.as_deref().or(Some("en-US")));
            App::new(Umbriel::default(), store, settings, false, text).unwrap()
        })
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_language_changes_at_once_and_is_remembered() {
    let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
    let before = contents(&store.config_dir);
    open_page(&mut ui);
    ui.get_by_role_and_label(Role::ComboBox, "Language").click();
    ui.run();
    for name in LANGUAGE_NAMES {
        ui.get_by_role_and_label(Role::Button, name);
    }
    ui.get_by_role_and_label(Role::Button, "Zzz").click();
    ui.step();
    let commands = &ui.output().viewport_output[&egui::ViewportId::ROOT].commands;
    let mut titled = commands.contains(&egui::ViewportCommand::Title("Zumbriel".into()));
    ui.step();
    let commands = &ui.output().viewport_output[&egui::ViewportId::ROOT].commands;
    titled |= commands.contains(&egui::ViewportCommand::Title("Zumbriel".into()));
    assert!(titled, "the title of the window did not change");
    ui.run();
    ui.get_by_label("Zave");
    ui.get_by_label("Zarrangement");
    // The options are not part of the configuration.
    assert!(!ui.state().dirty());
    assert_eq!(contents(&store.config_dir), before);

    let mut ui = open(&store);
    ui.run();
    ui.get_by_label("Zave");
    open_page(&mut ui);
    choose_language(&mut ui, "Zlanguage", "English");
    ui.get_by_label("Save");
    choose_language(&mut ui, "Language", "System default");
    assert_eq!(settings(&store).language, None);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_unsaved_changes_survive_a_change_of_language() {
    let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
    ui.state_mut().search = "language".into();
    ui.run();
    let path = ["layout", "gap"].map(str::to_owned);
    value::set(&mut ui.state_mut().loaded.owned, &path, 9.into());
    ui.run();
    choose_language(&mut ui, "Language", "Zzz");
    ui.get_by_label("Zunsaved");
    assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
    ui.get_by_label("Zave").click();
    settle(&mut ui);
    assert_eq!(store.load().unwrap().owned["layout"]["gap"], 9.into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_page_works_before_setup_and_changes_no_file_of_umbriel() {
    let (_temp, store, mut ui) = before_setup();
    let before = contents(&store.config_dir);
    open_page(&mut ui);
    ui.get_by_role_and_label(Role::CheckBox, "Live preview")
        .click();
    ui.run();
    ui.get_by_role_and_label(Role::CheckBox, "Keep all").click();
    ui.run();
    choose_language(&mut ui, "Language", "Zzz");
    let stored = settings(&store);
    assert!(!stored.live_preview);
    assert_eq!(stored.backups_to_keep, Some(10));
    assert_eq!(stored.language.as_deref(), Some("zxx"));
    assert_eq!(store.status().unwrap(), Status::Foreign);
    assert_eq!(contents(&store.config_dir), before);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_search_finds_the_options() {
    let (_temp, _store, mut ui) = before_setup();
    for (search, found) in [
        ("backups keep", "Keep all"),
        ("live preview", "Live preview"),
    ] {
        ui.state_mut().search = search.into();
        ui.run();
        ui.get_by_role_and_label(Role::CheckBox, found);
        assert!(ui.query_by_label("Nothing to show.").is_none());
    }
    ui.state_mut().search = "nonsense".into();
    ui.run();
    ui.get_by_label("Nothing to show.");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_number_of_backups_applies_after_setup_and_restore() {
    let (_temp, store, mut ui) = managed("# original\n[layout]\ngap = 3\n");
    for _ in 0..3 {
        assert!(set_up_again(&mut ui, &store).starts_with("Done."));
    }
    let made = store.backups().unwrap();
    assert_eq!(made.len(), 4);
    open_page(&mut ui);
    ui.get_by_role_and_label(Role::CheckBox, "Keep all").click();
    ui.run();
    type_number(&mut ui, "2");
    ui.key_press(egui::Key::Enter);
    ui.run();
    assert_eq!(settings(&store).backups_to_keep, Some(2));
    // Lowering the number deletes nothing by itself.
    assert_eq!(store.backups().unwrap(), made);

    set_up_again(&mut ui, &store);
    let left = store.backups().unwrap();
    assert_eq!(left.len(), 3);
    assert_eq!(left.last(), made.last());
    assert_eq!(left[1], made[0]);

    // Restoring one that is deleted right afterwards still restores it.
    ui.state_mut().restoring = Some(left[1].clone());
    ui.state_mut().settings.backups_to_keep = Some(1);
    ui.run();
    ui.get_by_label("Back up and restore").click();
    settle(&mut ui);
    assert!(ui.state().message.starts_with("The backup is restored."));
    let left = store.backups().unwrap();
    assert_eq!(left.len(), 2);
    assert_eq!(left.last(), made.last());
    let original = fs::read_to_string(left[1].path.join("config.toml")).unwrap();
    assert!(original.starts_with("# original"));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_failed_restore_deletes_no_backup() {
    let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
    set_up_again(&mut ui, &store);
    let made = store.backups().unwrap();
    // A folder where the backup has a file makes restoring fail.
    let chosen = made[0].clone();
    fs::write(chosen.path.join("blocked"), "").unwrap();
    fs::create_dir(store.config_dir.join("blocked")).unwrap();
    ui.state_mut().settings.backups_to_keep = Some(1);
    ui.state_mut().restoring = Some(chosen.clone());
    ui.run();
    ui.get_by_label("Back up and restore").click();
    settle(&mut ui);
    assert!(ui.state().message.starts_with("Could not restore"));
    assert!(store.backups().unwrap().contains(&chosen));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_a_number_still_being_typed_is_stored_on_closing() {
    let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
    open_page(&mut ui);
    ui.get_by_role_and_label(Role::CheckBox, "Keep all").click();
    ui.run();
    type_number(&mut ui, "4");
    assert_eq!(settings(&store).backups_to_keep, Some(10));
    assert!(close_window(&mut ui) || closes(&mut ui));
    assert_eq!(settings(&store).backups_to_keep, Some(4));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_an_option_that_cannot_be_stored_says_so() {
    let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
    // A file where the folder should be.
    fs::write(store.state_dir.with_file_name("app"), "").unwrap();
    open_page(&mut ui);
    ui.get_by_role_and_label(Role::CheckBox, "Live preview")
        .click();
    ui.run();
    ui.get_by_label_contains("could not be stored for the next start");
    assert!(!ui.state().settings.live_preview);
}
