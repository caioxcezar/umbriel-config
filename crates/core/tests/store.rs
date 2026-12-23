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
    let result = store.save(&loaded.owned, &loaded.external, &sections(), &Reject);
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
        .save(&loaded.owned, &loaded.external, &sections(), &WarnAboutGap)
        .unwrap();

    value::set(&mut loaded.owned, &path("layout.gap"), Value::Integer(12));
    let result = store.save(&loaded.owned, &loaded.external, &sections(), &WarnAboutGap);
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
    let result = store.save(&loaded.owned, &loaded.external, &sections(), &Accept);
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
        .save(&loaded.owned, &loaded.external, &newer, &Accept)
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
        .save(&loaded.owned, &loaded.external, &sections(), &Accept)
        .unwrap();
    let edited = store.config_dir.join("sections/layout.toml");
    fs::write(&edited, "[layout]\ngap = 7\n").unwrap();
    let result = store.undo(&saved.previous);
    assert!(matches!(result, Err(Error::Drifted(_))));
    assert_eq!(fs::read_to_string(&edited).unwrap(), "[layout]\ngap = 7\n");
}
