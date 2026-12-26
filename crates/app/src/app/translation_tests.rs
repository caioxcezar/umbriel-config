//! Shows the pages of the app in every language and measures the text (I18N-001).

use std::collections::BTreeSet;

use eframe::egui::accesskit::Role;
use eframe::egui::epaint::{ClippedShape, Shape};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use umbriel_config_core::action::Call;

use super::tests::{close_window, made_up_session, managed, monitor, settings, settle};
use super::*;

type Window = Harness<'static, App>;

/// The size the window opens with, but higher, so that nothing is scrolled out of sight.
const WIDTH: f32 = 960.0;
const HEIGHT: f32 = 20_000.0;

/// Opens a managed configuration in this language.
fn open(language: &'static str, store: &Store) -> Window {
    let store = store.clone();
    let mut ui = Harness::builder()
        .with_size([WIDTH, HEIGHT])
        .build_eframe(move |cc| {
            sidebar::install_icons(&cc.egui_ctx);
            let settings = settings(&store);
            let text = Text::new(language);
            App::new(Umbriel::default(), store, settings, false, text).unwrap()
        });
    made_up_session(ui.state_mut());
    ui.state_mut().show_made_up_update();
    // Names of installed fonts and themes can be in any script too.
    let app = ui.state_mut();
    app.installed = Rc::new(Installed {
        fonts: ["Inter", "Noto Sans Light"].map(str::to_owned).to_vec(),
        pointer_themes: vec![("capitaine-cursors".into(), "Capitaine Cursors".into())],
        ..(*app.installed).clone()
    });
    ui.state_mut().monitors = vec![monitor("DP-1", 0)];
    ui.state_mut().groups.open_all();
    ui
}

/// A text that is painted.
struct Painted {
    text: String,
    /// The place of each line. A text that wraps may begin in the middle of its first line.
    lines: Vec<egui::Rect>,
    /// The area it may be painted in.
    clip: egui::Rect,
    shortened: bool,
}

fn painted(shapes: &[ClippedShape]) -> Vec<Painted> {
    fn add(shape: &Shape, clip: egui::Rect, found: &mut Vec<Painted>) {
        match shape {
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| add(shape, clip, found)),
            Shape::Text(text) if !text.galley.text().trim().is_empty() => {
                let rows = text.galley.rows.iter().filter(|row| !row.glyphs.is_empty());
                let place = |row: &egui::epaint::text::PlacedRow| {
                    let left = row.glyphs[0].pos.x;
                    let mut line = row.rect().translate(text.pos.to_vec2());
                    line.min.x = text.pos.x + row.pos.x + left;
                    line
                };
                found.push(Painted {
                    text: text.galley.text().to_owned(),
                    lines: rows.map(place).collect(),
                    clip,
                    shortened: text.galley.elided,
                });
            }
            _ => {}
        }
    }
    let mut found = Vec::new();
    for shape in shapes {
        add(&shape.shape, shape.clip_rect, &mut found);
    }
    found
}

/// Texts that are cut off, or painted over each other. What a menu or question covers is not counted.
fn problems(ui: &Window, covered: bool) -> BTreeSet<String> {
    let texts = painted(&ui.output().shapes);
    let mut found = BTreeSet::new();
    for (i, one) in texts.iter().enumerate() {
        let text = &one.text;
        if one.shortened {
            found.insert(format!("shortened: {text}"));
        }
        let (left, right) = (one.clip.left(), one.clip.right().min(WIDTH));
        if one
            .lines
            .iter()
            .any(|l| l.left() < left - 1.0 || l.right() > right + 1.0)
        {
            found.insert(format!("cut off: {text}"));
        }
        for other in texts[..i].iter().filter(|_| !covered) {
            let crosses = |a: &egui::Rect, b: &egui::Rect| {
                a.shrink(1.5).intersect(b.shrink(1.5)).is_positive()
            };
            if one
                .lines
                .iter()
                .any(|a| other.lines.iter().any(|b| crosses(a, b)))
            {
                found.insert(format!("overlapping: {text} / {}", other.text));
            }
        }
    }
    found
}

/// Collects the problems of everything a test shows.
struct Check {
    ui: Window,
    found: BTreeSet<String>,
}

impl Check {
    fn new(language: &'static str, store: &Store) -> Self {
        let ui = open(language, store);
        let found = BTreeSet::new();
        Self { ui, found }
    }

    fn look(&mut self, covered: bool) {
        self.ui.run();
        let section = &self.ui.state().section;
        let new = problems(&self.ui, covered).into_iter();
        self.found
            .extend(new.map(|problem| format!("{section}: {problem}")));
    }

    fn show(&mut self, section: &str) {
        self.ui.state_mut().section = section.to_owned();
        self.look(false);
    }

    fn text(&self, id: &str) -> String {
        self.ui.state().text.get(id)
    }

    /// Clicks every button with one of these texts, whatever their variables are.
    fn press_all(&mut self, ids: &[&str]) {
        let variables = ["summary", "name", "chord", "date"].map(|name| (name, "\n"));
        let text = &self.ui.state().text;
        let beginnings: Vec<_> = ids
            .iter()
            .map(|id| {
                text.with(id, &variables)
                    .split('\n')
                    .next()
                    .unwrap()
                    .to_owned()
            })
            .collect();
        let mut pressed = 0;
        for node in self.ui.query_all_by_role(Role::Button) {
            let label = node.accesskit_node().label().unwrap_or_default();
            if beginnings.iter().any(|start| label.starts_with(start)) {
                node.click();
                pressed += 1;
            }
        }
        assert!(pressed > 0, "no button for {ids:?}");
        self.look(false);
    }

    fn press(&mut self, id: &str) {
        let label = self.text(id);
        self.ui.get_by_role_and_label(Role::Button, &label).click();
        settle(&mut self.ui);
        self.look(true);
    }

    /// Opens every menu of the page.
    fn open_menus(&mut self) {
        let count = self.ui.query_all_by_role(Role::ComboBox).count();
        for i in 0..count {
            let menu = self.ui.query_all_by_role(Role::ComboBox).nth(i);
            let menu = menu.expect("the page keeps its menus");
            if menu.accesskit_node().is_disabled() {
                continue;
            }
            menu.click();
            self.look(true);
            self.ui.key_press(egui::Key::Escape);
            self.ui.run();
        }
    }

    fn finish(self, language: &str) {
        let list: Vec<_> = self.found.into_iter().collect();
        assert!(list.is_empty(), "{language}:\n{}", list.join("\n"));
    }
}

fn languages() -> impl Iterator<Item = &'static str> {
    Text::languages()
        .map(|(language, _)| language)
        .filter(|language| *language != crate::text::tests::OTHER.0)
}

/// A value for every setting, with another choice in each round.
fn everything(schema: &Schema, round: usize) -> Table {
    let mut owned = Table::new();
    let value = |opt: &Opt| match opt.values.get(round % opt.values.len().max(1)) {
        Some(choice) if opt.kind == "enum" => choice.as_str().into(),
        _ => control::initial(opt),
    };
    let known = |opt: &&Opt| control::kind(opt).is_some() && !opt.path.ends_with(".scroll_factor");
    for opt in schema.editable().filter(known) {
        value::set(&mut owned, &opt.segments(), value(opt));
    }
    for opt in schema.per_monitor().filter(known) {
        let mut path = opt.segments();
        path[1] = "DP-1".into();
        value::set(&mut owned, &path, value(opt));
    }
    for collection in COLLECTIONS {
        let mut entry = Table::new();
        for opt in schema.per_entry(collection).filter(known) {
            let path = opt.path.split_once("[].").unwrap().1;
            let path: Vec<_> = path.split('.').map(str::to_owned).collect();
            value::set(&mut entry, &path, value(opt));
        }
        let path: Vec<_> = collection.split('.').map(str::to_owned).collect();
        value::set(&mut owned, &path, vec![Value::from(entry)].into());
    }
    owned
}

const COLLECTIONS: [&str; 6] = [
    "window_rule",
    "layer_rule",
    "input.device",
    "workspace",
    "scratchpad",
    "security_context_rule",
];

#[test]
#[ignore = "needs the umbriel binary"]
fn lang01_text_of_settings_fits_in_every_language() {
    let (_temp, store, _) = managed("[layout]\ngap = 3\n");
    for language in languages() {
        let mut check = Check::new(language, &store);
        let schema = check.ui.state().schema.clone();
        let longest = schema.options.iter().filter(|opt| opt.kind == "enum");
        let rounds = longest.map(|opt| opt.values.len()).max().unwrap();
        for round in 0..rounds {
            check.ui.state_mut().loaded.owned = everything(&schema, round);
            for section in check.ui.state().pages.clone() {
                check.show(&section);
                let has_entries = COLLECTIONS
                    .iter()
                    .map(|collection| collection.split('.').next().unwrap())
                    .any(|holds| sidebar::page(holds, &check.ui.state().sections) == section);
                if round == 0 && has_entries {
                    check.press_all(&["list-expand-name"]);
                }
            }
        }
        check.finish(language);
    }
}

/// Values of external files are marked in the row, where others have their Reset button.
#[test]
#[ignore = "needs the umbriel binary"]
fn lang01_text_of_external_values_fits_in_every_language() {
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("external.toml");
    let external = "[hot_corners.top_left]\nenabled = true\naction = \"overview-toggle\"\n\
        delay_ms = 200\n\
        [environment]\nEDITOR = \"vim\"\n\
        [animation.beziers]\nmine = [0.1, 0.2, 0.3, 0.4]\n\
        [animation.springs]\nsoft = { stiffness = 200.0, damping = 20.0 }\n\
        [global_shortcuts.\"org.example.App\"]\ntoggle = \"\"\n";
    std::fs::write(&file, external).unwrap();
    let (_temp, store, _) = managed(&format!("[include]\nfiles = [{file:?}]\n"));
    for language in languages() {
        let mut check = Check::new(language, &store);
        let mark = check.text("set-elsewhere");
        for section in [
            "hot_corners",
            "environment",
            "animation",
            "global_shortcuts",
        ] {
            check.show(section);
            let marks = check.ui.query_all_by_label_contains(&mark).count();
            assert!(marks > 0, "{language}: no mark in {section}");
        }

        // Every setting, with each of its choices.
        let schema = check.ui.state().schema.clone();
        let longest = schema.options.iter().filter(|opt| opt.kind == "enum");
        let rounds = longest.map(|opt| opt.values.len()).max().unwrap();
        for round in 0..rounds {
            check.ui.state_mut().loaded.effective = everything(&schema, round);
            for section in check.ui.state().pages.clone() {
                check.show(&section);
            }
        }
        check.finish(language);
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang01_text_of_menus_fits_in_every_language() {
    let (_temp, store, _) = managed("[layout]\ngap = 3\n");
    for language in languages() {
        let mut check = Check::new(language, &store);
        for section in check.ui.state().pages.clone() {
            check.show(&section);
            check.open_menus();
        }
        check.finish(language);
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang01_text_of_actions_fits_in_every_language() {
    let (_temp, store, _) = managed("[layout]\ngap = 3\n");
    for language in languages() {
        let mut check = Check::new(language, &store);
        check.ui.state_mut().search = "hot_corners.top_left.action".into();
        let actions = check.ui.state().actions.clone();
        let mut shown = 0;
        for action in actions.iter() {
            let Some(text) = Call::new(action.clone()).text() else {
                continue;
            };
            let path = ["hot_corners", "top_left", "action"].map(str::to_owned);
            value::set(
                &mut check.ui.state_mut().loaded.owned,
                &path,
                text.as_str().into(),
            );
            check.look(false);
            shown += 1;
        }
        assert!(shown > 100, "{shown}");
        check.finish(language);
    }
}

#[test]
#[ignore = "needs the umbriel binary"]
fn lang01_text_of_editors_fits_in_every_language() {
    let config = "[keybinds]\n\"Mod+Q\" = \"window-close\"\n\
        [environment]\nEDITOR = \"vim\"\n\
        [input.mouse]\naccel_profile = \"custom 0.125 0 1000.125 2000.125 3000.125\"\n\
        [input.touchpad]\naccel_profile = \"flat\"\n\
        [[input.device]]\nname = \"Mouse\"\naccel_profile = \"custom 1 0 1\"\n\
        [animation]\ncurve = \"mine\"\n\
        [animation.beziers]\nmine = [0.1, 0.2, 0.3, 0.4]\n\
        [animation.springs]\nsoft = { stiffness = 200.0, damping = 20.0 }\n";
    let (_temp, store, _) = managed(config);
    for language in languages() {
        let mut check = Check::new(language, &store);
        check.show("keybinds");
        check.ui.get_by_label_contains("Mod+Q: ").click();
        check.look(false);
        check.press_all(&["shortcut-options"]);
        check.press_all(&["shortcuts-add"]);
        check.show("environment");
        check.press_all(&["env-add"]);
        check.show("input");
        check.press_all(&["list-expand-name"]);
        // A curve that is not used yet.
        let setting = |app: &App| app.text.setting("input.touchpad.accel_profile").0;
        let touchpad = setting(check.ui.state());
        let menu = check.ui.get_by_role_and_label(Role::ComboBox, &touchpad);
        menu.click();
        check.look(true);
        check.press("custom");
        check.look(false);
        check.ui.get_by_label(&check.text("accel-use"));
        check.show("global_shortcuts");
        check.press_all(&["app-shortcuts-add"]);
        check.show("effects");
        check.press_all(&["effects-custom-add"]);
        check.press_all(&["effects-pool-add"]);
        check.show("animation");
        check.press_all(&["curves-edit-name"]);
        check.press_all(&["curves-bezier-add"]);
        check.press_all(&["curves-spring-add"]);
        // The curve is in use, so removing it asks first.
        let remove = check
            .ui
            .state()
            .text
            .with("curves-remove-name", &[("name", "mine")]);
        check.ui.get_by_label(&remove).click();
        check.look(true);
        check
            .ui
            .get_by_label(&check.text("curves-remove-warning-title"));
        check.ui.key_press(egui::Key::Escape);
        check.look(false);
        // Making a curve or spring from the menu, with a name that is taken.
        for (entry, title) in [
            ("curves-create", "curves-new-title"),
            ("curves-create-spring", "curves-new-spring-title"),
        ] {
            check.show("animation");
            check.ui.state_mut().search = "animation.curve".into();
            check.look(false);
            let menu = check.ui.state().text.setting("animation.curve").0;
            let menu = check.ui.get_by_role_and_label(Role::ComboBox, &menu);
            menu.click();
            check.look(true);
            // The menu may be too long to show its end.
            check.ui.get_by_label(&check.text(entry)).scroll_to_me();
            check.ui.run();
            check.press(entry);
            check.ui.get_by_label(&check.text(title));
            check.ui.event(egui::Event::Text("soft".into()));
            check.look(true);
            check.ui.get_by_label(&check.text("curves-name-duplicate"));
            check.press("cancel");
        }
        check.finish(language);
    }
}

/// The way through the app, from setup to restoring a backup, by the texts of each language.
#[test]
#[ignore = "needs the umbriel binary"]
fn lang01_app_can_be_used_in_every_language() {
    for language in languages() {
        let temp = tempfile::tempdir().unwrap();
        let store = Store {
            config_dir: temp.path().join("config"),
            state_dir: temp.path().join("state"),
        };
        std::fs::create_dir_all(&store.config_dir).unwrap();
        std::fs::write(store.root(), "[layout]\ngap = 3\n").unwrap();
        let mut check = Check::new(language, &store);
        check.look(false);
        check.press("banner-foreign-button");
        check.press("setup-confirm");
        assert_eq!(store.status().unwrap(), Status::Managed);

        // A setting that asks for a restart, and one of a monitor, which asks to be kept.
        let gap = ["layout", "gap"].map(str::to_owned);
        let cards = ["drm", "ignored_devices"].map(str::to_owned);
        let scale = ["output", "Acme DP-1", "scale"].map(str::to_owned);
        let owned = &mut check.ui.state_mut().loaded.owned;
        value::set(owned, &gap, 9.into());
        value::set(owned, &cards, vec!["/dev/dri/card9"].into());
        value::set(owned, &scale, 2.0.into());
        check.look(false);
        assert!(!close_window(&mut check.ui));
        check.look(true);
        check.press("closing-stay");
        check.press("save");
        check.ui.get_by_label(&check.text("keep-title"));
        check.press("keep-confirm");
        assert_eq!(store.load().unwrap().owned["layout"]["gap"], 9.into());

        check.show(sidebar::APP_SETTINGS);
        check.open_menus();
        check.show(sidebar::ABOUT);
        check.show(sidebar::BACKUPS);
        check.press_all(&["backup-restore-name"]);
        check.ui.get_by_label(&check.text("restore-title"));
        check.press("restore-confirm");
        assert_eq!(store.load().unwrap().owned["layout"]["gap"], 3.into());
        check.finish(language);
    }
}
