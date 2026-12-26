//! Choosing and creating curves from the menu of a setting (LOOK-09, UI-014).

use std::time::Duration;

use eframe::egui::accesskit::Role;
use eframe::egui::{self, Key};
use egui_kittest::Harness;
use egui_kittest::kittest::{By, NodeT, Queryable};
use umbriel_config_core::store::Store;
use umbriel_config_core::{curves, value};

use super::App;
use super::tests::{managed_with, owned, settle, wrapped_umbriel};

type Window = Harness<'static, App>;

const HEADINGS: [&str; 3] = ["Built-in curves", "Custom curves", "Custom springs"];

fn open(config: &str, search: &str) -> (tempfile::TempDir, Store, Window) {
    let temp = tempfile::tempdir().unwrap();
    // With live preview, which must not refuse a curve that is not saved yet. The script keeps
    // previews away from the running compositor, and refuses what is not in the saved file.
    let body = "if [ \"$1\" = config ]; then\n\
                  case \"$2\" in\n\
                    set) case \"$4\" in *silk*|*jump*) exit 1;; esac; exit 0;;\n\
                    unset) exit 0;;\n\
                  esac\n\
                fi";
    let umbriel = wrapped_umbriel(&temp, body, Duration::from_secs(10));
    let (store, mut ui) = managed_with(&temp, config, umbriel, true);
    ui.state_mut().section = "animation".into();
    ui.state_mut().search = search.into();
    ui.run();
    (temp, store, ui)
}

fn open_menu(ui: &mut Window, setting: &str) {
    ui.get_by_role_and_label(Role::ComboBox, setting).click();
    ui.run();
}

fn choose(ui: &mut Window, entry: &str) {
    let entry = By::new().label(entry).role(Role::Button);
    ui.get(entry.clone()).scroll_to_me();
    ui.run();
    ui.get(entry).click();
    ui.run();
}

fn type_name(ui: &mut Window, name: &str) {
    ui.event(egui::Event::Text(name.into()));
    ui.run();
}

fn chosen(ui: &Window) -> Option<String> {
    let value = owned(ui, &["animation", "curve"])?;
    Some(value.as_str()?.to_owned())
}

/// What the closed menu of this setting shows.
fn shown(ui: &Window, setting: &str) -> String {
    let menu = ui.get_by_role_and_label(Role::ComboBox, setting);
    menu.accesskit_node().value().unwrap_or_default()
}

/// The headings and entries of the open menu, from top to bottom.
fn menu_entries(ui: &Window) -> Vec<String> {
    let first = ui.get_by_role_and_label(Role::Heading, HEADINGS[0]).rect();
    let mut found: Vec<_> = ui
        .root()
        .children_recursive()
        .filter(|node| {
            // Only then does a node have a place.
            if !matches!(node.accesskit_node().role(), Role::Heading | Role::Button) {
                return false;
            }
            let rect = node.rect();
            (rect.left() - first.left()).abs() < 12.0 && rect.top() >= first.top()
        })
        .map(|node| {
            let label = node.accesskit_node().label().unwrap_or_default();
            (node.rect().top(), label)
        })
        .collect();
    found.sort_by(|a, b| a.0.total_cmp(&b.0));
    found.into_iter().map(|(_, label)| label).collect()
}

fn assert_in_view(ui: &Window, label: &str) {
    let rect = ui.get_by_label(label).rect();
    let window = ui.ctx.content_rect();
    assert!(window.contains_rect(rect), "{label}: {rect:?}");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_menu_has_groups_and_leaves_out_empty_ones() {
    let (_temp, _store, mut ui) = open("[animation]\ncurve = \"easeout\"\n", "animation.curve");
    open_menu(&mut ui, "Default curve");
    ui.get_by_role_and_label(Role::Heading, "Built-in curves");
    for empty in &HEADINGS[1..] {
        assert!(ui.query_by_label(empty).is_none(), "{empty}");
    }
    assert!(ui.query_by_label("Custom…").is_none());
    ui.key_press(Key::Escape);
    ui.run();

    // Neither of these is saved.
    let table = &mut ui.state_mut().loaded.owned;
    curves::set_bezier(table, "silk", curves::DEFAULT_BEZIER);
    curves::set_spring(table, "jump", curves::DEFAULT_SPRING);
    ui.run();
    open_menu(&mut ui, "Default curve");
    let entries = menu_entries(&ui);
    let end = [
        "Custom curves",
        "silk",
        "Custom springs",
        "jump",
        "Create curve…",
        "Create spring…",
    ];
    assert!(entries.ends_with(&end.map(str::to_owned)), "{entries:?}");
    assert_eq!(entries[0], "Built-in curves");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_every_curve_setting_has_the_grouped_menu() {
    let (_temp, _store, mut ui) = open("[layout]\ngap = 3\n", "");
    let schema = ui.state().schema.clone();
    let settings = schema.options.iter();
    let settings: Vec<_> = settings
        .filter(|opt| opt.format.as_deref() == Some("curve"))
        .collect();
    assert!(settings.len() >= 15);
    for opt in settings {
        let table = &mut ui.state_mut().loaded.owned;
        value::set(table, &opt.segments(), "linear".into());
        ui.state_mut().search = opt.path.clone();
        ui.run();
        let name = ui.state().text.setting(&opt.path).0;
        open_menu(&mut ui, &name);
        ui.get_by_role_and_label(Role::Heading, "Built-in curves");
        ui.get_by_label("Create curve…");
        ui.get_by_label("Create spring…");
        ui.key_press(Key::Escape);
        ui.run();
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_curves_of_another_file_are_in_their_group() {
    let (_temp, _store, mut ui) = open("[animation]\ncurve = \"easeout\"\n", "animation.curve");
    // As if another file had set them: in effect, but not among the app's own values.
    let table = &mut ui.state_mut().loaded.effective;
    curves::set_bezier(table, "theirs", curves::DEFAULT_BEZIER);
    curves::set_spring(table, "their_spring", curves::DEFAULT_SPRING);
    ui.run();
    open_menu(&mut ui, "Default curve");
    let entries = menu_entries(&ui);
    let place = |label: &str| entries.iter().position(|e| e == label).expect(label);
    assert_eq!(place("theirs"), place("Custom curves") + 1);
    assert_eq!(place("their_spring"), place("Custom springs") + 1);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_a_new_curve_is_chosen_and_its_editor_is_in_view() {
    for (entry, title, label, name) in [
        (
            "Create curve…",
            "New curve",
            "First control handle for silk",
            "silk",
        ),
        ("Create spring…", "New spring", "Stiffness", "jump"),
    ] {
        // The search leaves out the editors, which are far down the page.
        let (_temp, store, mut ui) = open("[animation]\ncurve = \"easeout\"\n", "animation.curve");
        ui.set_size(egui::vec2(1000.0, 700.0));
        ui.run();
        open_menu(&mut ui, "Default curve");
        choose(&mut ui, entry);
        ui.get_by_label(title);
        type_name(&mut ui, name);
        ui.get_by_label("Add").click();
        settle(&mut ui);

        assert_eq!(chosen(&ui).as_deref(), Some(name));
        assert!(ui.query_by_label(title).is_none());
        assert!(ui.state().message.is_empty(), "{}", ui.state().message);
        let button = format!("Hide curve “{name}”");
        assert_in_view(&ui, &button);
        if name == "silk" {
            assert_in_view(&ui, label);
        } else {
            let slider = ui.get_by_role_and_label(Role::Slider, label).rect();
            assert!(ui.ctx.content_rect().contains_rect(slider));
        }
        assert!(ui.get_by_label(&button).accesskit_node().is_focused());

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        let saved = store.load().unwrap().owned;
        assert_eq!(saved["animation"]["curve"].as_str(), Some(name));
        let table = if name == "silk" { "beziers" } else { "springs" };
        assert!(saved["animation"][table].get(name).is_some());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_a_new_curve_follows_the_name_rules() {
    let config = "[animation]\ncurve = \"easeout\"\n\
                  [animation.beziers]\nsilk = [0.25, 0.1, 0.25, 1.0]\n";
    let (_temp, _store, mut ui) = open(config, "animation.curve");
    for entry in ["Create curve…", "Create spring…"] {
        open_menu(&mut ui, "Default curve");
        choose(&mut ui, entry);
        assert!(ui.get_by_label("Add").accesskit_node().is_disabled());
        type_name(&mut ui, "SILK");
        ui.get_by_label("A curve or spring with that name already exists.");
        assert!(ui.get_by_label("Add").accesskit_node().is_disabled());
        ui.key_press(Key::Enter);
        ui.run();
        assert!(!ui.state().dirty());
        ui.get_by_label("Cancel").click();
        ui.run();
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_cancelling_creates_nothing_and_keeps_the_choice() {
    let (_temp, _store, mut ui) = open("[animation]\ncurve = \"easeout\"\n", "animation.curve");
    for escape in [false, true] {
        open_menu(&mut ui, "Default curve");
        choose(&mut ui, "Create curve…");
        type_name(&mut ui, "silk");
        if escape {
            ui.key_press(Key::Escape);
        } else {
            ui.get_by_label("Cancel").click();
        }
        ui.run();
        assert!(ui.query_by_label("New curve").is_none());
        assert!(!ui.state().dirty());
        assert_eq!(chosen(&ui).as_deref(), Some("easeout"));
        assert_eq!(ui.state().search, "animation.curve");
        let menu = ui.get_by_role_and_label(Role::ComboBox, "Default curve");
        assert!(menu.accesskit_node().is_focused(), "escape: {escape}");
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_a_directly_written_value_is_kept_and_shown() {
    for written in ["0.2,0.8,0.3,1.0", "spring:0.8,300", "easeinquad"] {
        let config = format!("[animation]\ncurve = \"{written}\"\n");
        let (_temp, _store, mut ui) = open(&config, "animation.curve");
        assert_eq!(shown(&ui, "Default curve"), written);
        let graph = ui.get_by_label("Curve graph for Default curve").rect();
        let drawn = ui.output().shapes.iter().any(|clipped| {
            matches!(&clipped.shape, egui::Shape::Path(path)
                if path.points.len() > 40 && path.points.iter().all(|p| graph.contains(*p)))
        });
        assert!(drawn, "{written} is drawn");
        open_menu(&mut ui, "Default curve");
        // Choosing it again is no change.
        choose(&mut ui, written);
        assert!(!ui.state().dirty());
        assert_eq!(chosen(&ui).as_deref(), Some(written));
        open_menu(&mut ui, "Default curve");
        choose(&mut ui, "Goes a little too far");
        assert_eq!(chosen(&ui).as_deref(), Some("overshoot"));
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_another_spelling_shows_the_curve_it_means_and_is_kept() {
    let curve = "[animation.beziers]\nsilk = [0.25, 0.1, 0.25, 1.0]\n";
    for (written, name) in [("Silk", "silk"), ("over-shoot", "Goes a little too far")] {
        let config = format!("[animation]\ncurve = \"{written}\"\n{curve}");
        let (_temp, _store, mut ui) = open(&config, "animation.curve");
        assert_eq!(shown(&ui, "Default curve"), name);
        open_menu(&mut ui, "Default curve");
        assert!(ui.query_by_label(written).is_none());
        choose(&mut ui, name);
        assert_eq!(chosen(&ui).as_deref(), Some(written));
        assert!(!ui.state().dirty());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_a_built_in_curve_is_not_mistaken_for_a_custom_one_with_its_name() {
    // `ease-out` means the built-in curve: custom names ignore only the case of letters.
    let written = "ease-out";
    for (table, name, shape) in [
        ("beziers", "easeout", "[0.9, 0.0, 1.0, 0.1]"),
        ("beziers", "EaseOut", "[0.9, 0.0, 1.0, 0.1]"),
        ("springs", "easeout", "{ stiffness = 300.0, damping = 0.8 }"),
    ] {
        let config =
            format!("[animation]\ncurve = \"{written}\"\n[animation.{table}]\n{name} = {shape}\n");
        let (_temp, _store, mut ui) = open(&config, "animation.curve");
        assert_eq!(shown(&ui, "Default curve"), written, "{table} {name}");
        open_menu(&mut ui, "Default curve");
        let entry = ui.get_by_role_and_label(Role::Button, written).rect();
        let heading = ui.get_by_role_and_label(Role::Heading, HEADINGS[0]).rect();
        assert!(entry.bottom() <= heading.top(), "{written} comes first");
        choose(&mut ui, written);
        assert!(!ui.state().dirty());

        open_menu(&mut ui, "Default curve");
        choose(&mut ui, name);
        assert_eq!(chosen(&ui).as_deref(), Some(name));
        assert_eq!(shown(&ui, "Default curve"), name);
        assert!(ui.state().dirty());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_a_curve_can_be_created_with_the_keyboard() {
    let (_temp, _store, mut ui) = open("[animation]\ncurve = \"easeout\"\n", "animation.curve");
    ui.get_by_role_and_label(Role::ComboBox, "Default curve")
        .focus();
    ui.run();
    ui.key_press(Key::Enter);
    ui.run();
    let mut steps = 0;
    while !ui
        .get_by_label("Create curve…")
        .accesskit_node()
        .is_focused()
    {
        ui.key_press(Key::Tab);
        ui.run();
        steps += 1;
        assert!(steps < 60, "the entry can be reached");
    }
    ui.key_press(Key::Enter);
    ui.run();
    assert!(ui.query_by_label("Create curve…").is_none(), "menu closed");
    type_name(&mut ui, "silk");
    ui.key_press(Key::Enter);
    settle(&mut ui);
    assert_eq!(chosen(&ui).as_deref(), Some("silk"));
    let button = ui.get_by_label("Hide curve “silk”");
    assert!(button.accesskit_node().is_focused());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look09_other_settings_keep_typing_a_value() {
    let (_temp, _store, mut ui) = open("[input.cursor]\ntheme = \"Mine\"\n", "input.cursor.theme");
    ui.get_by_role(Role::ComboBox).click();
    ui.run();
    ui.get_by_label("Custom…");
    assert!(ui.query_by_label("Create curve…").is_none());
}
