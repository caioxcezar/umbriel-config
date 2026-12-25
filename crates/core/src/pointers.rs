//! Installed pointer themes: folders with `cursors` in the places Xcursor looks for them.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};

/// Value of the setting and name of each theme, by name.
pub fn installed() -> Vec<(String, String)> {
    let variable = |name| std::env::var_os(name);
    read_from(&folders(
        variable("XCURSOR_PATH"),
        variable("XDG_DATA_HOME"),
        std::env::home_dir(),
    ))
}

/// The places Xcursor searches, in its order. `XCURSOR_PATH` replaces all of them.
fn folders(
    path: Option<OsString>,
    data_home: Option<OsString>,
    home: Option<PathBuf>,
) -> Vec<PathBuf> {
    if let Some(path) = path.filter(|path| !path.is_empty()) {
        let expand = |folder: PathBuf| match (folder.strip_prefix("~"), &home) {
            (Ok(rest), Some(home)) => home.join(rest),
            _ => folder,
        };
        return std::env::split_paths(&path).map(expand).collect();
    }
    let data_home = data_home
        .map(PathBuf::from)
        .filter(|folder| folder.is_absolute())
        .or_else(|| Some(home.as_ref()?.join(".local/share")));
    data_home
        .map(|folder| folder.join("icons"))
        .into_iter()
        .chain(home.map(|home| home.join(".icons")))
        .chain(["/usr/share/icons".into(), "/usr/share/pixmaps".into()])
        .collect()
}

fn read_from(folders: &[PathBuf]) -> Vec<(String, String)> {
    let mut names = BTreeMap::new();
    for folder in folders {
        let entries = fs::read_dir(folder).into_iter().flatten().flatten();
        for path in entries.map(|entry| entry.path()) {
            let Some(id) = path.file_name().and_then(|name| name.to_str()) else {
                continue;
            };
            if path.join("cursors").is_dir() {
                // The first folder wins, as in Xcursor.
                names
                    .entry(id.to_owned())
                    .or_insert_with(|| theme_name(&path).unwrap_or_else(|| id.to_owned()));
            }
        }
    }
    let all: Vec<String> = names.values().cloned().collect();
    let mut themes: Vec<_> = names
        .into_iter()
        .map(|(id, name)| {
            let shared = all.iter().filter(|other| **other == name).count() > 1;
            let name = if shared && name != id {
                format!("{name} ({id})")
            } else {
                name
            };
            (id, name)
        })
        .collect();
    themes.sort_by_cached_key(|(_, name)| name.to_lowercase());
    themes
}

/// `Name` in the `[Icon Theme]` group of `index.theme`.
fn theme_name(theme: &Path) -> Option<String> {
    let index = fs::read_to_string(theme.join("index.theme")).ok()?;
    let name = index
        .lines()
        .map(str::trim)
        .skip_while(|line| *line != "[Icon Theme]")
        .skip(1)
        .take_while(|line| !line.starts_with('['))
        .find_map(|line| {
            let (key, value) = line.split_once('=')?;
            (key.trim() == "Name").then(|| value.trim().to_owned())
        })?;
    (!name.is_empty()).then_some(name)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn theme(folder: &Path, id: &str, index: Option<&str>, cursors: bool) {
        let path = folder.join(id);
        fs::create_dir_all(&path).unwrap();
        if let Some(index) = index {
            fs::write(path.join("index.theme"), index).unwrap();
        }
        if cursors {
            fs::create_dir(path.join("cursors")).unwrap();
        }
    }

    #[test]
    fn look03_only_folders_with_pointers_are_themes() {
        let temp = tempfile::tempdir().unwrap();
        let (own, system) = (temp.path().join("own"), temp.path().join("system"));
        theme(&own, "plain", None, true);
        theme(&own, "both", Some("[Icon Theme]\nName=Mine\n"), true);
        theme(&system, "both", Some("[Icon Theme]\nName=Theirs\n"), true);
        theme(&system, "icons", Some("[Icon Theme]\nName=Icons\n"), false);
        theme(
            &system,
            "capitaine-cursors",
            Some("[Other]\nName=No\n[Icon Theme]\nName[pt]=Não\nName = Capitaine Cursors\n"),
            true,
        );
        theme(&system, "twin-a", Some("[Icon Theme]\nName=Twin\n"), true);
        theme(&system, "twin-b", Some("[Icon Theme]\nName=Twin\n"), true);
        let expected = [
            ("capitaine-cursors", "Capitaine Cursors"),
            ("both", "Mine"),
            ("plain", "plain"),
            ("twin-a", "Twin (twin-a)"),
            ("twin-b", "Twin (twin-b)"),
        ]
        .map(|(id, name)| (id.to_owned(), name.to_owned()));
        assert_eq!(
            read_from(&[own, temp.path().join("missing"), system]),
            expected
        );
    }

    #[test]
    fn look03_themes_are_searched_where_xcursor_does() {
        let home = || Some(PathBuf::from("/home/me"));
        assert_eq!(
            folders(None, None, home()),
            [
                "/home/me/.local/share/icons",
                "/home/me/.icons",
                "/usr/share/icons",
                "/usr/share/pixmaps"
            ]
            .map(PathBuf::from)
        );
        assert_eq!(
            folders(Some("~/themes:/opt/icons".into()), None, home()),
            ["/home/me/themes", "/opt/icons"].map(PathBuf::from)
        );
        assert_eq!(
            folders(None, Some("/data".into()), None)[0],
            PathBuf::from("/data/icons")
        );
    }
}
