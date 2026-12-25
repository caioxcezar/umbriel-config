use std::fs;
use std::path::Path;

use umbriel_config_core::store::{Status, Store};
use umbriel_config_core::umbriel::{Diagnostic, Umbriel, Validator};
use umbriel_config_core::{Error, Result, Value, merge, value};

struct Accept;
impl Validator for Accept {
    fn validate(&self, _: &Path) -> Result<Vec<Diagnostic>> {
        Ok(Vec::new())
    }
}

struct Reject;
impl Validator for Reject {
    fn validate(&self, _: &Path) -> Result<Vec<Diagnostic>> {
        Ok(vec![Diagnostic {
            severity: "error".into(),
            message: "no".into(),
            file: None,
            line: None,
        }])
    }
}

fn sections() -> Vec<String> {
    [
        "appearance",
        "drm",
        "effects",
        "general",
        "input",
        "keybinds",
        "layout",
        "output",
        "window_rule",
    ]
    .map(str::to_owned)
    .to_vec()
}

fn path(dotted: &str) -> Vec<String> {
    dotted.split('.').map(str::to_owned).collect()
}

fn setup(files: &[(&str, &str)]) -> (tempfile::TempDir, Store) {
    let temp = tempfile::tempdir().unwrap();
    let store = Store {
        config_dir: temp.path().join("config"),
        state_dir: temp.path().join("state"),
    };
    for (name, text) in files {
        let file = store.config_dir.join(name);
        fs::create_dir_all(file.parent().unwrap()).unwrap();
        fs::write(file, text).unwrap();
    }
    (temp, store)
}

const SPLIT: &[(&str, &str)] = &[
    (
        "config.toml",
        "# my notes\n[include]\nfiles = [\"look.toml\", \"keys.toml\"]\n[layout]\nmode = \"dwindle\"\n[[window_rule]]\nblur = false\n",
    ),
    (
        "look.toml",
        "[layout]\nmode = \"master\"\ngap = 4\n[[window_rule]]\nmatch.app_id = \"^a$\"\nopacity = 0.5\n[effects.preset.glass]\nkind = \"backdrop\"\nshader = \"glass.glsl\"\n",
    ),
    (
        "keys.toml",
        "[keybinds]\n\"Mod+Q\" = { action = \"window-close\", repeat = false }\n\"Mod+1\" = \"workspace-switch 1\"\n",
    ),
    ("glass.glsl", "void main() {}"),
];

#[test]
fn takeover_backs_up_everything_and_keeps_effective_values() {
    let (_temp, store) = setup(SPLIT);
    assert_eq!(store.status().unwrap(), Status::Foreign);
    let before = merge::load(&store.root()).unwrap().effective;

    let plan = store.plan(&sections(), &Accept).unwrap();
    assert!(plan.changes.is_empty());
    assert!(
        !store.state_dir.join("backups").exists(),
        "planning writes no backup"
    );
    let backup = store.take_over(&plan).unwrap().unwrap();

    for (name, text) in SPLIT {
        assert_eq!(&fs::read_to_string(backup.join(name)).unwrap(), text);
    }
    assert_eq!(merge::load(&store.root()).unwrap().effective, before);
    assert_eq!(store.status().unwrap(), Status::Managed);
}

#[test]
fn takeover_leaves_a_known_structure() {
    let (_temp, store) = setup(SPLIT);
    store
        .take_over(&store.plan(&sections(), &Accept).unwrap())
        .unwrap();

    let mut names: Vec<_> = fs::read_dir(&store.config_dir)
        .unwrap()
        .map(|e| e.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    // Included TOML is absorbed. Files the app does not understand stay.
    assert_eq!(names, ["config.toml", "glass.glsl", "sections"]);
    assert!(
        store.config_dir.join("sections/input.toml").exists(),
        "unused sections exist too"
    );
}

#[test]
fn merge_follows_umbriel() {
    let (_temp, store) = setup(SPLIT);
    let table = merge::load(&store.root()).unwrap().effective;
    assert_eq!(
        value::get(&table, &path("layout.mode")).unwrap().as_str(),
        Some("dwindle")
    );
    assert_eq!(
        value::get(&table, &path("layout.gap"))
            .unwrap()
            .as_integer(),
        Some(4)
    );
    assert_eq!(table["window_rule"].as_array().unwrap().len(), 2);
    let shader = value::get(&table, &path("effects.preset.glass.shader")).unwrap();
    assert_eq!(
        shader.as_str(),
        store.config_dir.join("glass.glsl").to_str()
    );
}

#[test]
fn external_includes_stay_external() {
    let (temp, store) = setup(&[
        (
            "config.toml",
            "[include]\nfiles = [\"../shared.toml\"]\n[include.optional]\nfiles = [\"theme.toml\", \"later.toml\"]\n[layout]\ngap = 9\n",
        ),
        ("theme.toml", "[layout]\ngap = 1\nmode = \"master\"\n"),
    ]);
    fs::write(
        temp.path().join("shared.toml"),
        "[general]\nxwayland = false\n",
    )
    .unwrap();

    let plan = store.plan(&sections(), &Accept).unwrap();
    assert!(plan.changes.is_empty());
    store.take_over(&plan).unwrap();

    assert!(store.config_dir.join("theme.toml").exists());
    let after = merge::load(&store.root()).unwrap();
    assert_eq!(after.external.len(), 3);
    assert!(value::get(&after.owned, &path("layout.mode")).is_none());
    assert_eq!(
        value::get(&after.effective, &path("layout.mode"))
            .unwrap()
            .as_str(),
        Some("master")
    );
    assert_eq!(
        value::get(&after.effective, &path("layout.gap"))
            .unwrap()
            .as_integer(),
        Some(9)
    );
}

#[test]
fn plan_reports_values_an_external_file_used_to_win() {
    let (_temp, store) = setup(&[
        (
            "config.toml",
            "[include]\nfiles = [\"mine.toml\"]\n[include.optional]\nfiles = [\"theme.toml\"]\n",
        ),
        ("mine.toml", "[layout]\ngap = 9\n"),
        ("theme.toml", "[layout]\ngap = 1\n"),
    ]);
    assert_eq!(
        store.plan(&sections(), &Accept).unwrap().changes,
        ["layout"]
    );
}

#[test]
fn drm_goes_in_the_main_file() {
    let (_temp, store) = setup(&[(
        "config.toml",
        "[drm]\nignored_pci_addresses = [\"0000:01:00.0\"]\n",
    )]);
    let plan = store.plan(&sections(), &Accept).unwrap();
    assert!(plan.files["config.toml"].contains("[drm]"));
}

#[test]
fn unknown_keys_are_not_lost() {
    let (_temp, store) = setup(&[("config.toml", "[from_the_future]\na = 1\n")]);
    let plan = store.plan(&sections(), &Accept).unwrap();
    assert!(plan.files["sections/unrecognized.toml"].contains("from_the_future"));
}

#[test]
fn rejected_takeover_and_save_change_nothing() {
    let (_temp, store) = setup(SPLIT);
    assert!(matches!(
        store.plan(&sections(), &Reject),
        Err(Error::Rejected(_))
    ));
    assert_eq!(fs::read_to_string(store.root()).unwrap(), SPLIT[0].1);

    store
        .take_over(&store.plan(&sections(), &Accept).unwrap())
        .unwrap();
    let mut loaded = store.load().unwrap();
    value::set(&mut loaded.owned, &path("layout.gap"), Value::Integer(20));
    let result = store.save(
        &loaded.owned,
        &loaded.external,
        &loaded.effect_includes,
        &sections(),
        &Reject,
    );
    assert!(matches!(result, Err(Error::Rejected(_))));
    assert_eq!(store.status().unwrap(), Status::Managed);
    let gap = value::get(&store.load().unwrap().owned, &path("layout.gap"))
        .unwrap()
        .as_integer();
    assert_eq!(gap, Some(4));
}

/// Warns about every `gap` above 10, naming the value.
struct WarnAboutGap;
impl Validator for WarnAboutGap {
    fn validate(&self, root: &Path) -> Result<Vec<Diagnostic>> {
        let table = merge::load(root)?.effective;
        let gap = value::get(&table, &path("layout.gap")).and_then(Value::as_integer);
        Ok(gap
            .filter(|gap| *gap > 10)
            .map(|gap| Diagnostic {
                severity: "warning".into(),
                message: format!("bad gap {gap}"),
                file: None,
                line: None,
            })
            .into_iter()
            .collect())
    }
}

#[test]
fn save_refuses_new_warnings_but_allows_old_ones() {
    let (_temp, store) = setup(&[("config.toml", "[layout]\ngap = 11\n")]);
    store
        .take_over(&store.plan(&sections(), &WarnAboutGap).unwrap())
        .unwrap();
    let mut loaded = store.load().unwrap();

    value::set(
        &mut loaded.owned,
        &path("layout.mode"),
        Value::String("master".into()),
    );
    store
        .save(
            &loaded.owned,
            &loaded.external,
            &loaded.effect_includes,
            &sections(),
            &WarnAboutGap,
        )
        .unwrap();

    value::set(&mut loaded.owned, &path("layout.gap"), Value::Integer(12));
    let result = store.save(
        &loaded.owned,
        &loaded.external,
        &loaded.effect_includes,
        &sections(),
        &WarnAboutGap,
    );
    assert!(matches!(result, Err(Error::Rejected(_))));
}

#[test]
fn save_refuses_to_overwrite_outside_edits() {
    let (_temp, store) = setup(SPLIT);
    store
        .take_over(&store.plan(&sections(), &Accept).unwrap())
        .unwrap();
    let loaded = store.load().unwrap();
    fs::write(
        store.config_dir.join("sections/layout.toml"),
        "[layout]\ngap = 7\n",
    )
    .unwrap();

    let drifted = vec!["sections/layout.toml".to_owned()];
    assert_eq!(store.status().unwrap(), Status::Drifted(drifted));
    let result = store.save(
        &loaded.owned,
        &loaded.external,
        &loaded.effect_includes,
        &sections(),
        &Accept,
    );
    assert!(matches!(result, Err(Error::Drifted(_))));

    // Taking over again adopts the edit, with a second backup.
    store
        .take_over(&store.plan(&sections(), &Accept).unwrap())
        .unwrap();
    assert_eq!(store.status().unwrap(), Status::Managed);
    assert_eq!(store.backups().unwrap().len(), 2);
    let gap = value::get(&store.load().unwrap().owned, &path("layout.gap"))
        .unwrap()
        .as_integer();
    assert_eq!(gap, Some(7));
}

#[test]
fn takeover_stops_if_the_config_changed_after_planning() {
    let (_temp, store) = setup(SPLIT);
    let plan = store.plan(&sections(), &Accept).unwrap();
    fs::write(store.config_dir.join("keys.toml"), "[keybinds]\n").unwrap();
    assert!(store.take_over(&plan).is_err());
    assert_eq!(store.status().unwrap(), Status::Foreign);
}

#[test]
fn restore_brings_the_original_files_back() {
    let (_temp, store) = setup(SPLIT);
    let backup = store
        .take_over(&store.plan(&sections(), &Accept).unwrap())
        .unwrap()
        .unwrap();
    store.restore(&backup).unwrap();
    for (name, text) in SPLIT {
        assert_eq!(
            &fs::read_to_string(store.config_dir.join(name)).unwrap(),
            text
        );
    }
    assert!(!store.config_dir.join("sections").exists());
    assert_eq!(store.status().unwrap(), Status::Foreign);
}

#[test]
fn linked_config_is_replaced_without_touching_its_target() {
    let (temp, store) = setup(&[]);
    fs::create_dir_all(&store.config_dir).unwrap();
    let dotfile = temp.path().join("dotfile.toml");
    fs::write(&dotfile, "[layout]\ngap = 3\n").unwrap();
    std::os::unix::fs::symlink(&dotfile, store.root()).unwrap();

    let backup = store
        .take_over(&store.plan(&sections(), &Accept).unwrap())
        .unwrap()
        .unwrap();
    assert_eq!(fs::read_to_string(&dotfile).unwrap(), "[layout]\ngap = 3\n");
    assert_eq!(
        fs::read_to_string(backup.join("config.toml")).unwrap(),
        "[layout]\ngap = 3\n"
    );
}

#[test]
fn unset_keeps_an_empty_keybinds_table() {
    let mut table = "[keybinds]\nA = \"x\"\n[layout]\ngap = 1\n"
        .parse()
        .unwrap();
    value::unset(&mut table, &path("keybinds.A"));
    value::unset(&mut table, &path("layout.gap"));
    assert!(table.contains_key("keybinds"));
    assert!(!table.contains_key("layout"));
}

#[test]
fn dotted_quotes_special_keys() {
    let key = ["output", "HDMI.1", "scale"].map(str::to_owned);
    assert_eq!(value::dotted(&key), "output.\"HDMI.1\".scale");
}

/// Needs Umbriel installed: `cargo test -- --ignored`.
#[test]
#[ignore = "needs the umbriel binary"]
fn real_umbriel_accepts_its_packaged_config_after_takeover() {
    let (_temp, store) = setup(&[]);
    let umbriel = Umbriel::default();
    let sections = umbriel.schema().unwrap().sections();
    let plan = store.plan(&sections, &umbriel).unwrap();
    assert!(plan.changes.is_empty());
    assert!(plan.warnings.is_empty(), "{:?}", plan.warnings);
    store.take_over(&plan).unwrap();
    assert!(umbriel.validate(&store.root()).unwrap().is_empty());
}

#[test]
fn safe03_undo_restores_the_files_from_before_a_save() {
    let (_temp, store) = setup(SPLIT);
    store
        .take_over(&store.plan(&sections(), &Accept).unwrap())
        .unwrap();
    let mut loaded = store.load().unwrap();
    let before = loaded.owned.clone();
    let layout = store.config_dir.join("sections/layout.toml");
    let text = fs::read_to_string(&layout).unwrap();
    value::set(&mut loaded.owned, &path("layout.gap"), Value::Integer(20));
    // A newer Umbriel may have sections that the previous files did not cover.
    let mut newer = sections();
    newer.push("new_section".into());
    let saved = store
        .save(
            &loaded.owned,
            &loaded.external,
            &loaded.effect_includes,
            &newer,
            &Accept,
        )
        .unwrap();
    let added = store.config_dir.join("sections/new_section.toml");
    assert!(added.exists());
    assert_ne!(fs::read_to_string(&layout).unwrap(), text);

    store.undo(&saved.previous).unwrap();
    assert_eq!(store.status().unwrap(), Status::Managed);
    assert_eq!(store.load().unwrap().owned, before);
    assert_eq!(fs::read_to_string(&layout).unwrap(), text);
    assert!(!added.exists());
}

#[test]
fn safe03_undo_refuses_to_overwrite_outside_edits() {
    let (_temp, store) = setup(SPLIT);
    store
        .take_over(&store.plan(&sections(), &Accept).unwrap())
        .unwrap();
    let loaded = store.load().unwrap();
    let saved = store
        .save(
            &loaded.owned,
            &loaded.external,
            &loaded.effect_includes,
            &sections(),
            &Accept,
        )
        .unwrap();
    let edited = store.config_dir.join("sections/layout.toml");
    fs::write(&edited, "[layout]\ngap = 7\n").unwrap();
    let result = store.undo(&saved.previous);
    assert!(matches!(result, Err(Error::Drifted(_))));
    assert_eq!(fs::read_to_string(&edited).unwrap(), "[layout]\ngap = 7\n");
}

fn take_over(store: &Store) -> std::path::PathBuf {
    let plan = store.plan(&sections(), &Accept).unwrap();
    store.take_over(&plan).unwrap().unwrap()
}

/// Every file in a folder with its contents.
fn contents(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, Vec<u8>> {
    let mut found = std::collections::BTreeMap::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                let name = path.strip_prefix(dir).unwrap().to_owned();
                found.insert(name, fs::read(&path).unwrap());
            }
        }
    }
    found
}

#[test]
fn safe04_backups_are_listed_by_date_newest_first() {
    let (_temp, store) = setup(&[]);
    assert!(store.backups().unwrap().is_empty());
    let backups = store.state_dir.join("backups");
    let newest_first = [
        "2026-12-23_10-00-00-10",
        "2026-12-23_10-00-00-2",
        "2026-12-23_10-00-00",
        "2026-12-23_09-59-59",
        "2025-12-31_23-00-00",
    ];
    let others = ["mine", "2027-01-01_00-00-00.partial", "2027-13-01_00-00-00"];
    for name in newest_first.iter().rev().chain(&others) {
        fs::create_dir_all(backups.join(name)).unwrap();
    }
    fs::write(backups.join("2027-01-01_00-00-00"), "a file").unwrap();

    let found = store.backups().unwrap();
    let names: Vec<_> = found.iter().map(|b| b.path.file_name().unwrap()).collect();
    assert_eq!(names, newest_first);
    assert_eq!(found[3].created.to_string(), "2026-12-23T09:59:59");
}

#[test]
fn safe04_restore_backs_up_the_current_state_and_can_be_reversed() {
    let (_temp, store) = setup(SPLIT);
    let before = contents(&store.config_dir);
    let original = take_over(&store);
    let managed = contents(&store.config_dir);

    let replaced = store.restore(&original).unwrap().unwrap();
    assert_eq!(contents(&store.config_dir), before);
    assert_eq!(contents(&replaced), managed);

    // Back to the generated files, and to the original ones again.
    store.restore(&replaced).unwrap();
    assert_eq!(store.status().unwrap(), Status::Foreign);
    for (name, text) in &managed {
        assert_eq!(&fs::read(store.config_dir.join(name)).unwrap(), text);
    }
    store.restore(&original).unwrap();
    assert_eq!(contents(&store.config_dir), before);

    take_over(&store);
    assert_eq!(store.status().unwrap(), Status::Managed);
}

#[test]
fn safe04_restore_brings_back_a_folder_without_a_configuration() {
    // Setup then starts from the packaged configuration, which tests cannot rely on.
    let (_temp, store) = setup(&[("notes.txt", "mine")]);
    let before = contents(&store.config_dir);
    let backup = store.state_dir.join("backups/2026-12-23_10-00-00");
    fs::create_dir_all(&backup).unwrap();
    fs::write(backup.join("notes.txt"), "mine").unwrap();
    fs::write(store.root(), "[layout]\ngap = 3\n").unwrap();
    take_over(&store);

    store.restore(&backup).unwrap();
    assert_eq!(contents(&store.config_dir), before);
    assert_eq!(store.status().unwrap(), Status::Missing);
}

#[test]
fn safe04_failed_restore_puts_the_current_state_back() {
    let (_temp, store) = setup(SPLIT);
    let backup = take_over(&store);
    // A folder in the place of a file cannot be replaced by it. `config.toml` is written last.
    let blocked = store.config_dir.join("look.toml");
    fs::create_dir(&blocked).unwrap();
    fs::write(store.config_dir.join("glass.glsl"), "changed").unwrap();

    assert!(matches!(store.restore(&backup), Err(Error::Io(..))));
    assert_eq!(store.status().unwrap(), Status::Managed);
    let shader = fs::read_to_string(store.config_dir.join("glass.glsl")).unwrap();
    assert_eq!(shader, "changed");

    fs::remove_dir(&blocked).unwrap();
    store.restore(&backup).unwrap();
    assert_eq!(fs::read_to_string(store.root()).unwrap(), SPLIT[0].1);
}

#[test]
fn safe04_restore_refuses_what_is_not_a_backup() {
    let (temp, store) = setup(SPLIT);
    let gone = store.state_dir.join("backups/2026-12-23_10-00-00");
    for folder in [temp.path(), gone.as_path()] {
        assert!(matches!(store.restore(folder), Err(Error::NotABackup(_))));
    }
    assert!(store.backups().unwrap().is_empty());
}

/// Everything in a folder, with links as links, so that nothing added or replaced goes unnoticed.
fn tree(dir: &Path) -> std::collections::BTreeMap<std::path::PathBuf, String> {
    let mut found = std::collections::BTreeMap::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let path = entry.path();
            let kind = entry.file_type().unwrap();
            let what = if kind.is_symlink() {
                format!("link to {}", fs::read_link(&path).unwrap().display())
            } else if kind.is_dir() {
                folders.push(path.clone());
                "folder".into()
            } else {
                format!("file: {}", fs::read_to_string(&path).unwrap())
            };
            found.insert(path.strip_prefix(dir).unwrap().to_owned(), what);
        }
    }
    found
}

const LINKABLE: &[(&str, &str)] = &[
    ("config.toml", "[layout]\ngap = 3\n"),
    ("shaders/a.glsl", "old"),
];

/// Moves a folder of the configuration out of it and links it back.
fn move_out(temp: &Path, store: &Store, name: &str) -> std::path::PathBuf {
    let outside = temp.join("dotfiles").join(name);
    fs::create_dir_all(outside.parent().unwrap()).unwrap();
    let inside = store.config_dir.join(name);
    fs::rename(&inside, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, &inside).unwrap();
    outside
}

#[test]
fn safe04_restore_replaces_a_linked_folder_without_touching_its_target() {
    let (temp, store) = setup(LINKABLE);
    let before = tree(&store.config_dir);
    let original = take_over(&store);
    let outside = move_out(temp.path(), &store, "shaders");
    fs::write(outside.join("a.glsl"), "new").unwrap();

    let replaced = store.restore(&original).unwrap().unwrap();
    assert_eq!(tree(&store.config_dir), before);
    assert_eq!(fs::read_to_string(outside.join("a.glsl")).unwrap(), "new");

    // The other way round, the link takes the place of the folder.
    let last = store.restore(&replaced).unwrap().unwrap();
    assert_eq!(
        fs::read_link(store.config_dir.join("shaders")).unwrap(),
        outside
    );
    assert_eq!(fs::read_to_string(outside.join("a.glsl")).unwrap(), "new");
    assert_eq!(tree(&last), before);
}

#[test]
fn safe04_restore_brings_back_the_target_of_a_linked_folder() {
    let (temp, store) = setup(LINKABLE);
    let first = move_out(temp.path(), &store, "shaders");
    let original = take_over(&store);
    let second = temp.path().join("second");
    fs::create_dir(&second).unwrap();
    let link = store.config_dir.join("shaders");
    fs::remove_file(&link).unwrap();
    std::os::unix::fs::symlink(&second, &link).unwrap();

    store.restore(&original).unwrap();
    assert_eq!(fs::read_link(&link).unwrap(), first);
    assert_eq!(fs::read_dir(&second).unwrap().count(), 0);
}

#[test]
fn safe04_restore_does_not_delete_through_a_linked_folder() {
    let (temp, store) = setup(LINKABLE);
    let before = tree(&store.config_dir);
    let original = take_over(&store);
    let outside = move_out(temp.path(), &store, "sections");
    let generated = tree(&outside);

    store.restore(&original).unwrap();
    assert_eq!(tree(&store.config_dir), before);
    assert_eq!(tree(&outside), generated);
}

#[test]
fn safe04_failed_restore_leaves_nothing_behind() {
    let (temp, store) = setup(&[
        (
            "config.toml",
            "[include.optional]\nfiles = [\"extra.toml\"]\n",
        ),
        ("extra.toml", "[input]\nprobe = 1\n"),
        ("gone/deep/note.txt", "mine"),
        ("links/a", "old"),
        ("shaders/a.glsl", "old"),
        ("zz/x", "file"),
    ]);
    let elsewhere = temp.path().join("elsewhere");
    fs::create_dir(&elsewhere).unwrap();
    let was_link = store.config_dir.join("was_link");
    std::os::unix::fs::symlink(&elsewhere, &was_link).unwrap();
    let backup = take_over(&store);

    fs::remove_file(store.config_dir.join("extra.toml")).unwrap();
    fs::remove_dir_all(store.config_dir.join("gone")).unwrap();
    let outside = move_out(temp.path(), &store, "shaders");
    fs::write(outside.join("a.glsl"), "new").unwrap();
    // A link to a file, which a backup holds by content.
    let linked = store.config_dir.join("links/a");
    fs::remove_file(&linked).unwrap();
    std::os::unix::fs::symlink("../shaders/a.glsl", &linked).unwrap();
    fs::remove_file(&was_link).unwrap();
    fs::create_dir(&was_link).unwrap();
    fs::write(was_link.join("mine"), "real").unwrap();
    // Copied after everything above, and a file cannot replace a folder.
    let blocked = store.config_dir.join("zz/x");
    fs::remove_file(&blocked).unwrap();
    fs::create_dir(&blocked).unwrap();
    let before = tree(&store.config_dir);
    let effective = store.load().unwrap().effective;

    assert!(matches!(store.restore(&backup), Err(Error::Io(..))));
    assert_eq!(tree(&store.config_dir), before);
    assert_eq!(fs::read_to_string(outside.join("a.glsl")).unwrap(), "new");
    assert_eq!(fs::read_dir(&elsewhere).unwrap().count(), 0);
    assert_eq!(store.status().unwrap(), Status::Managed);
    assert_eq!(store.load().unwrap().effective, effective);

    fs::remove_dir(&blocked).unwrap();
    store.restore(&backup).unwrap();
    assert_eq!(tree(&store.config_dir), tree(&backup));
}

#[test]
fn safe04_restore_that_fails_at_the_very_end_is_reversed() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, store) = setup(SPLIT);
    let backup = take_over(&store);
    let before = tree(&store.config_dir);
    // The record of generated files cannot be removed. That is the last step.
    let allow = |mode| fs::set_permissions(&store.state_dir, fs::Permissions::from_mode(mode));
    allow(0o555).unwrap();
    let result = store.restore(&backup);
    allow(0o755).unwrap();

    assert!(matches!(result, Err(Error::Io(..))));
    assert_eq!(tree(&store.config_dir), before);
    assert_eq!(store.status().unwrap(), Status::Managed);
}

#[test]
fn safe04_failed_restore_does_not_leave_a_new_folder() {
    use std::os::unix::fs::PermissionsExt;
    let (_temp, store) = setup(SPLIT);
    let backup = take_over(&store);
    fs::remove_dir_all(&store.config_dir).unwrap();
    let unreadable = backup.join("look.toml");
    fs::set_permissions(&unreadable, fs::Permissions::from_mode(0o000)).unwrap();

    assert!(matches!(store.restore(&backup), Err(Error::Io(..))));
    assert!(!store.config_dir.exists());
}

#[test]
fn safe05_previews_are_recorded_in_state_folder_and_removed_when_empty() {
    use std::collections::BTreeSet;

    let (_temp, store) = setup(SPLIT);
    let record = store.state_dir.join("previews.json");
    assert!(!record.exists());
    assert!(store.previews().unwrap().is_empty());

    let paths: BTreeSet<Vec<String>> = [
        vec!["layout".into(), "gap".into()],
        vec!["input".into(), "mouse".into(), "scroll_factor".into()],
    ]
    .into();
    store.save_previews(&paths).unwrap();
    assert!(record.exists());
    assert_eq!(store.previews().unwrap(), paths);

    store.save_previews(&BTreeSet::new()).unwrap();
    assert!(!record.exists());
    assert!(store.previews().unwrap().is_empty());
    // Clearing again when nothing is recorded is a no-op.
    store.save_previews(&BTreeSet::new()).unwrap();
}

#[test]
fn safe05_corrupt_previews_file_returns_parse_error() {
    let (_temp, store) = setup(SPLIT);
    fs::create_dir_all(&store.state_dir).unwrap();
    fs::write(store.state_dir.join("previews.json"), "not json").unwrap();
    assert!(matches!(store.previews(), Err(Error::Parse(..))));
}

#[test]
fn look01_bundled_effect_includes_live_in_sections_effects_toml() {
    use umbriel_config_core::effects;

    let (temp, store) = setup(&[("config.toml", "[appearance]\nprefer_no_csd = false\n")]);
    let bundled_dir = temp.path().join("bundled/border/pulse");
    fs::create_dir_all(&bundled_dir).unwrap();
    fs::write(
        bundled_dir.join("effect.toml"),
        "[effects.preset.pulse]\nkind = \"border\"\nshader = \"shader.glsl\"\nspeed = 1.0\n",
    )
    .unwrap();
    fs::write(bundled_dir.join("shader.glsl"), "// pulse").unwrap();

    let bundled = effects::discover_in(&temp.path().join("bundled"));
    assert_eq!(bundled.len(), 1);
    let pulse = &bundled[0];

    let mut secs = sections();
    secs.push("effects".into());
    store
        .take_over(&store.plan(&secs, &Accept).unwrap())
        .unwrap();

    let mut loaded = store.load().unwrap();
    effects::include_bundled(
        &loaded.owned,
        &mut loaded.effect_includes,
        &loaded.external,
        &loaded.external_entries,
        pulse,
    );
    value::set(
        &mut loaded.owned,
        &path("effects.border"),
        Value::String("pulse".into()),
    );
    store
        .save(
            &loaded.owned,
            &loaded.external,
            &loaded.effect_includes,
            &secs,
            &Accept,
        )
        .unwrap();

    let effects_toml = fs::read_to_string(store.config_dir.join("sections/effects.toml")).unwrap();
    assert!(effects_toml.contains("[include]"));
    assert!(effects_toml.contains(&pulse.include_path.to_string_lossy().into_owned()));
    let external_toml =
        fs::read_to_string(store.config_dir.join("sections/external.toml")).unwrap();
    assert!(!external_toml.contains("pulse"));

    // Reloading keeps the include in `effect_includes` (not `external`) and loads the preset into
    // `effective`.
    let reloaded = store.load().unwrap();
    assert_eq!(reloaded.effect_includes, vec![pulse.include_path.clone()]);
    assert!(reloaded.external.is_empty());
    assert!(
        reloaded
            .effective
            .get("effects")
            .unwrap()
            .get("preset")
            .unwrap()
            .get("pulse")
            .is_some()
    );
    assert!(effects::owned_preset(&reloaded.owned, "pulse").is_none());
    assert_eq!(store.status().unwrap(), Status::Managed);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look01_bundled_effects_and_pools_validate_with_umbriel() {
    use umbriel_config_core::effects;

    let (_temp, store) = setup(&[("config.toml", "[appearance]\nprefer_no_csd = false\n")]);
    let umbriel = Umbriel::default();
    let schema = umbriel.schema().unwrap();
    let secs = schema.sections();
    store
        .take_over(&store.plan(&secs, &umbriel).unwrap())
        .unwrap();

    let bundled = effects::discover();
    let pulse = bundled
        .iter()
        .find(|b| b.name == "pulse")
        .expect("pulse bundled effect");
    let audio = bundled
        .iter()
        .find(|b| b.name == "audio")
        .expect("audio bundled effect");

    let mut loaded = store.load().unwrap();
    let schema_opts = effects::SchemaOptions::from_schema(&schema);
    // 1. Include pulse + audio, create a pool of both, and select the pool.
    effects::add_pool(
        &mut loaded.owned,
        "my_borders",
        "border",
        schema_opts.default_pool_selection.as_deref(),
    );
    effects::add_pool_member(
        &mut loaded.owned,
        &mut loaded.effect_includes,
        &loaded.external,
        &loaded.external_entries,
        &bundled,
        "my_borders",
        &pulse.name,
    );
    effects::add_pool_member(
        &mut loaded.owned,
        &mut loaded.effect_includes,
        &loaded.external,
        &loaded.external_entries,
        &bundled,
        "my_borders",
        &audio.name,
    );
    value::set(
        &mut loaded.owned,
        &path("effects.border"),
        Value::String("my_borders".into()),
    );
    store
        .save(
            &loaded.owned,
            &loaded.external,
            &loaded.effect_includes,
            &secs,
            &umbriel,
        )
        .unwrap();

    // 2. Customize pulse's speed — replaces its include with owned `[effects.preset.pulse]` and
    // still validates cleanly with Umbriel.
    let mut loaded = store.load().unwrap();
    effects::set_bundled_field(
        &mut loaded.owned,
        &mut loaded.effect_includes,
        &mut loaded.external,
        &loaded.external_entries,
        pulse,
        &["speed"],
        Value::Float(2.5),
    );
    store
        .save(
            &loaded.owned,
            &loaded.external,
            &loaded.effect_includes,
            &secs,
            &umbriel,
        )
        .unwrap();

    let reloaded = store.load().unwrap();
    assert_eq!(reloaded.effect_includes, vec![audio.include_path.clone()]);
    assert_eq!(
        effects::owned_preset(&reloaded.owned, "pulse")
            .and_then(|p| p.get("speed"))
            .and_then(Value::as_float),
        Some(2.5)
    );
}

/// Makes backups with these names, oldest first, by setting up again. The clock is not under
/// control, so each is renamed afterwards.
fn make_backup(store: &Store, name: &str) -> std::path::PathBuf {
    let plan = store.plan(&sections(), &Accept).unwrap();
    let made = store.take_over(&plan).unwrap().unwrap();
    let target = made.with_file_name(name);
    fs::rename(&made, &target).unwrap();
    let first = store.state_dir.join("first-backup");
    if made.file_name() == Some(fs::read_to_string(&first).unwrap().as_ref()) {
        fs::write(first, name).unwrap();
    }
    target
}

fn backup_names(store: &Store) -> Vec<String> {
    let name = |path: &Path| path.file_name().unwrap().to_string_lossy().into_owned();
    let backups = store.backups().unwrap();
    backups.iter().map(|backup| name(&backup.path)).collect()
}

const DAYS: [&str; 5] = [
    "2026-01-01_10-00-00",
    "2026-01-02_10-00-00",
    "2026-01-03_10-00-00",
    "2026-01-04_10-00-00",
    "2026-01-05_10-00-00",
];

#[test]
fn lang02_old_backups_are_deleted_but_never_the_first() {
    let (_temp, store) = setup(SPLIT);
    let made: Vec<_> = DAYS.iter().map(|day| make_backup(&store, day)).collect();
    store.delete_old_backups(&made[4], 9).unwrap();
    assert_eq!(backup_names(&store).len(), 5);
    store.delete_old_backups(&made[4], 2).unwrap();
    assert_eq!(backup_names(&store), [DAYS[4], DAYS[3], DAYS[0]]);
    // Not even 0 deletes the new one.
    store.delete_old_backups(&made[4], 0).unwrap();
    assert_eq!(backup_names(&store), [DAYS[4], DAYS[0]]);
    let original = fs::read_to_string(made[0].join("config.toml")).unwrap();
    assert_eq!(original, SPLIT[0].1);
    // Nothing is left of the others.
    let folder = store.state_dir.join("backups");
    assert_eq!(fs::read_dir(folder).unwrap().count(), 2);
}

#[test]
fn lang02_a_clock_that_goes_back_does_not_cost_the_first_backup() {
    let (_temp, store) = setup(SPLIT);
    let first = make_backup(&store, DAYS[2]);
    // Made later, but named as if they were older.
    make_backup(&store, DAYS[0]);
    let new = make_backup(&store, DAYS[1]);
    store.delete_old_backups(&new, 1).unwrap();
    assert_eq!(backup_names(&store), [DAYS[2], DAYS[1]]);
    assert!(first.join("look.toml").exists());
}

#[test]
fn lang02_backups_from_before_the_first_was_recorded_keep_the_oldest() {
    let (_temp, store) = setup(SPLIT);
    make_backup(&store, DAYS[1]);
    make_backup(&store, DAYS[2]);
    fs::remove_file(store.state_dir.join("first-backup")).unwrap();
    make_backup(&store, DAYS[0]);
    let new = make_backup(&store, DAYS[3]);
    store.delete_old_backups(&new, 1).unwrap();
    assert_eq!(backup_names(&store), [DAYS[3], DAYS[1]]);
}
