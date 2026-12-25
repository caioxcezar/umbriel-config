//! Choosing fonts, keyboard layouts and pointer themes in the window (LOOK-03).

use eframe::egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use umbriel_config_core::keyboards::Catalog;

use super::tests::{managed, owned, settle};
use super::*;

type Window = Harness<'static, App>;

const LAYOUTS: &str = "! layout\n  us  English (US)\n  br  Portuguese (Brazil)\n  de  German\n\
    ! variant\n  intl  us: English (US, intl.)\n  nodeadkeys  br: Portuguese (Brazil, no dead keys)\n";

/// Shows one setting, on a system with a few made-up fonts and themes.
fn open(config: &str, search: &str) -> (tempfile::TempDir, Store, Window) {
    let (temp, store, mut ui) = managed(config);
    let app = ui.state_mut();
    app.installed = Rc::new(Installed {
        fonts: ["Inter", "Noto Sans Light"].map(str::to_owned).to_vec(),
        keyboards: Catalog::parse(LAYOUTS),
        pointer_themes: vec![("capitaine-cursors".into(), "Capitaine Cursors".into())],
        ..Installed::default()
    });
    app.search = search.into();
    ui.run();
    (temp, store, ui)
}

/// Opens the menu with this accessible name and chooses an entry.
fn choose(ui: &mut Window, menu: &str, entry: &str) {
    ui.get_by_role_and_label(Role::ComboBox, menu).click();
    ui.run();
    ui.get_by_role_and_label(Role::Button, entry).click();
    ui.run();
}

fn click(ui: &mut Window, button: &str) {
    ui.get_by_role_and_label(Role::Button, button).click();
    ui.run();
}

/// Types into the field of "Custom…", which has the name of its menu.
fn type_custom(ui: &mut Window, menu: &str, text: &str) {
    ui.get_by_role_and_label(Role::TextInput, menu).click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text(text.into()));
    ui.run();
    ui.key_press(egui::Key::Enter);
    ui.run();
}

fn text(ui: &Window, path: &[&str]) -> Option<String> {
    owned(ui, path).map(|value| value.as_str().unwrap().to_owned())
}

fn keyboard(ui: &Window) -> (Option<String>, Option<String>) {
    let key = |key| text(ui, &["input", "keyboard", key]);
    (key("layout"), key("variant"))
}

fn pair(layout: &str, variant: &str) -> (Option<String>, Option<String>) {
    (Some(layout.into()), Some(variant.into()))
}

fn save(ui: &mut Window) {
    ui.get_by_label("Save").click();
    settle(ui);
    ui.get_by_label("Saved.");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_fonts_are_chosen_from_the_installed_ones_with_a_size() {
    let path = ["appearance", "title_bar", "font"];
    let config = "[appearance.title_bar]\nfont = \"sans Bold 10\"\n";
    let (_temp, store, mut ui) = open(config, "appearance.title_bar.font");
    choose(&mut ui, "Title bar font", "Noto Sans Light");
    // The comma keeps "Light" part of the name.
    assert_eq!(text(&ui, &path).unwrap(), "Noto Sans Light, Bold 10");

    ui.get_by_role_and_label(Role::SpinButton, "Title bar font, size")
        .click();
    ui.run();
    ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    ui.event(egui::Event::Text("12.5".into()));
    ui.run();
    ui.key_press(egui::Key::Enter);
    ui.run();
    assert_eq!(text(&ui, &path).unwrap(), "Noto Sans Light, Bold 12.5");

    choose(&mut ui, "Title bar font", "Inter");
    save(&mut ui);
    assert_eq!(
        store.load().unwrap().owned["appearance"]["title_bar"]["font"],
        "Inter Bold 12.5".into()
    );
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_a_font_that_is_not_installed_can_be_typed() {
    let path = ["appearance", "title_bar", "font"];
    let config = "[appearance.title_bar]\nfont = \"Gone Sans 9\"\n";
    let (_temp, _store, mut ui) = open(config, "appearance.title_bar.font");
    // Looking at an unknown font leaves it alone.
    assert_eq!(text(&ui, &path).unwrap(), "Gone Sans 9");
    choose(&mut ui, "Title bar font", "Custom…");
    type_custom(&mut ui, "Title bar font", "Mine Italic 11 @wght=300");
    assert_eq!(text(&ui, &path).unwrap(), "Mine Italic 11 @wght=300");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_a_font_without_a_size_offers_to_set_one() {
    let config = "[appearance.title_bar]\nfont = \"Inter\"\n";
    let (_temp, _store, mut ui) = open(config, "appearance.title_bar.font");
    click(&mut ui, "Title bar font, size");
    let font = text(&ui, &["appearance", "title_bar", "font"]).unwrap();
    assert_eq!(font, "Inter 10");
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_long_menus_can_be_narrowed_down() {
    let (_temp, _store, mut ui) = open("", "appearance.title_bar.font");
    let fonts = (1..=40).map(|i| format!("Family {i:02}")).collect();
    ui.state_mut().installed = Rc::new(Installed {
        fonts,
        ..Installed::default()
    });
    ui.run();
    ui.get_by_role_and_label(Role::ComboBox, "Title bar font")
        .click();
    ui.run();
    // The field has the focus already.
    ui.event(egui::Event::Text("family 33".into()));
    ui.run();
    assert!(ui.query_by_label("Family 01").is_none());
    ui.get_by_label("Custom…");
    click(&mut ui, "Family 33");
    let font = text(&ui, &["appearance", "title_bar", "font"]).unwrap();
    assert_eq!(font, "Family 33, 10");
    // The menu closed.
    assert!(ui.query_by_label("Custom…").is_none());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_layouts_are_chosen_by_name_and_ordered_with_their_variants() {
    let (_temp, store, mut ui) = open("", "input.keyboard");
    ui.get_by_label("System default");
    ui.get_by_label("Choose a keyboard layout first.");
    for (place, layout) in [(1, "English (US)"), (2, "Portuguese (Brazil)")] {
        click(&mut ui, "Add a keyboard layout");
        choose(&mut ui, &format!("Keyboard layout {place}"), layout);
    }
    choose(&mut ui, "Variant of English (US)", "English (US, intl.)");
    assert_eq!(keyboard(&ui), pair("us,br", "intl,"));

    click(&mut ui, "Move Portuguese (Brazil) up");
    assert_eq!(keyboard(&ui), pair("br,us", ",intl"));

    // Another layout does not have the variant of the one it replaces.
    choose(&mut ui, "Keyboard layout 2", "German");
    assert_eq!(keyboard(&ui), pair("br,de", ""));
    choose(
        &mut ui,
        "Variant of Portuguese (Brazil)",
        "Portuguese (Brazil, no dead keys)",
    );
    click(&mut ui, "Remove German");
    assert_eq!(keyboard(&ui), pair("br", "nodeadkeys"));

    save(&mut ui);
    let saved = store.load().unwrap().owned;
    assert_eq!(saved["input"]["keyboard"]["layout"], "br".into());
    assert_eq!(saved["input"]["keyboard"]["variant"], "nodeadkeys".into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_layouts_and_variants_that_are_not_listed_can_be_typed() {
    let config = "[input.keyboard]\nlayout = \"us,mine\"\nvariant = \"intl,own\"\n";
    let (_temp, _store, mut ui) = open(config, "input.keyboard");
    assert_eq!(keyboard(&ui), pair("us,mine", "intl,own"));
    choose(&mut ui, "Variant of mine", "Custom…");
    type_custom(&mut ui, "Variant of mine", "other");
    assert_eq!(keyboard(&ui), pair("us,mine", "intl,other"));
    choose(&mut ui, "Keyboard layout 1", "Custom…");
    type_custom(&mut ui, "Keyboard layout 1", "theirs");
    assert_eq!(keyboard(&ui), pair("theirs,mine", ",other"));
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_no_more_layouts_than_xkb_uses() {
    let config = "[input.keyboard]\nlayout = \"us,br,de,us\"\n";
    let (_temp, _store, ui) = open(config, "input.keyboard.layout");
    ui.get_by_label("No more than 4 layouts can be used.");
    assert!(ui.query_by_label("Add a keyboard layout").is_none());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_typing_several_layouts_stops_at_the_limit() {
    let config = "[input.keyboard]\nlayout = \"us,br,de\"\n";
    let (_temp, store, mut ui) = open(config, "input.keyboard.layout");
    click(&mut ui, "Add a keyboard layout");
    choose(&mut ui, "Keyboard layout 4", "Custom…");
    type_custom(&mut ui, "Keyboard layout 4", "fr,es");
    ui.get_by_label("No more than 4 layouts can be used.");
    choose(&mut ui, "Keyboard layout 1", "Custom…");
    type_custom(&mut ui, "Keyboard layout 1", "es,it");
    save(&mut ui);
    let saved = store.load().unwrap().owned;
    assert_eq!(saved["input"]["keyboard"]["layout"], "es,br,de,fr".into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_choosing_the_same_layout_again_keeps_its_variant() {
    let config = "[input.keyboard]\nlayout = \"us\"\nvariant = \"intl\"\n";
    let (_temp, _store, mut ui) = open(config, "input.keyboard.layout");
    choose(&mut ui, "Keyboard layout 1", "Custom…");
    choose(&mut ui, "Keyboard layout 1", "English (US)");
    assert_eq!(keyboard(&ui), pair("us", "intl"));
    // The text field closed.
    assert!(
        ui.query_by_role_and_label(Role::TextInput, "Keyboard layout 1")
            .is_none()
    );
    assert!(!ui.state().dirty());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_resetting_variants_does_not_mix_in_an_external_one() {
    let outside = tempfile::tempdir().unwrap();
    let file = outside.path().join("keyboard.toml");
    let external = "[input.keyboard]\nlayout = \"us\"\nvariant = \"intl\"\n";
    std::fs::write(&file, external).unwrap();
    let config = format!(
        "[include.optional]\nfiles = [{:?}]\n",
        file.to_str().unwrap()
    );
    let (_temp, store, mut ui) = open(&config, "input.keyboard.layout");
    let show = |ui: &mut Window, key: &str| {
        ui.state_mut().search = format!("input.keyboard.{key}");
        ui.run();
    };
    let effective = |store: &Store| {
        let keyboard = store.load().unwrap().effective["input"]["keyboard"].clone();
        ["layout", "variant"].map(|key| keyboard[key].as_str().unwrap().to_owned())
    };
    choose(&mut ui, "Keyboard layout 1", "Portuguese (Brazil)");
    assert_eq!(keyboard(&ui), pair("br", ""));
    show(&mut ui, "variant");
    click(&mut ui, "Reset");
    assert_eq!(keyboard(&ui), pair("br", ""));
    save(&mut ui);
    assert_eq!(effective(&store), ["br", ""]);

    // The same once the app's own values are saved and hide those of the external file.
    choose(
        &mut ui,
        "Variant of Portuguese (Brazil)",
        "Portuguese (Brazil, no dead keys)",
    );
    click(&mut ui, "Reset");
    assert_eq!(keyboard(&ui), pair("br", ""));

    // Without layouts of its own, the app shows and keeps the external pair.
    show(&mut ui, "layout");
    click(&mut ui, "Reset");
    assert_eq!(keyboard(&ui), (None, None));
    show(&mut ui, "variant");
    ui.get_by_role_and_label(Role::ComboBox, "Variant of English (US)");
    show(&mut ui, "layout");
    choose(&mut ui, "Keyboard layout 1", "Portuguese (Brazil)");
    assert_eq!(keyboard(&ui), pair("br", ""));

    // The external variant does belong to the layout it comes with.
    choose(&mut ui, "Keyboard layout 1", "English (US)");
    show(&mut ui, "variant");
    click(&mut ui, "Reset");
    assert_eq!(keyboard(&ui), (Some("us".into()), None));
    ui.get_by_role_and_label(Role::ComboBox, "Variant of English (US)");
    save(&mut ui);
    assert_eq!(effective(&store), ["us", "intl"]);
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_resetting_layouts_leaves_no_variant_behind() {
    let config = "[input.keyboard]\nlayout = \"us\"\nvariant = \"intl\"\nrepeat_rate = 30\n";
    let (_temp, _store, mut ui) = open(config, "input.keyboard.layout");
    click(&mut ui, "Reset");
    assert_eq!(keyboard(&ui), (None, None));
    assert_eq!(
        owned(&ui, &["input", "keyboard", "repeat_rate"]),
        Some(30.into())
    );
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_a_device_does_not_mix_its_layout_with_the_shared_variant() {
    let config = "[input.keyboard]\nlayout = \"us\"\nvariant = \"intl\"\n\
                  [[input.device]]\nname = \"Board\"\nlayout = \"us\"\n";
    let (_temp, store, mut ui) = open(config, "input.device");
    let device = |ui: &Window| {
        let entry = &owned(ui, &["input", "device"]).unwrap()[0];
        let text = |key| Some(entry.get(key)?.as_str()?.to_owned());
        (text("layout"), text("variant"))
    };
    ui.get_by_label_contains("Edit Board").click();
    ui.run();
    choose(&mut ui, "Keyboard layout 1", "Portuguese (Brazil)");
    assert_eq!(device(&ui), pair("br", ""));

    ui.get_by_label_contains("Remove Keyboard layout variant")
        .click();
    ui.run();
    assert_eq!(device(&ui), (None, None));

    // Added again, it starts from what the device uses anyway.
    ui.get_by_label("Add setting…").click();
    ui.run();
    click(&mut ui, "Keyboard layout variant");
    assert_eq!(device(&ui), pair("us", "intl"));
    save(&mut ui);
    assert_eq!(
        store.load().unwrap().owned["input"]["device"][0]["layout"],
        "us".into()
    );
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_a_window_rule_starts_with_the_usual_font() {
    let config = "[[window_rule]]\nmatch.app_id = \"foot\"\n";
    let (_temp, _store, mut ui) = open(config, "window_rule");
    ui.get_by_label_contains("Edit foot").click();
    ui.run();
    ui.get_by_label("Add setting…").click();
    ui.run();
    ui.event(egui::Event::Text("title bar font".into()));
    ui.run();
    click(&mut ui, "Title bar font");
    choose(&mut ui, "Title bar font", "Inter");
    let rule = &owned(&ui, &["window_rule"]).unwrap()[0];
    assert_eq!(rule["title_bar_font"], "Inter 10".into());
}

#[test]
#[ignore = "needs the umbriel binary"]
fn look03_pointer_themes_are_chosen_or_typed() {
    let path = ["input", "cursor", "theme"];
    let (_temp, store, mut ui) = open("", "input.cursor.theme");
    choose(&mut ui, "Pointer theme", "Capitaine Cursors");
    assert_eq!(text(&ui, &path).unwrap(), "capitaine-cursors");
    choose(&mut ui, "Pointer theme", "Custom…");
    type_custom(&mut ui, "Pointer theme", "elsewhere");
    assert_eq!(text(&ui, &path).unwrap(), "elsewhere");
    save(&mut ui);
    assert_eq!(
        store.load().unwrap().owned["input"]["cursor"]["theme"],
        "elsewhere".into()
    );
    choose(&mut ui, "Pointer theme", "System default");
    assert_eq!(text(&ui, &path).unwrap(), "");
}
