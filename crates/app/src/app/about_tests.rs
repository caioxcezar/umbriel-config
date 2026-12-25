//! Tests of the page about this app and the dialog with its license (UI-017).

use std::fs;
use std::time::Duration;

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};

use super::tests::{close_window, scripted_umbriel, settings};
use super::*;

type Window = Harness<'static, App>;

const LICENSE_LINK: &str = "Read the Apache License 2.0";

/// Opens the page before the app manages the configuration. Needs no Umbriel: a script answers.
fn open_about(size: [f32; 2]) -> (tempfile::TempDir, Window) {
    let temp = tempfile::tempdir().unwrap();
    let store = Store {
        config_dir: temp.path().join("config"),
        state_dir: temp.path().join("state"),
    };
    fs::create_dir_all(&store.config_dir).unwrap();
    fs::write(store.root(), "[layout]\ngap = 3\n").unwrap();
    let schema = temp.path().join("schema.json");
    let newer = include_str!("../../../core/tests/data/newer-schema.json");
    fs::write(&schema, newer).unwrap();
    let script = format!(
        "#!/bin/sh\ncase \"$1 $2\" in\n'config schema') cat '{}';;\n*) exit 1;;\nesac\n",
        schema.display()
    );
    let umbriel = scripted_umbriel(&temp, &script, Duration::from_secs(5));
    let mut ui = Harness::builder().with_size(size).build_eframe(move |cc| {
        sidebar::install_icons(&cc.egui_ctx);
        let settings = settings(&store);
        App::new(umbriel, store, settings, false, Text::new("en-US")).unwrap()
    });
    assert_eq!(ui.state().status, Status::Foreign);
    ui.state_mut().section = sidebar::ABOUT.into();
    ui.run();
    (temp, ui)
}

fn open_license(ui: &mut Window) {
    ui.get_by_role_and_label(Role::Link, LICENSE_LINK).click();
    ui.run();
    ui.get_by_label("Close");
}

fn open_with_keyboard(ui: &mut Window) {
    ui.get_by_role_and_label(Role::Link, LICENSE_LINK).focus();
    ui.run();
    press(ui, egui::Key::Enter);
}

fn press(ui: &mut Window, key: egui::Key) {
    ui.key_press(key);
    ui.run();
}

fn text_rect(ui: &Window, beginning: &str) -> egui::Rect {
    ui.get_by(|node| {
        let text = node.label().or_else(|| node.value()).unwrap_or_default();
        node.role() == Role::Label && text.starts_with(beginning)
    })
    .rect()
}

#[test]
fn rel04_about_is_the_last_entry_of_the_menu() {
    let (_temp, mut ui) = open_about([1000.0, 1400.0]);
    assert_eq!(sidebar::OWN.last(), Some(&sidebar::ABOUT));
    let (name, description) = ui.state().text.section(sidebar::ABOUT);
    assert_eq!(name, "About");
    assert!((1..=7).contains(&description.split_whitespace().count()));
    let about = ui.get_by_role_and_label(Role::Button, "About").rect();
    let settings = ui.get_by_role_and_label(Role::Button, "App settings");
    assert!(settings.rect().bottom() <= about.top());
    settings.click();
    ui.run();
    assert!(ui.query_by_label(LICENSE_LINK).is_none());
    ui.get_by_role_and_label(Role::Button, "About").click();
    ui.run();
    ui.get_by_label(LICENSE_LINK);
}

#[test]
fn rel04_the_page_shows_everything_before_setup() {
    let (_temp, mut ui) = open_about([1000.0, 1400.0]);
    for text in [
        "Umbriel settings",
        concat!("This app: ", env!("CARGO_PKG_VERSION")),
        "Installed Umbriel: 9.0.0",
        "Developer",
        "Caio Rezende",
        "Source code",
        "License",
    ] {
        ui.get_by_label(text);
    }
    ui.get_by_label_contains("without editing its files by hand");
    // On the page and at the end of the menu.
    let tested = ui.query_all_by_label_contains("Tested with Umbriel");
    assert_eq!(tested.count(), 2);

    ui.state_mut().schema.version.clear();
    ui.run();
    ui.get_by_label("The installed Umbriel does not tell its version.");
}

#[test]
fn rel04_the_icon_of_the_package_can_be_drawn() {
    let (_temp, ui) = open_about([1000.0, 1400.0]);
    let icon = egui::include_image!("../../../../packaging/umbriel-config.svg");
    let size = egui::SizeHint::Size {
        width: 72,
        height: 72,
        maintain_aspect_ratio: true,
    };
    let egui::ImageSource::Bytes { uri, .. } = icon else {
        panic!("the icon is not built in");
    };
    let loaded = ui.ctx.try_load_image(&uri, size);
    let Ok(egui::load::ImagePoll::Ready { image }) = loaded else {
        panic!("the icon was not loaded");
    };
    assert!(image.pixels().iter().any(|pixel| pixel.a() == 255));
}

#[test]
fn rel04_links_open_the_right_address() {
    let (_temp, mut ui) = open_about([1000.0, 1400.0]);
    for (name, url) in [
        (
            "Developer: github.com/caioxcezar",
            "https://github.com/caioxcezar",
        ),
        (
            "Source code: github.com/caioxcezar/umbriel-config",
            "https://github.com/caioxcezar/umbriel-config",
        ),
    ] {
        ui.get_by_role_and_label(Role::Link, name).click();
        let mut opened = Vec::new();
        for _ in 0..3 {
            ui.step();
            for command in &ui.output().platform_output.commands {
                if let egui::OutputCommand::OpenUrl(open) = command {
                    opened.push(open.url.clone());
                }
            }
        }
        assert_eq!(opened, [url]);
    }
}

#[test]
fn rel04_the_dialog_has_the_whole_license_and_notice() {
    let (_temp, mut ui) = open_about([1000.0, 1400.0]);
    open_license(&mut ui);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    for file in ["LICENSE", "NOTICE"] {
        let contents = fs::read_to_string(root.join(file)).unwrap();
        let shown = ui.root().children_recursive().any(|node| {
            let node = node.accesskit_node();
            [node.label(), node.value()].contains(&Some(contents.clone()))
        });
        assert!(shown, "{file} is not shown completely");
    }
    ui.get_by_label("Close").click();
    ui.run();
    assert!(ui.query_by_label("Close").is_none());
}

#[test]
fn rel04_the_dialog_can_be_read_and_closed_with_the_keyboard() {
    for size in [[960.0, 680.0], [480.0, 320.0]] {
        let (_temp, mut ui) = open_about(size);
        // The link is opened with the keyboard too.
        open_with_keyboard(&mut ui);
        let close = ui.get_by_label("Close");
        assert!(close.is_focused());
        let window = egui::Rect::from_min_size(egui::Pos2::ZERO, size.into());
        assert!(window.contains_rect(close.rect()), "{:?}", close.rect());
        let end = close.rect().top();

        let top = text_rect(&ui, "    ").top();
        press(&mut ui, egui::Key::ArrowDown);
        let line = text_rect(&ui, "    ").top();
        assert!(line < top);
        press(&mut ui, egui::Key::ArrowUp);
        assert_eq!(text_rect(&ui, "    ").top(), top);

        // Page by page to the end.
        let mut pages = 0;
        while text_rect(&ui, "umbriel-config\n").bottom() > end {
            press(&mut ui, egui::Key::PageDown);
            pages += 1;
            assert!(pages < 200, "the end is never reached");
        }
        assert!(pages > 1);
        let bottom = text_rect(&ui, "umbriel-config\n").bottom();
        press(&mut ui, egui::Key::PageUp);
        assert!(text_rect(&ui, "umbriel-config\n").bottom() > bottom);
        press(&mut ui, egui::Key::Home);
        assert_eq!(text_rect(&ui, "    ").top(), top);
        press(&mut ui, egui::Key::End);
        assert_eq!(text_rect(&ui, "umbriel-config\n").bottom(), bottom);

        assert!(ui.get_by_label("Close").is_focused());
        press(&mut ui, egui::Key::Enter);
        assert!(ui.query_by_label("Close").is_none());
        open_with_keyboard(&mut ui);
        press(&mut ui, egui::Key::Escape);
        assert!(ui.query_by_label("Close").is_none());
    }
}

#[test]
fn rel04_closing_the_window_comes_before_the_license() {
    let (_temp, mut ui) = open_about([1000.0, 1400.0]);
    open_license(&mut ui);
    let path = ["layout", "gap"].map(str::to_owned);
    value::set(&mut ui.state_mut().loaded.owned, &path, 9.into());
    assert!(!close_window(&mut ui));
    assert!(ui.query_by_label("Close").is_none());
    ui.get_by_label("Stay").click();
    ui.run();
    ui.get_by_label("Close");
}
