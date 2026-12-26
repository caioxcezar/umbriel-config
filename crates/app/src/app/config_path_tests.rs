//! Config paths are shown only on request (LOOK-11).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::newer_umbriel::{go_to, open_newer};
use super::tests::{made_up_session, managed, monitor, named};
use super::*;

type Window = Harness<'static, App>;

/// Something of its own on every kind of page.
const FILLED: &str = r#"
[layout]
gap = 9
[animation.beziers]
mine = [0.1, 0.2, 0.3, 0.4]
[animation.springs."my jump"]
stiffness = 300.0
damping = 0.8
[effects.preset.mine]
kind = "window"
shader = "/x.glsl"
[effects.pool.some]
kind = "window"
choose = ["mine"]
[output.DP-1]
scale = 1.5
[[window_rule]]
match = { app_id = "foot" }
"#;

fn paths_in_sight(ui: &Window, path: &str) -> usize {
    ui.query_all_by_label(path).count()
}

/// Waits as long as egui does before it shows a tooltip.
fn wait(ui: &mut Window) {
    for _ in 0..4 {
        ui.run();
        ui.run_steps(4);
    }
}

fn move_away(ui: &mut Window) {
    ui.event(egui::Event::PointerMoved(egui::pos2(1.0, 1.0)));
    wait(ui);
}

/// Opens every entry of the page. An open one says "Hide" instead.
fn open_entries(ui: &mut Window) {
    for _ in 0..ui.query_all_by_label_contains("Edit ").count() {
        let entries: Vec<_> = ui.query_all_by_label_contains("Edit ").collect();
        entries[0].click_accesskit();
        drop(entries);
        ui.run();
    }
}

/// Presses Tab until the name of this setting has the focus.
fn tab_to(ui: &mut Window, path: &str) {
    for _ in 0..200 {
        if named(ui, path).iter().any(|name| name.is_focused()) {
            return;
        }
        ui.key_press(egui::Key::Tab);
        ui.run();
    }
    panic!("Tab does not reach {path}");
}

#[test]
fn look11_pointing_at_a_name_shows_its_path() {
    let (_temp, _store, mut ui) = open_newer(FILLED);
    for (section, path) in [
        ("animation", "animation.beziers"),
        ("animation", "animation.springs"),
        ("animation", "animation.springs.\"my jump\".damping"),
        ("output", "output.DP-1.scale"),
        ("effects", "effects.preset"),
        ("effects", "effects.preset.mine.shader"),
        ("window_rule", "window_rule"),
        ("window_rule", "window_rule[].match.app_id"),
    ] {
        ui.state_mut().groups.open_all();
        go_to(&mut ui, section);
        open_entries(&mut ui);
        assert_eq!(paths_in_sight(&ui, path), 0, "{path}");
        named(&ui, path).first().expect(path).hover();
        wait(&mut ui);
        assert_eq!(paths_in_sight(&ui, path), 1, "{path}");
        move_away(&mut ui);
        assert_eq!(paths_in_sight(&ui, path), 0, "{path}");
    }
}

#[test]
fn look11_the_keyboard_reaches_the_path() {
    let (_temp, _store, mut ui) = open_newer(FILLED);
    for (section, path) in [
        ("output", "output.DP-1.scale"),
        ("effects", "effects.preset.mine.shader"),
        ("window_rule", "window_rule[].match.app_id"),
    ] {
        go_to(&mut ui, section);
        open_entries(&mut ui);
        assert_eq!(paths_in_sight(&ui, path), 0, "{path}");
        tab_to(&mut ui, path);
        ui.run();
        assert_eq!(paths_in_sight(&ui, path), 1, "{path}");
        ui.key_press(egui::Key::Tab);
        ui.run();
        assert_eq!(paths_in_sight(&ui, path), 0, "{path}");
    }
    assert!(!ui.state().dirty());
}

/// The focus stays where it was while the pointer looks at another name.
#[test]
fn look11_a_focused_name_does_not_hide_the_path_of_another() {
    let (_temp, _store, mut ui) = open_newer(FILLED);
    ui.state_mut().groups.open_all();
    go_to(&mut ui, "animation");
    tab_to(&mut ui, "animation.beziers");
    // The pointer on the same name does not show its path twice.
    for path in ["animation.beziers", "animation.springs"] {
        named(&ui, path)[0].hover();
        wait(&mut ui);
        assert_eq!(paths_in_sight(&ui, path), 1, "{path}");
        assert_eq!(paths_in_sight(&ui, "animation.beziers"), 1);
    }
}

#[test]
fn look11_a_setting_without_a_name_shows_its_path() {
    let (_temp, _store, mut ui) = open_newer(
        "[[window_rule]]\nfuture_mark = true\n[output.DP-1]\nfuture_glow = 1\n\
         [effects.preset.mine]\nkind = \"window\"\nshader = \"/x.glsl\"\nfuture_glow = 1\n",
    );
    for (section, path) in [
        ("future", "future.switch"),
        // A list has a title instead of a row.
        ("future", "future.pieces"),
        ("standalone", "standalone"),
        ("layout", "layout.ratio"),
        ("output", "output.DP-1.future_glow"),
        ("effects", "effects.preset.mine.future_glow"),
        ("window_rule", "window_rule[].future_mark"),
    ] {
        go_to(&mut ui, section);
        open_entries(&mut ui);
        assert_eq!(paths_in_sight(&ui, path), 1, "{path}");
    }
    // Also in a search, where the section does not tell.
    ui.state_mut().search = "future.switch".into();
    ui.run();
    assert_eq!(paths_in_sight(&ui, "future.switch"), 1);
}

#[test]
fn look11_the_menu_of_new_settings_tells_unnamed_ones_apart() {
    let (_temp, _store, mut ui) = open_newer("[[window_rule]]\n");
    go_to(&mut ui, "window_rule");
    open_entries(&mut ui);
    ui.get_by_label_contains("Add setting").click();
    ui.run();
    assert_eq!(paths_in_sight(&ui, "window_rule[].future_mark"), 1);
    assert_eq!(paths_in_sight(&ui, "window_rule[].match.app_id"), 0);
}

/// Every page, with everything on it open: no path is in sight, and each setting tells its own to
/// screen readers and can be reached with the keyboard.
#[test]
#[ignore = "needs the umbriel binary"]
fn look11_no_page_shows_paths() {
    let (_temp, _store, mut ui) = managed(FILLED);
    ui.set_size(egui::vec2(960.0, 9000.0));
    made_up_session(ui.state_mut());
    ui.state_mut().monitors = vec![monitor("DP-1", 0)];
    ui.state_mut().groups.open_all();
    // These have pages of their own, without the names of settings.
    let own_pages = ["output", "keybinds", "global_shortcuts", "environment"];
    let paths = |ui: &Window| -> Vec<String> {
        let all = ui.state().schema.options.iter();
        all.map(|opt| opt.path.clone()).collect()
    };
    let mut seen = 0;
    for section in ui.state().pages.clone() {
        go_to(&mut ui, &section);
        open_entries(&mut ui);
        for node in ui.root().children_recursive() {
            let label = node.accesskit_node().label().unwrap_or_default();
            let is_path = label.contains('.') && paths(&ui).contains(&label);
            assert!(!is_path, "{section}: {label}");
        }
        let settings = ui.state().schema.editable().map(|opt| opt.path.clone());
        let here: Vec<_> = settings
            .filter(|path| {
                sidebar::page(path.split('.').next().unwrap(), &ui.state().sections) == section
            })
            .filter(|path| !own_pages.contains(&path.as_str()) && path != "input.device")
            .collect();
        for path in here {
            let names = named(&ui, &path);
            assert_eq!(names.len(), 1, "{path}");
            let focus = egui::accesskit::Action::Focus;
            let name = names[0].accesskit_node();
            assert!(name.data().supports_action(focus), "{path}");
            seen += 1;
        }
    }
    assert!(seen > 200, "{seen}");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look11_names_outside_plain_rows_tell_their_path() {
    let (_temp, _store, mut ui) = managed(FILLED);
    ui.set_size(egui::vec2(960.0, 9000.0));
    ui.state_mut().monitors = vec![monitor("DP-1", 0)];
    ui.state_mut().groups.open_all();
    for (section, path) in [
        ("output", "output.DP-1.scale"),
        ("animation", "animation.windows_in.enabled"),
        ("animation", "animation.springs.\"my jump\".stiffness"),
        ("effects", "effects.preset.mine.shader"),
        ("effects", "effects.pool.some.kind"),
        ("effects", "effects.pool.some.selection"),
        ("effects", "effects.pool.some.choose"),
        ("window_rule", "window_rule[].match.app_id"),
    ] {
        go_to(&mut ui, section);
        open_entries(&mut ui);
        assert_eq!(named(&ui, path).len(), 1, "{path}");
        named(&ui, path)[0].hover();
        wait(&mut ui);
        assert_eq!(paths_in_sight(&ui, path), 1, "{path}");
        move_away(&mut ui);
    }
    // The heading of this group is the name of the setting.
    go_to(&mut ui, "input");
    let heading = ui.get_by_role_and_label(Role::Button, "Settings per device");
    let description = heading
        .accesskit_node()
        .data()
        .description()
        .map(str::to_owned);
    assert!(description.unwrap().ends_with("\ninput.device"));
    heading.hover();
    wait(&mut ui);
    assert_eq!(paths_in_sight(&ui, "input.device"), 1);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look11_paths_can_be_seen_before_the_setup() {
    let (_temp, _store, mut ui) = managed("");
    ui.state_mut().status = Status::Foreign;
    go_to(&mut ui, "layout");
    named(&ui, "layout.gap")[0].hover();
    wait(&mut ui);
    assert_eq!(paths_in_sight(&ui, "layout.gap"), 1);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look11_a_search_for_a_path_finds_its_setting() {
    let (_temp, _store, mut ui) = managed("");
    ui.set_size(egui::vec2(960.0, 9000.0));
    let settings = ui.state().schema.editable();
    let paths: Vec<_> = settings.map(|opt| opt.path.clone()).collect();
    for path in paths.iter().filter(|path| path.contains("blur")) {
        ui.state_mut().search = path.clone();
        ui.run();
        assert_eq!(named(&ui, path).len(), 1, "{path}");
    }
}
