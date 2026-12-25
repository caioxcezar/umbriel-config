//! Choosing graphics cards to ignore in the window (LOOK-06).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use umbriel_config_core::graphics::Card;

use super::tests::{managed, owned, settle};
use super::*;

type Window = Harness<'static, App>;

const BY_PATH: &str = "Graphics cards to ignore, by path";
const BY_ADDRESS: &str = "Graphics cards to ignore, by address";
const WARNING: &str =
    "Every graphics card that could show a picture is ignored. Umbriel will not start like this.";

/// The name of a made-up card.
fn twin(bus: u8) -> String {
    format!("NVIDIA Corporation GeForce RTX 4060 Ti (0000:0{bus}:00.0)")
}

const RESERVED: &str = "Unknown graphics card (0000:0a:00.0)";

fn link(bus: u8) -> String {
    format!("/dev/dri/by-path/pci-0000:0{bus}:00.0-card")
}

/// Two equal cards with monitors, and one reserved for virtual machines.
fn cards() -> Vec<Card> {
    let twin = |bus: u8| Card {
        address: Some(format!("0000:0{bus}:00.0")),
        name: Some("NVIDIA Corporation GeForce RTX 4060 Ti".into()),
        path: Some(link(bus)),
        paths: [link(bus), format!("/dev/dri/card{bus}")].into(),
        has_outputs: true,
    };
    let reserved = Card {
        address: Some("0000:0a:00.0".into()),
        ..Card::default()
    };
    vec![twin(3), twin(4), reserved]
}

fn open(config: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(config);
    let app = ui.state_mut();
    app.installed = Rc::new(Installed {
        cards: cards(),
        ..Installed::default()
    });
    app.section = "drm".into();
    ui.run();
    (temp, store, ui)
}

fn click(ui: &mut Window, button: &str) {
    ui.get_by_role_and_label(Role::Button, button).click();
    ui.run();
}

fn open_menu(ui: &mut Window, setting: &str, row: usize) {
    let menu = format!("{setting}, card {row}");
    ui.get_by_role_and_label(Role::ComboBox, &menu).click();
    ui.run();
}

fn offers(ui: &Window, entry: &str) -> bool {
    ui.query_by_role_and_label(Role::Button, entry).is_some()
}

fn add(ui: &mut Window, setting: &str) {
    click(ui, &format!("Add to “{setting}”"));
}

fn type_custom(ui: &mut Window, setting: &str, row: usize, text: &str) {
    open_menu(ui, setting, row);
    click(ui, "Custom…");
    let field = format!("{setting}, card {row}");
    ui.get_by_role_and_label(Role::TextInput, &field).click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
    ui.key_press(egui::Key::Enter);
    ui.run();
}

fn list(ui: &Window, key: &str) -> Vec<String> {
    let list = owned(ui, &["drm", key]).unwrap();
    let list = list.as_array().unwrap().iter();
    list.map(|item| item.as_str().unwrap().to_owned()).collect()
}

fn paths(ui: &Window) -> Vec<String> {
    list(ui, "ignored_devices")
}

fn addresses(ui: &Window) -> Vec<String> {
    list(ui, "ignored_pci_addresses")
}

const EMPTY: &str = "[drm]\nignored_devices = []\nignored_pci_addresses = []\n";

#[test]
#[ignore = "needs the umbriel binary"]
fn look06_cards_are_added_by_a_path_that_lasts_and_removed() {
    let (_temp, store, mut ui) = open(EMPTY);
    add(&mut ui, BY_PATH);
    open_menu(&mut ui, BY_PATH, 1);
    // Umbriel cannot find a card without a display driver by a path.
    assert!(!offers(&ui, RESERVED));
    click(&mut ui, &twin(4));
    assert_eq!(paths(&ui), [link(4)]);

    ui.get_by_label("Save").click();
    settle(&mut ui);
    assert!(ui.state().message.starts_with("Saved."));
    assert_eq!(
        store.load().unwrap().owned["drm"]["ignored_devices"],
        vec![link(4)].into()
    );

    click(&mut ui, &format!("Remove {}", twin(4)));
    assert!(paths(&ui).is_empty());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look06_the_menu_by_address_offers_cards_without_a_driver() {
    let (_temp, _store, mut ui) = open(EMPTY);
    add(&mut ui, BY_ADDRESS);
    open_menu(&mut ui, BY_ADDRESS, 1);
    click(&mut ui, RESERVED);
    assert_eq!(addresses(&ui), ["0000:0a:00.0"]);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look06_a_card_in_the_list_is_not_offered_again() {
    let (_temp, _store, mut ui) = open(
        "[drm]\nignored_devices = [\"/dev/dri/card3\"]\nignored_pci_addresses = [\"0000:0A:00.0\"]\n",
    );
    add(&mut ui, BY_PATH);
    open_menu(&mut ui, BY_PATH, 2);
    assert!(!offers(&ui, &twin(3)));
    click(&mut ui, &twin(4));
    assert_eq!(paths(&ui), ["/dev/dri/card3".to_owned(), link(4)]);

    // Its own row offers the path that lasts.
    open_menu(&mut ui, BY_PATH, 1);
    assert!(!offers(&ui, &twin(4)));
    click(&mut ui, &twin(3));
    assert_eq!(paths(&ui), [link(3), link(4)]);

    add(&mut ui, BY_ADDRESS);
    open_menu(&mut ui, BY_ADDRESS, 2);
    assert!(!offers(&ui, RESERVED));
    click(&mut ui, "Custom…");
    click(&mut ui, "Cancel");
    // Neither can it be typed again.
    add(&mut ui, BY_ADDRESS);
    type_custom(&mut ui, BY_ADDRESS, 2, "0000:0a:00.0");
    assert_eq!(addresses(&ui), ["0000:0A:00.0"]);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look06_other_values_are_kept_and_can_be_typed() {
    let gone = "/dev/dri/by-path/pci-0000:07:00.0-card";
    let config = format!("[drm]\nignored_devices = [\"{gone}\"]\nignored_pci_addresses = []\n");
    let (_temp, _store, mut ui) = open(&config);
    add(&mut ui, BY_PATH);
    open_menu(&mut ui, BY_PATH, 2);
    click(&mut ui, &twin(3));
    assert_eq!(paths(&ui), [gone.to_owned(), link(3)]);

    add(&mut ui, BY_ADDRESS);
    type_custom(&mut ui, BY_ADDRESS, 1, " 0000:07:00.0 ");
    assert_eq!(addresses(&ui), ["0000:07:00.0"]);
    type_custom(&mut ui, BY_ADDRESS, 1, "0000:08:00.0");
    assert_eq!(addresses(&ui), ["0000:08:00.0"]);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look06_a_warning_appears_when_no_card_is_left() {
    let (_temp, _store, mut ui) = open(
        "[drm]\nignored_devices = [\"/dev/dri/card3\"]\nignored_pci_addresses = [\"0000:0a:00.0\"]\n",
    );
    assert!(ui.query_by_label(WARNING).is_none());
    // One card in each list.
    add(&mut ui, BY_ADDRESS);
    open_menu(&mut ui, BY_ADDRESS, 2);
    click(&mut ui, &twin(4));
    ui.get_by_label(WARNING);
    click(&mut ui, &format!("Remove {}", twin(4)));
    assert!(ui.query_by_label(WARNING).is_none());
}
