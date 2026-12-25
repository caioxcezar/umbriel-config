//! Live preview against a real compositor. Each test starts its own Umbriel without a screen and
//! with an environment of its own, so it cannot reach the session of the person running it.

use std::ffi::OsString;
use std::fs;
use std::path::PathBuf;
use std::process::{Child, Stdio};
use std::time::{Duration, Instant};

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::tests::{close_window, closes, settings, settle};
use super::*;

const CONFIG: &str = "[general]\nxwayland = false\n[layout]\ngap = 3\n\
                      [animation]\ncurve = \"easeout\"\n[input.mouse]\nscroll_factor = 2.0\n";
const PATIENCE: Duration = Duration::from_secs(10);

/// Everything a session may touch, inside one temporary folder.
struct Place {
    temp: tempfile::TempDir,
    environment: Vec<(OsString, OsString)>,
    umbriel: Umbriel,
    store: Store,
}

impl Place {
    fn new() -> Self {
        use std::os::unix::fs::PermissionsExt;

        let temp = tempfile::tempdir().unwrap();
        let at = |name: &str| temp.path().join(name);
        for folder in ["run", "home", "bin", "config/umbriel"] {
            fs::create_dir_all(at(folder)).unwrap();
        }
        fs::set_permissions(at("run"), fs::Permissions::from_mode(0o700)).unwrap();
        // At startup Umbriel publishes its variables to the user's systemd and D-Bus. Without a bus
        // and with nothing in `PATH`, it has neither the address nor the programs to do so.
        let no_bus = format!("unix:path={}", at("no-bus").display());
        let environment: Vec<(OsString, OsString)> = [
            ("PATH", at("bin").into_os_string()),
            ("HOME", at("home").into()),
            ("XDG_RUNTIME_DIR", at("run").into()),
            ("XDG_CONFIG_HOME", at("config").into()),
            ("XDG_STATE_HOME", at("state").into()),
            ("XDG_CACHE_HOME", at("cache").into()),
            ("XDG_DATA_HOME", at("data").into()),
            ("UMBRIEL_SOCKET", at("run/umbriel-wayland-0.sock").into()),
            ("DBUS_SESSION_BUS_ADDRESS", no_bus.clone().into()),
            ("DBUS_SYSTEM_BUS_ADDRESS", no_bus.into()),
            ("WLR_BACKENDS", "headless".into()),
            ("WLR_RENDERER_ALLOW_SOFTWARE", "1".into()),
        ]
        .map(|(name, value)| (name.into(), value))
        .to_vec();
        let binary: PathBuf = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|folder| folder.join("umbriel"))
            .find(|path| path.is_file())
            .expect("umbriel is installed");
        let umbriel = Umbriel::isolated(binary, environment.clone());
        let store = Store {
            config_dir: at("config/umbriel"),
            state_dir: at("state/umbriel-config"),
        };
        fs::write(store.root(), CONFIG).unwrap();
        let sections = umbriel.schema().unwrap().sections();
        store
            .take_over(&store.plan(&sections, &umbriel).unwrap())
            .unwrap();
        Self {
            temp,
            environment,
            umbriel,
            store,
        }
    }

    /// Runs `umbriel config <args>` and returns what it printed, or its complaint.
    fn config(&self, args: &[&str]) -> Result<String, String> {
        let output = self
            .umbriel
            .command()
            .arg("config")
            .args(args)
            .output()
            .unwrap();
        let text = |bytes| String::from_utf8_lossy(bytes).trim().to_owned();
        if output.status.success() {
            Ok(text(&output.stdout))
        } else {
            Err(text(&output.stderr))
        }
    }
}

/// A running compositor, stopped when dropped.
struct Session {
    place: Place,
    compositor: Child,
}

impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.compositor.kill();
        let _ = self.compositor.wait();
    }
}

impl Session {
    fn start() -> Self {
        Self::start_in(Place::new())
    }

    fn start_in(place: Place) -> Self {
        let log = place.temp.path().join("log");
        let file = fs::File::create(&log).unwrap();
        let compositor = place
            .umbriel
            .command()
            .stdin(Stdio::null())
            .stdout(file.try_clone().unwrap())
            .stderr(file)
            .spawn()
            .unwrap();
        let mut session = Self { place, compositor };
        let start = Instant::now();
        while session.place.config(&["get", "layout.gap"]).is_err() {
            let ended = session.compositor.try_wait().unwrap();
            assert!(
                ended.is_none() && start.elapsed() < PATIENCE,
                "Umbriel did not start: {}",
                fs::read_to_string(&log).unwrap()
            );
            std::thread::sleep(Duration::from_millis(20));
        }
        session
    }

    fn get(&self, key: &str) -> String {
        self.place.config(&["get", key]).unwrap()
    }

    fn scroll_factor(&self) -> serde_json::Value {
        serde_json::from_str(&self.get("input.mouse.scroll_factor")).unwrap()
    }

    /// Umbriel notices changed files a moment after they were written.
    fn wait_for(&self, key: &str, expected: &str) {
        let start = Instant::now();
        while self.get(key) != expected {
            assert!(
                start.elapsed() < PATIENCE,
                "{key} is {}, not {expected}",
                self.get(key)
            );
            std::thread::sleep(Duration::from_millis(20));
        }
    }

    /// Umbriel only refuses to drop an override when there is none.
    fn assert_no_override(&self, key: &str) {
        let error = self
            .place
            .config(&["unset", key])
            .expect_err("an override was left behind");
        assert!(error.contains("no runtime override"), "{error}");
    }

    fn open(&self) -> Harness<'static, App> {
        let (umbriel, store) = (self.place.umbriel.clone(), self.place.store.clone());
        Harness::builder()
            .with_size([1000.0, 1400.0])
            .build_eframe(move |cc| {
                sidebar::install_icons(&cc.egui_ctx);
                let settings = settings(&store);
                App::new(umbriel, store, settings, true, Text::new("en-US")).unwrap()
            })
    }
}

fn find(ui: &mut Harness<'static, App>, key: &str) {
    ui.state_mut().search = key.into();
    ui.run();
}

fn type_over(ui: &mut Harness<'static, App>, text: &str) {
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
    ui.key_press(egui::Key::Enter);
    settle(ui);
}

/// Types a new gap into the number box beside the slider.
fn type_gap(ui: &mut Harness<'static, App>, gap: &str) {
    find(ui, "layout.gap");
    ui.get_by_role(Role::SpinButton).click();
    ui.run();
    type_over(ui, gap);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_change_in_the_app_is_read_back_from_umbriel() {
    let session = Session::start();
    let mut ui = session.open();
    assert_eq!(session.get("layout.gap"), "3");
    type_gap(&mut ui, "17");
    ui.get_by_label("Unsaved changes");
    assert_eq!(session.get("layout.gap"), "17");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang02_without_live_preview_changes_reach_umbriel_only_on_save() {
    let session = Session::start();
    let mut ui = session.open();
    type_gap(&mut ui, "17");
    assert_eq!(session.get("layout.gap"), "17");

    // Turning it off ends the preview and keeps the unsaved change.
    find(&mut ui, "live preview");
    ui.get_by_role_and_label(Role::CheckBox, "Live preview")
        .click();
    settle(&mut ui);
    assert_eq!(session.get("layout.gap"), "3");
    session.assert_no_override("layout.gap");
    ui.get_by_label("Unsaved changes");

    type_gap(&mut ui, "19");
    let (ctx, opt) = (
        ui.ctx.clone(),
        ui.state()
            .schema
            .option("input.keyboard.layout")
            .unwrap()
            .clone(),
    );
    let before = session.get("input.keyboard.layout");
    let layouts = Layouts::parse("br", "").to_table();
    let app = ui.state_mut();
    app.apply_keyboard(&ctx, &opt, Keyboard::Layouts, Some(layouts.into()));
    settle(&mut ui);
    assert_eq!(session.get("layout.gap"), "3");
    assert_eq!(session.get("input.keyboard.layout"), before);
    session.assert_no_override("layout.gap");

    ui.get_by_label("Save").click();
    settle(&mut ui);
    session.wait_for("layout.gap", "19");

    // It is remembered, and a preview left by a crash is ended all the same.
    drop(ui);
    session.place.config(&["set", "layout.gap", "5"]).unwrap();
    let paths = [vec!["layout".to_owned(), "gap".to_owned()]].into();
    session.place.store.save_previews(&paths).unwrap();
    let mut ui = session.open();
    assert_eq!(session.get("layout.gap"), "19");
    type_gap(&mut ui, "23");
    assert_eq!(session.get("layout.gap"), "19");

    // Turned on again, changes are shown at once.
    find(&mut ui, "live preview");
    ui.get_by_role_and_label(Role::CheckBox, "Live preview")
        .click();
    settle(&mut ui);
    type_gap(&mut ui, "29");
    assert_eq!(session.get("layout.gap"), "29");
}

/// Umbriel refuses or ignores a variant that its layout does not have, so changing the settings
/// one after the other would fail on the way.
#[test]
#[ignore = "needs the umbriel binary"]
fn look03_layouts_and_variants_are_previewed_together() {
    let session = Session::start();
    let mut ui = session.open();
    let pair = || ["layout", "variant"].map(|key| session.get(&format!("input.keyboard.{key}")));
    let original = pair();
    let (ctx, opt) = (
        ui.ctx.clone(),
        ui.state()
            .schema
            .option("input.keyboard.layout")
            .unwrap()
            .clone(),
    );
    let mut change = |layout: &str, variant: &str| {
        let new = Layouts::parse(layout, variant).to_table();
        let app = ui.state_mut();
        app.apply_keyboard(&ctx, &opt, Keyboard::Layouts, Some(new.into()));
        settle(&mut ui);
        assert_eq!(ui.state().message, "");
        assert_eq!(pair(), [layout, variant]);
    };
    change("us,br", "intl,nodeadkeys");
    change("br,us", "nodeadkeys,intl");
    change("br", "nodeadkeys");

    // A layout that does not exist changes nothing.
    let new = Layouts::parse("nonsense", "").to_table();
    let app = ui.state_mut();
    app.apply_keyboard(&ctx, &opt, Keyboard::Layouts, Some(new.into()));
    settle(&mut ui);
    assert!(ui.state().message.contains("Keyboard layout"));
    assert_eq!(pair(), ["br", "nodeadkeys"]);
    let kept = &ui.state().loaded.owned["input"]["keyboard"];
    assert_eq!(kept["layout"], "br".into());
    assert_eq!(kept["variant"], "nodeadkeys".into());

    ui.get_by_label("Discard").click();
    settle(&mut ui);
    assert_eq!(pair(), original);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_save_leaves_no_override() {
    let session = Session::start();
    let mut ui = session.open();
    type_gap(&mut ui, "17");
    ui.get_by_label("Save").click();
    settle(&mut ui);
    ui.get_by_label("Saved.");
    session.assert_no_override("layout.gap");
    // The value now comes from the file.
    session.wait_for("layout.gap", "17");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_discard_leaves_no_override() {
    let session = Session::start();
    let mut ui = session.open();
    type_gap(&mut ui, "17");
    ui.get_by_label("Discard").click();
    settle(&mut ui);
    assert_eq!(session.get("layout.gap"), "3");
    session.assert_no_override("layout.gap");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_closing_the_app_leaves_no_override() {
    let session = Session::start();
    let mut ui = session.open();
    type_gap(&mut ui, "17");
    eframe::App::on_exit(ui.state_mut(), None);
    assert_eq!(session.get("layout.gap"), "3");
    session.assert_no_override("layout.gap");
}

/// Answering the question on closing ends the previews, whichever answer closes the window.
#[test]
#[ignore = "needs the umbriel binary"]
fn safe02_closing_after_the_question_leaves_no_override() {
    for (answer, gap) in [("Save and close", "17"), ("Discard and close", "3")] {
        let session = Session::start();
        let mut ui = session.open();
        type_gap(&mut ui, "17");
        assert!(!close_window(&mut ui));
        // Nothing is decided yet.
        assert_eq!(session.get("layout.gap"), "17");
        ui.get_by_label(answer).click();
        assert!(closes(&mut ui));
        session.assert_no_override("layout.gap");
        session.wait_for("layout.gap", gap);
    }
}

/// Closing finishes the edit. A refusal must be seen, so the window stays.
#[test]
#[ignore = "needs the umbriel binary"]
fn safe02_refusal_of_an_edit_in_progress_keeps_the_window_open() {
    let session = Session::start();
    let mut ui = session.open();
    find(&mut ui, "animation.curve");
    ui.get_by_role(Role::ComboBox).click();
    ui.run();
    ui.get_by_label("Custom…").scroll_to_me();
    ui.run();
    ui.get_by_label("Custom…").click();
    ui.run();
    ui.get_all_by_role(Role::TextInput).last().unwrap().click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text("no-such-curve".into()));
    ui.run();
    assert!(!close_window(&mut ui));
    let message = ui.state().message.clone();
    assert!(message.contains("no-such-curve"), "{message}");
    ui.get_by_label(&message);
    assert!(!ui.state().dirty());
    // With the reason shown and nothing left to save, the next attempt closes.
    assert!(close_window(&mut ui));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_refused_value_is_undone_with_the_reason() {
    let session = Session::start();
    let mut ui = session.open();
    let before = session.get("animation.curve");
    find(&mut ui, "animation.curve");
    ui.get_by_role(Role::ComboBox).click();
    ui.run();
    // It is at the end of a menu that scrolls.
    ui.get_by_label("Custom…").scroll_to_me();
    ui.run();
    ui.get_by_label("Custom…").click();
    ui.run();
    // The first text field is the search.
    ui.get_all_by_role(Role::TextInput).last().unwrap().click();
    ui.run();
    type_over(&mut ui, "no-such-curve");

    let message = ui.state().message.clone();
    assert!(message.contains("Umbriel refused"), "{message}");
    assert!(message.contains("no-such-curve"), "{message}");
    ui.get_by_label(&message);
    // The control shows the old value again, and there is nothing to save.
    let shown = ui.get_by_role(Role::ComboBox).value();
    assert_eq!(shown.as_deref(), Some("Slow end"));
    assert!(!ui.state().dirty());
    assert_eq!(session.get("animation.curve"), before);
    session.assert_no_override("animation.curve");
}

/// Without a default there is nothing to preview instead, and with nothing left to save, neither
/// Save nor Discard could end the preview.
#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_reset_without_a_default_ends_the_preview() {
    let session = Session::start();
    let mut ui = session.open();
    find(&mut ui, "animation.border.curve");
    ui.get_by_label("Set").click();
    settle(&mut ui);
    assert!(session.get("animation.border.curve").contains("easeout"));
    ui.get_by_label("Reset").click();
    settle(&mut ui);
    assert!(!ui.state().dirty());
    session.assert_no_override("animation.border.curve");
}

/// One scroll direction is previewed as part of a table with both.
#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_reset_of_one_direction_keeps_the_other() {
    let session = Session::start();
    let mut ui = session.open();
    find(&mut ui, "input.mouse.scroll_factor.vertical");
    ui.get_by_label("Set").click();
    settle(&mut ui);
    assert_eq!(
        session.scroll_factor(),
        serde_json::json!({ "horizontal": 2.0, "vertical": 1.0 })
    );
    ui.get_by_label("Reset").click();
    settle(&mut ui);
    assert_eq!(
        session.scroll_factor(),
        serde_json::json!({ "horizontal": 2.0, "vertical": null })
    );
    ui.get_by_label("Discard").click();
    settle(&mut ui);
    session.assert_no_override("input.mouse.scroll_factor");
}

/// Sets one scroll direction, which previews the table with both, then adjusts it, which previews
/// that direction by itself.
fn adjust_one_direction(session: &Session) -> Harness<'static, App> {
    let mut ui = session.open();
    find(&mut ui, "input.mouse.scroll_factor.vertical");
    ui.get_by_label("Set").click();
    settle(&mut ui);
    ui.get_by_role(Role::SpinButton).click();
    ui.run();
    type_over(&mut ui, "3");
    assert_eq!(ui.state().message, "");
    assert_eq!(
        session.scroll_factor(),
        serde_json::json!({ "horizontal": 2.0, "vertical": 3.0 })
    );
    ui
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_reset_of_an_adjusted_direction_reports_no_failure() {
    let session = Session::start();
    let mut ui = adjust_one_direction(&session);
    ui.get_by_label("Reset").click();
    settle(&mut ui);
    assert_eq!(ui.state().message, "");
    assert_eq!(
        session.scroll_factor(),
        serde_json::json!({ "horizontal": 2.0, "vertical": null })
    );
    // The rest of the table is still previewed, and ends with everything else.
    ui.get_by_label("Discard").click();
    settle(&mut ui);
    assert_eq!(ui.state().message, "");
    session.assert_no_override("input.mouse.scroll_factor");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_discard_of_an_adjusted_direction_reports_no_failure() {
    let session = Session::start();
    let mut ui = adjust_one_direction(&session);
    ui.get_by_label("Discard").click();
    settle(&mut ui);
    assert_eq!(ui.state().message, "");
    assert_eq!(session.get("input.mouse.scroll_factor"), "2.0");
    session.assert_no_override("input.mouse.scroll_factor");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_save_of_an_adjusted_direction_reports_no_failure() {
    let session = Session::start();
    let mut ui = adjust_one_direction(&session);
    ui.get_by_label("Save").click();
    settle(&mut ui);
    assert_eq!(ui.state().message, "Saved.");
    session.assert_no_override("input.mouse.scroll_factor");
    // The value now comes from the file.
    let start = Instant::now();
    let expected = serde_json::json!({ "horizontal": 2.0, "vertical": 3.0 });
    while session.scroll_factor() != expected {
        assert!(start.elapsed() < PATIENCE, "{}", session.scroll_factor());
        std::thread::sleep(Duration::from_millis(20));
    }
}

/// With no number to keep for the other direction, each is previewed by itself.
#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_reset_of_both_directions_ends_each_preview() {
    let session = Session::start();
    let mut ui = session.open();
    // The first of the three rows is the setting for both directions.
    find(&mut ui, "input.mouse.scroll_factor");
    ui.get_by_label("Reset").click();
    settle(&mut ui);
    for direction in ["horizontal", "vertical"] {
        find(&mut ui, &format!("input.mouse.scroll_factor.{direction}"));
        ui.get_by_label("Set").click();
        settle(&mut ui);
    }
    assert_eq!(ui.state().previewed.len(), 2);
    assert_eq!(
        session.scroll_factor(),
        serde_json::json!({ "horizontal": 1.0, "vertical": 1.0 })
    );
    find(&mut ui, "input.mouse.scroll_factor");
    ui.get_all_by_label("Reset").next().unwrap().click();
    settle(&mut ui);
    assert_eq!(ui.state().message, "");
    let owned = &ui.state().loaded.owned;
    let path = ["input", "mouse", "scroll_factor"].map(str::to_owned);
    assert_eq!(value::get(owned, &path), None);
    assert!(ui.state().previewed.is_empty());
    session.assert_no_override("input.mouse.scroll_factor");
}

/// Umbriel itself returns to the old scale, also for a monitor that had no settings before.
#[test]
#[ignore = "needs the umbriel binary"]
fn safe03_without_an_answer_umbriel_uses_the_previous_monitor_settings() {
    let session = Session::start();
    let run = |args: &[&str]| {
        let output = session.place.umbriel.command().args(args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
        output.stdout
    };
    // Read here, because `Monitor` needs a make, which a monitor without a screen does not have.
    let wait_for_scale = |expected: f64| {
        let start = Instant::now();
        loop {
            let monitors: serde_json::Value =
                serde_json::from_slice(&run(&["outputs", "--json"])).unwrap();
            if monitors[0]["scale"].as_f64() == Some(expected) {
                return;
            }
            assert!(start.elapsed() < PATIENCE, "not {expected}: {monitors}");
            std::thread::sleep(Duration::from_millis(20));
        }
    };
    wait_for_scale(1.0);

    let mut ui = session.open();
    ui.state_mut().patience = Duration::from_secs(4);
    let path = ["output", "HEADLESS-1", "scale"].map(str::to_owned);
    value::set(&mut ui.state_mut().loaded.owned, &path, 2.0.into());
    ui.run();
    ui.get_by_label("Save").click();
    settle(&mut ui);
    ui.get_by_label("Keep these changes?");
    wait_for_scale(2.0);
    // No frame is drawn while waiting.
    wait_for_scale(1.0);
    ui.run();
    ui.get_by_label("Undone. Your previous settings are back.");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe01_test_cannot_reach_another_session() {
    // Nothing answers before the test starts a compositor, even inside a running session.
    let place = Place::new();
    let error = place.config(&["get", "layout.gap"]).unwrap_err();
    assert!(error.contains("umbriel socket"), "{error}");
    assert!(place.umbriel.monitors().is_err());

    let (other, session) = (Session::start(), Session::start());
    // The compositor got only the listed variables, whose paths are all in its own folder.
    let given = fs::read(format!("/proc/{}/environ", session.compositor.id())).unwrap();
    let folder = session.place.temp.path().to_str().unwrap();
    for variable in String::from_utf8(given).unwrap().split_terminator('\0') {
        let (name, value) = variable.split_once('=').unwrap();
        let listed = &session.place.environment;
        assert!(
            listed.iter().any(|(n, v)| n == name && v == value),
            "{variable}"
        );
        assert!(!value.contains('/') || value.contains(folder), "{variable}");
    }

    let mut ui = session.open();
    type_gap(&mut ui, "17");
    assert_eq!(session.get("layout.gap"), "17");
    assert_eq!(other.get("layout.gap"), "3");
    other.assert_no_override("layout.gap");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn key01_a_picked_action_is_previewed_and_a_refused_one_undone() {
    const KEY: &str = "hot_corners.top_left.action";
    let session = Session::start();
    let mut ui = session.open();
    find(&mut ui, KEY);
    ui.get_by_label("Set").click();
    settle(&mut ui);
    assert!(session.get(KEY).contains("overview-open"));
    for (typed, accepted) in [("workspace-next", true), ("no-such-action", false)] {
        ui.get_by_role(Role::ComboBox).click();
        ui.run();
        ui.get_by_label("Write it as text…").click();
        ui.run();
        ui.get_all_by_role(Role::TextInput).last().unwrap().click();
        ui.run();
        type_over(&mut ui, typed);
        let message = ui.state().message.clone();
        assert_eq!(message.is_empty(), accepted, "{message}");
        assert!(session.get(KEY).contains("workspace-next"));
        let shown = ui.get_by_role(Role::ComboBox).value();
        assert_eq!(shown.as_deref(), Some("Next workspace"));
    }
    ui.get_by_label("Discard").click();
    settle(&mut ui);
    session.assert_no_override(KEY);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe05_active_previews_are_recorded_and_cleared_on_clean_end() {
    let session = Session::start();
    let record = session.place.store.state_dir.join("previews.json");
    assert!(!record.exists());

    let mut ui = session.open();
    type_gap(&mut ui, "17");
    let expected: BTreeSet<Vec<String>> = [vec!["layout".into(), "gap".into()]].into();
    assert!(record.exists());
    assert_eq!(session.place.store.previews().unwrap(), expected);

    ui.get_by_label("Discard").click();
    settle(&mut ui);
    assert!(!record.exists());
    assert!(session.place.store.previews().unwrap().is_empty());

    // Resetting a setting without a default withdraws and clears the record too.
    find(&mut ui, "animation.border.curve");
    ui.get_by_label("Set").click();
    settle(&mut ui);
    assert!(record.exists());
    ui.get_by_label("Reset").click();
    settle(&mut ui);
    assert!(!record.exists());
    assert!(session.place.store.previews().unwrap().is_empty());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe05_crash_recovery_ends_leftover_previews_and_keeps_others() {
    let session = Session::start();
    // Another program's or user's runtime override that the app must not touch.
    session
        .place
        .config(&["set", "appearance.border_width", "7"])
        .unwrap();
    assert_eq!(session.get("appearance.border_width"), "7");

    let mut ui = session.open();
    type_gap(&mut ui, "17");
    assert_eq!(session.get("layout.gap"), "17");
    assert!(session.place.store.state_dir.join("previews.json").exists());

    // Simulate a crash: drop the app without Save, Discard, or on_exit.
    drop(ui);
    assert_eq!(session.get("layout.gap"), "17");

    // On start, the next run ends the crashed preview and leaves the other override active.
    let ui = session.open();
    assert_eq!(ui.state().message, "");
    assert_eq!(session.get("layout.gap"), "3");
    session.assert_no_override("layout.gap");
    assert_eq!(session.get("appearance.border_width"), "7");
    session
        .place
        .config(&["unset", "appearance.border_width"])
        .unwrap();
    assert!(!session.place.store.state_dir.join("previews.json").exists());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe05_startup_handles_already_gone_previews_and_preview_off() {
    let paths: BTreeSet<Vec<String>> = [vec!["layout".into(), "gap".into()]].into();

    // Compositor running, but the recorded override is already gone (e.g. compositor restarted).
    let session = Session::start();
    session.place.store.save_previews(&paths).unwrap();
    let ui = session.open();
    assert_eq!(ui.state().message, "");
    assert!(session.place.store.previews().unwrap().is_empty());
    drop(ui);

    // No compositor running at all: leftover record is cleared silently.
    let place = Place::new();
    place.store.save_previews(&paths).unwrap();
    let app = App::new(
        place.umbriel.clone(),
        place.store.clone(),
        settings(&place.store),
        true,
        Text::new("en-US"),
    )
    .unwrap();
    assert_eq!(app.message, "");
    assert!(place.store.previews().unwrap().is_empty());

    // With preview off (e.g. --config-dir), startup does not touch the compositor or record.
    session.place.config(&["set", "layout.gap", "17"]).unwrap();
    session.place.store.save_previews(&paths).unwrap();
    let app = App::new(
        session.place.umbriel.clone(),
        session.place.store.clone(),
        settings(&session.place.store),
        false,
        Text::new("en-US"),
    )
    .unwrap();
    assert_eq!(app.message, "");
    assert_eq!(session.get("layout.gap"), "17");
    assert_eq!(session.place.store.previews().unwrap(), paths);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe06_rapid_previews_apply_in_order_and_discard_cleans_up() {
    let session = Session::start();
    let mut ui = session.open();
    find(&mut ui, "layout.gap");
    for value in ["11", "12", "13"] {
        ui.get_by_role(Role::SpinButton).click();
        ui.step();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text(value.into()));
        ui.step();
        ui.key_press(egui::Key::Enter);
        ui.step();
    }
    settle(&mut ui);
    assert_eq!(ui.state().message, "");
    assert_eq!(session.get("layout.gap"), "13");
    ui.get_by_label("Discard").click();
    settle(&mut ui);
    assert_eq!(session.get("layout.gap"), "3");
    session.assert_no_override("layout.gap");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn safe07_live_monitor_connect_and_disconnect_updates_arrangement() {
    let session = Session::start();
    let mut ui = session.open();
    ui.state_mut().section = "output".into();
    let gap = ["layout", "gap"].map(str::to_owned);
    let scale = ["output", "HEADLESS-1", "scale"].map(str::to_owned);
    value::set(&mut ui.state_mut().loaded.owned, &gap, 9.into());
    value::set(&mut ui.state_mut().loaded.owned, &scale, 1.5.into());
    ui.run();
    assert_eq!(ui.get_all_by_label("HEADLESS-1").count(), 2);

    let run = |args: &[&str]| {
        let output = session.place.umbriel.command().args(args).output().unwrap();
        assert!(output.status.success(), "{output:?}");
    };

    // Connect a second output while the app is open.
    run(&["output-create", "HEADLESS-2", "1280x720@60"]);
    let start = Instant::now();
    while !ui.state().monitors.iter().any(|m| m.name == "HEADLESS-2") {
        assert!(
            start.elapsed() < PATIENCE,
            "connected monitor was not noticed: {:?}",
            ui.state().monitors
        );
        std::thread::sleep(Duration::from_millis(20));
        ui.step();
    }
    ui.run();
    assert_eq!(ui.get_all_by_label("HEADLESS-2").count(), 2);
    assert!(ui.state().dirty());
    assert_eq!(ui.state().loaded.owned["layout"]["gap"], 9.into());
    assert_eq!(
        ui.state().loaded.owned["output"]["HEADLESS-1"]["scale"],
        1.5.into()
    );

    // Disconnect it again and verify it leaves the arrangement while unsaved edits stay.
    run(&["output-destroy", "HEADLESS-2"]);
    let start = Instant::now();
    while ui.state().monitors.iter().any(|m| m.name == "HEADLESS-2") {
        assert!(
            start.elapsed() < PATIENCE,
            "removed monitor was not noticed: {:?}",
            ui.state().monitors
        );
        std::thread::sleep(Duration::from_millis(20));
        ui.step();
    }
    ui.run();
    assert_eq!(ui.query_all_by_label("HEADLESS-2").count(), 0);
    assert!(ui.state().dirty());
    assert_eq!(ui.state().loaded.owned["layout"]["gap"], 9.into());
    assert_eq!(
        ui.state().loaded.owned["output"]["HEADLESS-1"]["scale"],
        1.5.into()
    );
}

/// Two remembered approvals of one app for the same shortcut, as Umbriel stores them.
fn remember_shortcuts(place: &Place) {
    use std::os::unix::fs::PermissionsExt;

    let grant = |digit: &str, key: char| {
        const CTRL: u32 = 4;
        let shortcuts = serde_json::json!([{
            "id": "push-to-talk",
            "description": "Push to talk",
            "trigger": {"modifiers": CTRL, "keysym": u32::from(key)},
        }]);
        serde_json::json!({
            "id": digit.repeat(32),
            "application": "org.example.App",
            "token": digit.repeat(64),
            "approved": shortcuts,
            "previous": [],
        })
    };
    let folder = place.temp.path().join("state/umbriel");
    fs::create_dir_all(&folder).unwrap();
    fs::set_permissions(&folder, fs::Permissions::from_mode(0o700)).unwrap();
    let file = folder.join("global-shortcuts.json");
    let grants = serde_json::json!({"version": 1, "grants": [grant("a", 'm'), grant("b", 'j')]});
    fs::write(&file, grants.to_string()).unwrap();
    fs::set_permissions(&file, fs::Permissions::from_mode(0o600)).unwrap();
}

#[test]
#[ignore = "needs the umbriel binary"]
fn list07_real_replies_are_shown_before_and_after_saving_an_override() {
    fn settle_until(ui: &mut Harness<'static, App>, done: impl Fn(&App) -> bool) {
        let start = Instant::now();
        while !done(ui.state()) {
            assert!(start.elapsed() < PATIENCE, "Umbriel reported no change");
            std::thread::sleep(Duration::from_millis(20));
            settle(ui);
        }
    }
    let has_chord = |ui: &Harness<'static, App>, chord: &str| {
        ui.get_all_by_role(Role::TextInput)
            .any(|node| node.value().as_deref() == Some(chord))
    };

    let place = Place::new();
    remember_shortcuts(&place);
    let session = Session::start_in(place);
    let mut ui = session.open();
    ui.state_mut().section = "global_shortcuts".into();
    ui.run();

    ui.get_by_label("Remembered");
    ui.get_by_label("Enable Push to talk");
    assert!(has_chord(&ui, "Ctrl+M"));
    ui.get_by_label("Other keys for this shortcut: Ctrl+J");
    assert!(ui.query_by_label_contains("Conflict").is_none());
    assert!(ui.query_by_label("Not assigned").is_none());

    ui.get_by_label("Record shortcut for Push to talk").click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::ALT, egui::Key::K);
    ui.run();
    ui.get_by_label("Save").click();
    settle(&mut ui);
    settle_until(&mut ui, |app| {
        app.reported_global_shortcuts[0]
            .shortcuts
            .iter()
            .all(|s| s.candidate_chord() == Some("Alt+K"))
    });
    assert!(has_chord(&ui, "Alt+K"));
    assert!(ui.query_by_label_contains("Conflict").is_none());

    // Without the override, the approved keys are back.
    ui.get_by_label("Reset Push to talk").click();
    ui.run();
    assert!(!has_chord(&ui, "Alt+K"));
    ui.get_by_label("Save").click();
    settle(&mut ui);
    settle_until(&mut ui, |app| {
        app.reported_global_shortcuts[0].shortcuts[0].candidate_chord() == Some("Ctrl+M")
    });
    assert!(has_chord(&ui, "Ctrl+M"));
}
