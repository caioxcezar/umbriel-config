//! The editor of custom pointer acceleration (LOOK-08).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use umbriel_config_core::acceleration::Acceleration;

use super::tests::{closes, managed, settle};
use super::*;

type Window = Harness<'static, App>;

const CUSTOM: &str = "custom 0.2 0.0 0.5 1.0 2.0";

/// Shows one setting with this value, or without one.
fn open_as(section: &str, value: Option<&str>) -> (tempfile::TempDir, Store, Window) {
    let line = value.map_or(String::new(), |value| {
        format!("accel_profile = {value:?}\n")
    });
    let (temp, store, mut ui) = managed(&format!("[input.{section}]\n{line}"));
    ui.set_size(egui::vec2(960.0, 6000.0));
    ui.state_mut().section = "input".into();
    ui.run();
    (temp, store, ui)
}

fn open(value: &str) -> (tempfile::TempDir, Store, Window) {
    open_as("mouse", Some(value))
}

fn value_of(ui: &Window, section: &str) -> Option<String> {
    let path = ["input", section, "accel_profile"].map(str::to_owned);
    let value = value::get(&ui.state().loaded.owned, &path)?;
    value.as_str().map(str::to_owned)
}

fn mouse(ui: &Window) -> String {
    value_of(ui, "mouse").unwrap()
}

fn points(ui: &Window) -> Vec<f64> {
    Acceleration::parse(&mouse(ui)).unwrap().points
}

fn click(ui: &mut Window, button: &str) {
    ui.get_by_role_and_label(Role::Button, button).click();
    ui.run();
}

fn choose(ui: &mut Window, menu: &str, choice: &str) {
    ui.get_by_role_and_label(Role::ComboBox, menu).click();
    ui.run();
    click(ui, choice);
}

fn shows(ui: &Window, label: &str) -> bool {
    ui.query_all_by_label(label).next().is_some()
}

fn graph(setting: &str) -> String {
    format!("Graph of pointer speed against hand speed for {setting}")
}

fn point(number: usize) -> String {
    format!("Mouse acceleration, pointer speed at point {number}")
}

/// Types into a number box without leaving it.
fn type_number(ui: &mut Window, name: &str, text: &str) {
    ui.get_by_role_and_label(Role::SpinButton, name).focus();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
}

fn enter(ui: &mut Window, name: &str, text: &str) {
    type_number(ui, name, text);
    ui.key_press(egui::Key::Enter);
    ui.run();
}

fn press(ui: &mut Window, pos: egui::Pos2, pressed: bool) {
    ui.event(egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: egui::Modifiers::NONE,
    });
    ui.run();
}

/// Holds a point of the graph and moves the pointer by this much.
fn grab(ui: &mut Window, number: usize, by: egui::Vec2) -> egui::Pos2 {
    let name = point(number);
    let grip = ui.get_by_role_and_label(Role::Image, &name);
    let start = grip.rect().center();
    ui.event(egui::Event::PointerMoved(start));
    ui.run();
    press(ui, start, true);
    ui.event(egui::Event::PointerMoved(start + by));
    ui.run();
    start + by
}

fn drag(ui: &mut Window, number: usize, by: egui::Vec2) {
    let end = grab(ui, number, by);
    press(ui, end, false);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_custom_opens_the_graph_for_mouse_and_touchpad() {
    for (section, name) in [
        ("mouse", "Mouse acceleration"),
        ("touchpad", "Touchpad acceleration"),
    ] {
        let (_temp, store, mut ui) = open_as(section, Some("adaptive"));
        assert!(!shows(&ui, &graph(name)));
        choose(&mut ui, name, "Custom…");
        assert!(shows(&ui, &graph(name)), "{name}");

        // Opening it changes nothing.
        assert_eq!(value_of(&ui, section).as_deref(), Some("adaptive"));
        assert!(!ui.state().dirty());

        // It starts from a valid curve, which can be used as it is.
        click(&mut ui, "Use this curve");
        assert_eq!(
            value_of(&ui, section).as_deref(),
            Some("custom 1 0 1 2 3 4")
        );
        assert!(shows(&ui, &graph(name)) && !shows(&ui, "Use this curve"));
        click(&mut ui, "Save");
        settle(&mut ui);
        let saved = store.load().unwrap().owned;
        assert_eq!(
            saved["input"][section]["accel_profile"],
            "custom 1 0 1 2 3 4".into()
        );

        choose(&mut ui, name, "Custom…");
        assert!(!ui.state().dirty());
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_device_has_the_same_editor() {
    let config = format!("[[input.device]]\nname = \"Mouse\"\naccel_profile = {CUSTOM:?}\n");
    let (_temp, store, mut ui) = managed(&config);
    ui.set_size(egui::vec2(960.0, 6000.0));
    ui.state_mut().section = "input".into();
    ui.run();
    click(&mut ui, "Settings per device");
    let summary = format!("Mouse: Pointer acceleration: {CUSTOM}");
    click(&mut ui, &format!("Edit {summary}"));
    assert!(shows(&ui, &graph("Pointer acceleration")));
    assert!(!ui.state().dirty());

    // Hiding the entry keeps an edit that is still open.
    let step = "Pointer acceleration, step between points";
    type_number(&mut ui, step, "0.5");
    click(&mut ui, &format!("Hide {summary}"));
    assert!(!shows(&ui, &graph("Pointer acceleration")));
    click(&mut ui, "Save");
    settle(&mut ui);
    let saved = store.load().unwrap().owned;
    let device = &saved["input"]["device"].as_array().unwrap()[0];
    assert_eq!(device["accel_profile"], "custom 0.5 0 0.5 1 2".into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_points_are_dragged_up_and_down_only() {
    let (_temp, _store, mut ui) = open(CUSTOM);
    // A click, or moving sideways, is no change. The numbers stay as they were written.
    drag(&mut ui, 2, egui::Vec2::ZERO);
    drag(&mut ui, 2, egui::vec2(40.0, 0.0));
    assert_eq!(mouse(&ui), CUSTOM);

    drag(&mut ui, 2, egui::vec2(25.0, -30.0));
    let new = Acceleration::parse(&mouse(&ui)).unwrap();
    assert_eq!(new.step, 0.2);
    assert!(new.points[1] > 0.5, "{new}");
    assert_eq!(
        [new.points[0], new.points[2], new.points[3]],
        [0.0, 1.0, 2.0]
    );

    // Far below the graph, it ends at zero.
    drag(&mut ui, 3, egui::vec2(0.0, 900.0));
    assert_eq!(points(&ui)[2], 0.0);
}

/// What the graph for the mouse draws.
struct Drawn {
    /// The corners of the curve.
    curve: Vec<egui::Pos2>,
    /// The centers of the points.
    dots: Vec<egui::Pos2>,
    /// The dashes of the reference line, from left to right.
    dashes: Vec<[egui::Pos2; 2]>,
}

fn drawn(ui: &Window) -> Drawn {
    let area = ui.get_by_label(&graph("Mouse acceleration")).rect();
    let inside = |points: &[egui::Pos2]| points.iter().all(|p| area.expand(1.0).contains(*p));
    let (mut curves, mut dots, mut dashes) = (vec![], vec![], vec![]);
    for clipped in &ui.output().shapes {
        match &clipped.shape {
            egui::Shape::Path(path) if !path.closed && inside(&path.points) => {
                curves.push(path.points.clone());
            }
            egui::Shape::Circle(circle) if inside(&[circle.center]) => dots.push(circle.center),
            // The axes are level or upright.
            egui::Shape::LineSegment { points, .. }
                if inside(points) && points[0].x != points[1].x && points[0].y != points[1].y =>
            {
                dashes.push(*points);
            }
            _ => {}
        }
    }
    assert_eq!(curves.len(), 1, "one curve");
    Drawn {
        curve: curves.remove(0),
        dots,
        dashes,
    }
}

#[track_caller]
fn assert_near(a: egui::Pos2, b: egui::Pos2) {
    assert!(a.distance(b) < 0.5, "{a:?} is not at {b:?}");
}

/// The dashes go straight from one place to the other, with gaps.
#[track_caller]
fn assert_dashed(dashes: &[[egui::Pos2; 2]], from: egui::Pos2, to: egui::Pos2) {
    assert!(dashes.len() > 5, "{} dashes", dashes.len());
    assert_near(dashes[0][0], from);
    // The line may end in a gap.
    assert!(dashes[dashes.len() - 1][1].distance(to) < 6.0);
    for end in dashes.iter().flatten() {
        let part = (end.x - from.x) / (to.x - from.x);
        assert_near(*end, from + part * (to - from));
    }
    assert!(dashes.windows(2).all(|pair| pair[1][0].x > pair[0][1].x));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_graph_draws_the_curve_and_a_steady_line() {
    // The second is a steady curve, and the last does not start at zero.
    for value in [
        "custom 1 0 3 1 2",
        "custom 1 0 1 2 3",
        "custom 0.5 0 3 1 2",
        "custom 2 1 3 0 2",
    ] {
        let (_temp, _store, ui) = open(value);
        let Acceleration { step, points } = Acceleration::parse(value).unwrap();
        let drawn = drawn(&ui);
        assert_eq!(drawn.curve.len(), points.len(), "{value}");
        assert_eq!(drawn.dots, drawn.curve, "{value}");

        // Two points of the curve with different speeds give the scale.
        let (a, b) = (drawn.curve[0], drawn.curve[1]);
        let unit = (b.y - a.y) / (points[1] - points[0]) as f32;
        assert!(unit < 0.0, "faster is higher");
        let zero = a.y - points[0] as f32 * unit;
        // Where the pointer has this speed while the hand has the speed of point `i`.
        let place = |i: usize, speed: f64| {
            egui::pos2(a.x + i as f32 * (b.x - a.x), zero + speed as f32 * unit)
        };
        for (i, speed) in points.iter().enumerate() {
            assert_near(drawn.curve[i], place(i, *speed));
        }
        let last = points.len() - 1;
        assert_dashed(
            &drawn.dashes,
            place(0, 0.0),
            place(last, last as f64 * step),
        );
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_drawn_curve_follows_a_held_point() {
    let (_temp, _store, mut ui) = open("custom 1 0 3 1 2");
    let before = drawn(&ui);
    grab(&mut ui, 4, egui::vec2(0.0, -20.0));
    let held = drawn(&ui);
    assert_eq!(held.curve[..3], before.curve[..3]);
    assert_near(held.curve[3], before.curve[3] - egui::vec2(0.0, 20.0));
    assert_eq!(held.dots, held.curve);
    assert_eq!(held.dashes, before.dashes);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_numbers_are_exact_and_stay_valid() {
    let (_temp, store, mut ui) = open(CUSTOM);
    let step = "Mouse acceleration, step between points";
    enter(&mut ui, step, "0.35");
    enter(&mut ui, &point(2), "0.725");
    assert_eq!(mouse(&ui), "custom 0.35 0 0.725 1 2");

    for (text, step_after, point_after) in
        [("0", 0.001, 0.0), ("-3", 0.001, 0.0), ("1e9", 1e4, 1e4)]
    {
        enter(&mut ui, step, text);
        enter(&mut ui, &point(1), text);
        let new = Acceleration::parse(&mouse(&ui)).unwrap();
        assert_eq!((new.step, new.points[0]), (step_after, point_after));
        click(&mut ui, "Save");
        settle(&mut ui);
        let saved = store.load().unwrap().owned;
        assert_eq!(
            saved["input"]["mouse"]["accel_profile"],
            mouse(&ui).as_str().into()
        );
    }
    enter(&mut ui, step, "words");
    assert_eq!(Acceleration::parse(&mouse(&ui)).unwrap().step, 1e4);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_points_are_added_and_removed() {
    let (_temp, _store, mut ui) = open("custom 0.2 0 0.5 1");
    let add = "Add point to Mouse acceleration";
    let remove = "Remove last point from Mouse acceleration";
    click(&mut ui, add);
    assert_eq!(mouse(&ui), "custom 0.2 0 0.5 1 1.5");
    click(&mut ui, remove);
    click(&mut ui, remove);
    assert_eq!(mouse(&ui), "custom 0.2 0 0.5");
    // Umbriel needs two, and libinput takes 64.
    let disabled = |ui: &Window, name| {
        let button = ui.get_by_role_and_label(Role::Button, name);
        button.accesskit_node().is_disabled()
    };
    assert!(disabled(&ui, remove) && !disabled(&ui, add));
    let full = format!("custom 0.2{}", " 1".repeat(64));
    let (_temp, _store, ui) = open(&full);
    assert!(disabled(&ui, add) && !disabled(&ui, remove));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_editing_the_first_curve_puts_it_in_use() {
    let (_temp, _store, mut ui) = open("flat");
    choose(&mut ui, "Mouse acceleration", "Custom…");
    drag(&mut ui, 5, egui::vec2(0.0, 20.0));
    let new = points(&ui);
    assert!(new[4] < 4.0 && new[..4] == [0.0, 1.0, 2.0, 3.0], "{new:?}");

    // Another profile closes the editor, also when it was only looked at.
    choose(&mut ui, "Mouse acceleration", "Steady");
    assert_eq!(mouse(&ui), "flat");
    assert!(!shows(&ui, &graph("Mouse acceleration")));
    choose(&mut ui, "Mouse acceleration", "Custom…");
    choose(&mut ui, "Mouse acceleration", "Steady");
    assert!(!shows(&ui, &graph("Mouse acceleration")));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_unfinished_edits_are_kept_or_dropped() {
    // Another section finishes the edit.
    let (_temp, _store, mut ui) = open(CUSTOM);
    type_number(&mut ui, &point(4), "3");
    assert_eq!(mouse(&ui), CUSTOM);
    let layout = ui.state().text.section("layout").0;
    ui.get_by_label_contains(&layout).click();
    ui.run();
    assert_eq!(mouse(&ui), "custom 0.2 0 0.5 1 3");

    // Discard drops it for good.
    click(&mut ui, "Discard");
    settle(&mut ui);
    ui.state_mut().section = "input".into();
    ui.run();
    assert_eq!(mouse(&ui), CUSTOM);
    assert!(!ui.state().dirty());

    // Closing asks about a point that is still held.
    grab(&mut ui, 4, egui::vec2(0.0, 30.0));
    assert_eq!(mouse(&ui), CUSTOM);
    ui.input_mut()
        .viewports
        .entry(egui::ViewportId::ROOT)
        .or_default()
        .events
        .push(egui::ViewportEvent::Close);
    assert!(!closes(&mut ui));
    assert!(points(&ui)[3] < 2.0);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_values_the_graph_cannot_show_stay_as_text() {
    let (_temp, _store, mut ui) = open("flat");
    let path = ["input", "mouse", "accel_profile"].map(str::to_owned);
    // As a newer Umbriel may accept.
    let newer = "custom 0.2 smooth 1";
    value::set(&mut ui.state_mut().loaded.owned, &path, newer.into());
    ui.run();
    assert_eq!(mouse(&ui), newer);
    assert!(!shows(&ui, &graph("Mouse acceleration")));

    choose(&mut ui, "Mouse acceleration", "Custom…");
    let field = ui.get_by_role_and_label(Role::TextInput, "Mouse acceleration");
    assert_eq!(field.accesskit_node().value().as_deref(), Some(newer));
    field.click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text("custom 1 0 2".into()));
    ui.key_press(egui::Key::Enter);
    ui.run();
    assert_eq!(mouse(&ui), "custom 1 0 2");
    assert!(shows(&ui, &graph("Mouse acceleration")));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look08_menu_offers_no_animation_curves() {
    let config = "[animation.beziers]\nsilk = [0.1, 0.2, 0.3, 0.4]\n\
        [input.mouse]\naccel_profile = \"flat\"\n";
    let (_temp, _store, mut ui) = managed(config);
    ui.state_mut().search = "input.mouse.accel_profile".into();
    ui.run();
    let before: Vec<_> = buttons(&ui);
    ui.get_by_role_and_label(Role::ComboBox, "Mouse acceleration")
        .click();
    ui.run();
    let mut offered = buttons(&ui);
    offered.retain(|label| !before.contains(label));
    assert_eq!(offered, ["Steady", "Speeds up", "Custom…"]);
}

fn buttons(ui: &Window) -> Vec<String> {
    ui.query_all_by_role(Role::Button)
        .filter_map(|node| node.accesskit_node().label())
        .collect()
}
