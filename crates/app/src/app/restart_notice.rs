//! Tests that the window says which saved settings wait for a restart of Umbriel (UI-001).

use std::fs;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::tests::{close_window, managed, settle};
use super::*;

type Window = Harness<'static, App>;

const XWAYLAND: [&str; 2] = ["general", "xwayland"];
const ONE: &str = "This setting takes effect after you restart Umbriel:";

fn change(ui: &mut Window, path: &[&str], new: Option<Value>) {
    let path: Vec<String> = path.iter().map(|key| (*key).to_owned()).collect();
    let owned = &mut ui.state_mut().loaded.owned;
    match new {
        Some(new) => value::set(owned, &path, new),
        None => value::unset(owned, &path),
    }
    ui.run();
}

/// Saves and returns the message.
fn save(ui: &mut Window) -> String {
    ui.get_by_label("Save").click();
    settle(ui);
    let message = ui.state().message.clone();
    ui.get_by_label(&message);
    message
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look04_saving_names_the_settings_that_wait() {
    let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
    ui.get_by_label("General").click();
    ui.run();
    ui.get_by_label("Run apps made for X11. Needs a restart of Umbriel.");
    ui.get_by_label("Support older apps").click();
    ui.run();
    let one = format!("Saved.\n{ONE}\n• Support older apps");
    assert_eq!(save(&mut ui), one);

    // It still waits after something else was saved, and more can join it.
    change(&mut ui, &["layout", "gap"], Some(9.into()));
    assert_eq!(save(&mut ui), one);
    let cards = vec!["0000:03:00.0"].into();
    change(&mut ui, &["drm", "ignored_pci_addresses"], Some(cards));
    let both = "Saved.\nThese settings take effect after you restart Umbriel:\n\
                • Support older apps\n• Graphics cards to ignore, by address";
    assert_eq!(save(&mut ui), both);

    // Once back to what Umbriel started with, nothing waits. The default counts as that.
    change(&mut ui, &XWAYLAND, Some(true.into()));
    change(&mut ui, &["drm", "ignored_pci_addresses"], None);
    assert_eq!(save(&mut ui), "Saved.");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look04_settings_that_apply_at_once_are_not_named() {
    let (_temp, _store, mut ui) = managed("[general]\nxwayland = false\n");
    change(
        &mut ui,
        &["general", "focus_on_activate"],
        Some(true.into()),
    );
    assert_eq!(save(&mut ui), "Saved.");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look04_save_and_close_names_them_in_the_question() {
    let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
    change(&mut ui, &["layout", "gap"], Some(9.into()));
    assert!(!close_window(&mut ui));
    assert!(ui.query_by_label_contains(ONE).is_none());
    ui.get_by_label("Stay").click();
    ui.run();

    change(&mut ui, &XWAYLAND, Some(false.into()));
    assert!(!close_window(&mut ui));
    ui.get_by_label(&format!("{ONE}\n• Support older apps"));
    ui.get_by_label("Save and close").click();
    settle(&mut ui);
    let saved = store.load().unwrap().owned;
    assert_eq!(saved["general"]["xwayland"], false.into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look04_values_of_another_file_count() {
    let other = tempfile::tempdir().unwrap();
    let file = other.path().join("other.toml");
    fs::write(&file, "[general]\nxwayland = false\n").unwrap();
    let (_temp, _store, mut ui) = managed(&format!("[include]\nfiles = [{file:?}]\n"));

    // The same value as in the other file changes nothing.
    change(&mut ui, &XWAYLAND, Some(false.into()));
    assert!(!close_window(&mut ui));
    assert!(ui.query_by_label_contains(ONE).is_none());
    ui.get_by_label("Stay").click();
    ui.run();
    assert_eq!(save(&mut ui), "Saved.");

    change(&mut ui, &XWAYLAND, Some(true.into()));
    assert!(save(&mut ui).contains("Support older apps"));
    // Without a value of its own, the other file's applies again.
    change(&mut ui, &XWAYLAND, None);
    assert_eq!(save(&mut ui), "Saved.");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look04_undoing_monitor_changes_updates_the_list() {
    let (_temp, _store, mut ui) = managed("[output.DP-1]\nscale = 1.0\n");
    change(&mut ui, &XWAYLAND, Some(false.into()));
    change(&mut ui, &["output", "DP-1", "scale"], Some(2.0.into()));
    ui.get_by_label("Save").click();
    settle(&mut ui);
    assert!(ui.state().message.contains("Support older apps"));
    ui.get_by_label("Undo").click();
    ui.run();
    ui.get_by_label("Undone. Your previous settings are back.");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look04_restoring_a_backup_and_setting_up_again_name_them() {
    let (_temp, store, mut ui) = managed("[general]\nxwayland = false\n");
    // An outside edit, taken over by setting up again.
    let general = store.config_dir.join("sections/general.toml");
    fs::write(&general, "[general]\nxwayland = true\n").unwrap();
    let app = ui.state();
    let plan = store.plan(&app.sections, &app.umbriel).unwrap();
    let ctx = ui.ctx.clone();
    ui.state_mut().take_over(&ctx, &plan);
    ui.run();
    let waiting = format!("{ONE}\n• Support older apps");
    assert!(ui.state().message.starts_with("Done."));
    assert!(ui.state().message.ends_with(&waiting));

    // The newest backup has the outside edit, the oldest the values from the start.
    for (newest, waits) in [(true, true), (false, false)] {
        let backups = store.backups().unwrap();
        let backup = if newest {
            backups.first()
        } else {
            backups.last()
        };
        ui.get_by_label("Backups").click();
        ui.run();
        ui.state_mut().restoring = backup.cloned();
        ui.run();
        ui.get_by_label("Back up and restore").click();
        settle(&mut ui);
        let message = &ui.state().message;
        assert!(message.starts_with("The backup is restored."), "{message}");
        assert_eq!(message.ends_with(&waiting), waits, "{message}");
    }
}
