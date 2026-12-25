//! Checks that the desktop entry says the same as the app, in every language.

use super::{LOCALES, bundle};

const ENTRY: &str = include_str!("../../../../packaging/umbriel-config.desktop");
const ICON: &str = include_str!("../../../../packaging/umbriel-config.svg");
const PACKAGE: &str = include_str!("../../../../packaging/arch/PKGBUILD");

/// One line per language that has the text. English has no language in its key.
fn lines(key: &str, id: &str, locales: &[(&str, &[&str])]) -> String {
    let mut lines = String::new();
    for (index, (language, files)) in locales.iter().enumerate() {
        let bundle = bundle(language, files);
        let Some(pattern) = bundle.get_message(id).and_then(|message| message.value()) else {
            continue;
        };
        let text = bundle.format_pattern(pattern, None, &mut Vec::new());
        assert!(!text.contains('\n'), "{language}: {id} must be one line");
        assert!(
            key != "Keywords" || text.ends_with(';'),
            "{language}: {id} must end with a semicolon"
        );
        let suffix = match index {
            0 => String::new(),
            _ => format!("[{}]", language.replace('-', "_")),
        };
        lines += &format!("{key}{suffix}={text}\n");
    }
    lines
}

fn entry(locales: &[(&str, &[&str])]) -> String {
    [
        "[Desktop Entry]\nType=Application\n",
        &lines("Name", "app-title", locales),
        &lines("Comment", "desktop-comment", locales),
        &lines("Keywords", "desktop-keywords", locales),
        "Exec=umbriel-config\nIcon=umbriel-config\nTerminal=false\n",
        "Categories=Settings;DesktopSettings;\nStartupWMClass=umbriel-config\n",
    ]
    .concat()
}

#[test]
fn rel02_desktop_entry_has_the_texts_of_every_language() {
    let locales: Vec<(&str, &[&str])> = LOCALES
        .iter()
        .map(|(name, files)| (*name, files.as_slice()))
        .collect();
    let expected = entry(&locales);
    assert_eq!(
        ENTRY, expected,
        "packaging/umbriel-config.desktop must be:\n{expected}"
    );
}

#[test]
fn rel02_desktop_entry_name_can_be_translated() {
    let english = "app-title = Umbriel settings\ndesktop-comment = Change it\n";
    let translated = "app-title = Configurações do Umbriel\n";
    let entry = entry(&[("en-US", &[english]), ("pt-BR", &[translated])]);
    assert!(entry.contains("\nName=Umbriel settings\nName[pt_BR]=Configurações do Umbriel\n"));
    // A gap falls back to English.
    assert!(entry.contains("\nComment=Change it\nExec="));
}

#[test]
fn rel02_package_installs_the_program_entry_icon_and_license() {
    // The window finds its entry through the app id.
    assert!(include_str!("../main.rs").contains(".with_app_id(\"umbriel-config\")"));
    assert!(ICON.starts_with("<svg "));
    for installed in [
        "target/release/umbriel-config -t \"$pkgdir/usr/bin\"",
        "packaging/umbriel-config.desktop -t \"$pkgdir/usr/share/applications\"",
        "packaging/umbriel-config.svg -t \"$pkgdir/usr/share/icons/hicolor/scalable/apps\"",
        "LICENSE NOTICE -t \"$pkgdir/usr/share/licenses/$pkgname\"",
    ] {
        assert!(PACKAGE.contains(installed), "{installed}");
    }
}
