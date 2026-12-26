//! All text people see. It lives in `locales/<language>/*.ftl`, in the Fluent format.
//!
//! To add a language, add its folder and one line in [`LOCALES`].

use std::borrow::Cow;
use std::sync::LazyLock;

use fluent_bundle::{FluentArgs, FluentBundle, FluentResource, FluentValue};
use umbriel_config_core::Error;
use umbriel_config_core::action::Action;
use umbriel_config_core::restart;
use umbriel_config_core::schema::{Opt, Schema};

macro_rules! locale {
    ($name:literal) => {
        (
            $name,
            [
                include_str!(concat!("../locales/", $name, "/ui.ftl")),
                include_str!(concat!("../locales/", $name, "/settings.ftl")),
                include_str!(concat!("../locales/", $name, "/choices.ftl")),
                include_str!(concat!("../locales/", $name, "/actions.ftl")),
            ],
        )
    };
}

/// English comes first: it is complete, and fills the gaps of the others.
const LOCALES: &[(&str, [&str; 4])] = &[locale!("en-US"), locale!("pt-BR")];

/// All languages. Tests have one more, to change to.
fn locales() -> impl DoubleEndedIterator<Item = &'static (&'static str, [&'static str; 4])> {
    let locales = LOCALES.iter();
    #[cfg(test)]
    let locales = locales.chain([&tests::OTHER]);
    locales
}

/// Each language with its name in that language.
static LANGUAGES: LazyLock<Vec<(&str, String)>> = LazyLock::new(|| {
    let name = |(id, files): &(&'static str, [&str; 4])| {
        let bundle = bundle(id, &files[..1]);
        let pattern = bundle.get_message("language-name")?.value()?;
        let name = bundle.format_pattern(pattern, None, &mut Vec::new());
        Some(name.into_owned())
    };
    locales()
        .map(|locale| {
            (
                locale.0,
                name(locale).unwrap_or_else(|| locale.0.to_owned()),
            )
        })
        .collect()
});

pub struct Text {
    /// The user's language, then English.
    bundles: Vec<FluentBundle<FluentResource>>,
}

impl Text {
    /// Uses the language the user chose. Without one that the app has, that of the session.
    pub fn of(chosen: Option<&str>) -> Self {
        match chosen.filter(|language| Self::has(language)) {
            Some(language) => Self::new(language),
            None => Self::from_environment(),
        }
    }

    /// The languages the app has, each with its name in that language.
    pub fn languages() -> impl Iterator<Item = (&'static str, &'static str)> {
        LANGUAGES.iter().map(|(id, name)| (*id, name.as_str()))
    }

    pub fn has(language: &str) -> bool {
        locales().any(|(id, _)| *id == language)
    }

    fn from_environment() -> Self {
        let wanted = wanted(|name| std::env::var(name).ok());
        let available: Vec<_> = LOCALES.iter().map(|(name, _)| *name).collect();
        Self::new(choose(&wanted, &available))
    }

    pub fn new(language: &str) -> Self {
        let mut bundles = Vec::new();
        for (name, files) in locales().rev() {
            if *name == language || *name == LOCALES[0].0 {
                bundles.push(bundle(name, files));
            }
        }
        Self { bundles }
    }

    fn find(&self, id: &str, attribute: Option<&str>, args: &[(&str, &str)]) -> Option<String> {
        let mut values = FluentArgs::new();
        for (name, value) in args {
            // `count` is a number so that languages can choose a plural form.
            let number = (*name == "count")
                .then(|| value.parse::<usize>().ok())
                .flatten();
            match number {
                Some(number) => values.set(*name, number),
                None => values.set(*name, FluentValue::from(*value)),
            }
        }
        self.bundles.iter().find_map(|bundle| {
            let message = bundle.get_message(id)?;
            let pattern = match attribute {
                Some(attribute) => message.get_attribute(attribute)?.value(),
                None => message.value()?,
            };
            let text = bundle.format_pattern(pattern, Some(&values), &mut Vec::new());
            Some(text.into_owned())
        })
    }

    pub fn get(&self, id: &str) -> String {
        self.with(id, &[])
    }

    pub fn with(&self, id: &str, args: &[(&str, &str)]) -> String {
        self.find(id, None, args).unwrap_or_else(|| id.to_owned())
    }

    pub fn list(&self, items: &[String]) -> String {
        items.join(&self.get("list-separator"))
    }

    /// Name and short description of a section.
    pub fn section(&self, key: &str) -> (String, String) {
        let id = format!("section-{key}");
        let name = self.find(&id, None, &[]).unwrap_or_else(|| humanize(key));
        (
            name,
            self.find(&id, Some("description"), &[]).unwrap_or_default(),
        )
    }

    /// Name and description. Settings newer than this app get a name made from their path.
    pub fn setting(&self, path: &str) -> (String, String) {
        let id = setting_id(path);
        let name = self.find(&id, None, &[]).unwrap_or_else(|| {
            // Without the section, or the entry, monitor or effect it belongs to.
            let after = |mark| path.rsplit_once(mark).map(|(_, rest)| rest);
            let rest = after("[].")
                .or_else(|| after(">."))
                .or_else(|| path.split_once('.').map(|(_, rest)| rest))
                .unwrap_or(path);
            humanize(&rest.replace('.', " "))
        });
        let mut description = self.find(&id, Some("description"), &[]).unwrap_or_default();
        if restart::needed(path) {
            description = self
                .with("setting-needs-restart", &[("description", &description)])
                .trim_start()
                .to_owned();
        }
        (name, description)
    }

    /// Whether this setting has a name of its own, and not one made from its path.
    pub fn names(&self, path: &str) -> bool {
        self.find(&setting_id(path), None, &[]).is_some()
    }

    /// The settings that wait for a restart of Umbriel, one per line. Nothing if there are none.
    pub fn waiting(&self, settings: &[&Opt]) -> Option<String> {
        if settings.is_empty() {
            return None;
        }
        let count = settings.len().to_string();
        let mut text = self.with("restart-waiting", &[("count", &count)]);
        for opt in settings {
            let name = self.setting(&opt.path).0;
            text.push('\n');
            text += &self.with("restart-setting", &[("setting", &name)]);
        }
        Some(text)
    }

    /// A menu choice, worded for this setting if it has its own wording.
    pub fn choice(&self, path: &str, value: &str) -> String {
        self.find(&setting_id(path), Some(value), &[])
            .or_else(|| self.find(&format!("choice-{value}"), None, &[]))
            .unwrap_or_else(|| humanize(value))
    }

    /// Plain name and description of what an app gains from a known Wayland permission global.
    pub fn sandbox_permission(&self, global: &str) -> Option<(String, String)> {
        let id = format!("sandbox-permission-{global}");
        let name = self.find(&id, None, &[])?;
        let description = self.find(&id, Some("description"), &[]).unwrap_or_default();
        Some((name, description))
    }

    /// A short text whose id has this beginning, or else a name made from the rest of the id.
    pub fn named(&self, beginning: &str, id: &str) -> String {
        self.find(&format!("{beginning}-{id}"), None, &[])
            .unwrap_or_else(|| humanize(&id.replace('-', " ")))
    }

    /// A heading in the list of actions. `group` is Umbriel's, such as "Move & size".
    pub fn action_group(&self, group: &str) -> String {
        let words: Vec<_> = group
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| !word.is_empty())
            .collect();
        let id = format!("action-group-{}", words.join("-").to_lowercase());
        self.find(&id, None, &[])
            .unwrap_or_else(|| group.to_owned())
    }

    /// A text that not every id has.
    pub fn optional(&self, id: &str) -> Option<String> {
        self.find(id, None, &[])
    }

    /// Name and description. Actions newer than this app get a name made from Umbriel's, and its
    /// English description.
    pub fn action(&self, action: &Action) -> (String, String) {
        let id = format!("action-{}", action.name);
        (
            self.named("action", &action.name),
            self.find(&id, Some("description"), &[])
                .unwrap_or_else(|| action.description.clone()),
        )
    }

    pub fn error(&self, error: &Error) -> String {
        match error {
            Error::Io(path, reason) => self.with(
                "error-io",
                &[
                    ("file", &path.to_string_lossy()),
                    ("reason", &reason.to_string()),
                ],
            ),
            Error::Parse(path, reason) => self.with(
                "error-parse",
                &[("file", &path.to_string_lossy()), ("reason", reason)],
            ),
            Error::IncludeList(path) => {
                self.with("error-include-list", &[("file", &path.to_string_lossy())])
            }
            Error::IncludeDepth(path) => {
                self.with("error-include-depth", &[("file", &path.to_string_lossy())])
            }
            Error::Rejected(diagnostics) => {
                let mut text = self.get("error-rejected");
                for diagnostic in diagnostics {
                    text.push('\n');
                    text.push_str(&diagnostic.message);
                }
                text
            }
            Error::Drifted(files) => self.with("error-drifted", &[("files", &self.list(files))]),
            Error::ChangedSinceRead => self.get("error-changed"),
            Error::NotManaged => self.get("error-not-managed"),
            Error::NotABackup(path) => {
                self.with("error-not-backup", &[("folder", &path.to_string_lossy())])
            }
            Error::CannotRunUmbriel(reason) => {
                self.with("error-no-umbriel", &[("reason", &reason.to_string())])
            }
            Error::TimedOut => self.get("error-umbriel-timeout"),
            Error::UnexpectedReply(reason) => {
                self.with("error-umbriel-reply", &[("reason", reason)])
            }
            // Umbriel's own words, which it only has in English.
            Error::Refused(message) => message.clone(),
            Error::Internal(reason) => self.with("error-internal", &[("reason", reason)]),
        }
    }

    /// Puts sections and settings in the order of the English file, with unknown ones last.
    pub fn sort(schema: &mut Schema, sections: &mut [String]) {
        let order: std::collections::HashMap<&str, usize> = ids(LOCALES[0].1[1])
            .enumerate()
            .map(|(i, id)| (id, i))
            .collect();
        let position = |id: String| order.get(id.as_str()).copied().unwrap_or(usize::MAX);
        schema
            .options
            .sort_by_key(|o| position(setting_id(&o.path)));
        sections.sort_by_key(|s| position(format!("section-{s}")));
    }
}

fn bundle(name: &str, files: &[&str]) -> FluentBundle<FluentResource> {
    let mut bundle = FluentBundle::new(vec![name.parse().expect("locale names are valid")]);
    // egui would draw the invisible direction marks as boxes.
    bundle.set_use_isolating(false);
    for file in files {
        let resource = FluentResource::try_new((*file).to_owned())
            .unwrap_or_else(|(_, errors)| panic!("{name}: {errors:?}"));
        bundle
            .add_resource(resource)
            .unwrap_or_else(|errors| panic!("{name}: {errors:?}"));
    }
    bundle
}

/// Message ids in the order they appear.
fn ids(file: &str) -> impl Iterator<Item = &str> {
    file.lines()
        .filter(|line| line.starts_with(|c: char| c.is_ascii_alphabetic()))
        .filter_map(|line| line.split_once(" ="))
        .map(|(id, _)| id)
}

fn setting_id(path: &str) -> String {
    format!(
        "setting-{}",
        path.replace("<name>", "any")
            .replace("[]", "")
            .replace('.', "-")
    )
}

/// Languages the session asks for, best first, following the gettext rules.
fn wanted(variable: impl Fn(&str) -> Option<String>) -> Vec<String> {
    let set = |name: &str| variable(name).filter(|value| !value.is_empty());
    let Some(locale) = set("LC_ALL")
        .or_else(|| set("LC_MESSAGES"))
        .or_else(|| set("LANG"))
    else {
        return Vec::new();
    };
    // The C locale means "no translation", whatever LANGUAGE says.
    if matches!(locale.split('.').next(), Some("C" | "POSIX")) {
        return Vec::new();
    }
    let list = set("LANGUAGE").unwrap_or_default();
    list.split(':')
        .chain([locale.as_str()])
        .filter_map(|name| name.split(['.', '@']).next())
        .filter(|name| !name.is_empty())
        .map(|name| name.replace('_', "-"))
        .collect()
}

/// An exact match, or else the same language from another region.
fn choose<'a>(wanted: &[String], available: &[&'a str]) -> &'a str {
    let language = |name: &str| name.split('-').next().unwrap_or(name).to_lowercase();
    wanted
        .iter()
        .find_map(|want| {
            available
                .iter()
                .find(|name| name.eq_ignore_ascii_case(want))
                .or_else(|| {
                    available
                        .iter()
                        .find(|name| language(name) == language(want))
                })
        })
        .copied()
        .unwrap_or(available[0])
}

/// `max_size` becomes `Max size`. Only for names this app has no text for.
fn humanize(key: &str) -> String {
    let text: Cow<str> = key.replace('_', " ").into();
    let mut chars = text.chars();
    match chars.next() {
        Some(first) => first.to_uppercase().chain(chars).collect(),
        None => String::new(),
    }
}

#[cfg(test)]
mod desktop_entry;

#[cfg(test)]
pub mod tests {
    use std::collections::{BTreeSet, HashSet};

    use super::*;

    /// Every translated text starts with this in the test language.
    pub const MARK: char = '¤';

    /// A second language, for tests that change it.
    pub const OTHER: (&str, [&str; 4]) = (
        "zxx",
        [
            "language-name = Zzz\napp-title = Zumbriel\nsave = Zave\nunsaved = Zunsaved\n",
            "section-layout = Zarrangement\nsetting-app-settings-language = Zlanguage\n",
            "",
            "",
        ],
    );

    /// A test language that marks everything that went through translation.
    pub fn marked() -> Text {
        let mut text = Text::new("en-US");
        for bundle in &mut text.bundles {
            bundle.set_transform(Some(|text| format!("{MARK}{text}").into()));
        }
        text
    }

    fn strings(values: &[&str]) -> Vec<String> {
        values.iter().map(|v| (*v).to_owned()).collect()
    }

    #[test]
    fn language_follows_the_session() {
        let read = |set: &[(&str, &str)]| {
            wanted(|name| {
                set.iter()
                    .find(|(n, _)| *n == name)
                    .map(|(_, v)| (*v).to_owned())
            })
        };
        assert_eq!(read(&[("LANG", "pt_BR.UTF-8")]), ["pt-BR"]);
        assert_eq!(
            read(&[("LANG", "en_US.UTF-8"), ("LC_ALL", "de_DE@euro")]),
            ["de-DE"]
        );
        assert_eq!(
            read(&[("LANG", "pt_BR.UTF-8"), ("LANGUAGE", "pt:es")]),
            ["pt", "es", "pt-BR"]
        );
        assert!(read(&[("LANG", "C.UTF-8"), ("LANGUAGE", "pt")]).is_empty());

        let available = ["en", "pt-BR", "pt-PT", "de"];
        assert_eq!(choose(&strings(&["pt-PT"]), &available), "pt-PT");
        assert_eq!(choose(&strings(&["pt"]), &available), "pt-BR");
        assert_eq!(choose(&strings(&["de-AT"]), &available), "de");
        assert_eq!(choose(&strings(&["ja", "de"]), &available), "de");
        assert_eq!(choose(&strings(&["ja"]), &available), "en");
    }

    #[test]
    fn lang02_every_language_is_offered_by_its_own_name() {
        let names: Vec<_> = Text::languages().collect();
        assert_eq!(names[0], ("en-US", "English"));
        for (language, files) in LOCALES {
            assert!(names.iter().any(|(id, _)| id == language), "{language}");
            let own = ids(files[0]).any(|id| id == "language-name");
            assert!(own, "{language} does not say its name");
        }
        let unique: HashSet<_> = names.iter().map(|(_, name)| name).collect();
        assert_eq!(unique.len(), names.len());
    }

    #[test]
    fn lang02_a_language_the_app_lacks_means_system_default() {
        let session = Text::from_environment().get("save");
        assert_eq!(Text::of(Some("xx-XX")).get("save"), session);
        assert_eq!(Text::of(None).get("save"), session);
        assert_eq!(Text::of(Some("zxx")).get("save"), "Zave");
        assert_eq!(Text::of(Some("en-US")).get("save"), "Save");
    }

    #[test]
    fn missing_translations_fall_back_to_english() {
        let mut text = Text::new("en-US");
        text.bundles
            .insert(0, bundle("pt-BR", &["save = Salvar\n"]));
        assert_eq!(text.get("save"), "Salvar");
        assert_eq!(text.get("discard"), "Discard");
    }

    #[test]
    fn messages_choose_a_plural_form() {
        let text = Text::new("en-US");
        let drifted = |count| text.with("banner-drifted", &[("count", count), ("files", "x")]);
        assert!(drifted("1").starts_with("A file was"));
        assert!(drifted("2").starts_with("Files were"));
    }

    #[test]
    fn choices_can_be_worded_for_one_setting() {
        let text = Text::new("en-US");
        assert_eq!(text.choice("appearance.title_bar.mode", "off"), "Never");
        assert_eq!(text.choice("input.focus.follows_mouse", "off"), "Off");
        assert_eq!(text.choice("some.new_setting", "very_new"), "Very new");
    }

    #[test]
    fn unknown_settings_get_a_readable_name() {
        let (name, description) = Text::new("en-US").setting("layout.new_thing.max_size");
        assert_eq!(name, "New thing max size");
        assert!(description.is_empty());
        for path in ["output.<name>.new_thing", "window_rule[].new_thing"] {
            assert_eq!(Text::new("en-US").setting(path).0, "New thing", "{path}");
        }
    }

    #[test]
    fn look04_descriptions_say_when_a_restart_is_needed() {
        let text = Text::new("en-US");
        let note = "Needs a restart of Umbriel.";
        let description = text.setting("drm.ignored_devices").1;
        assert_eq!(
            description,
            format!("Cards Umbriel should leave alone. {note}")
        );
        assert!(
            !text
                .setting("general.xwayland_primary_output")
                .1
                .contains(note)
        );
        // Also for a setting this app has no text for.
        assert_eq!(text.setting("drm.new_thing").1, note);
    }

    #[test]
    fn setting_names_are_unique_in_every_language() {
        const COLLECTIONS: &[&str] = &[
            "setting-window_rule-",
            "setting-layer_rule-",
            "setting-input-device-",
            "setting-workspace-",
            "setting-scratchpad-",
            "setting-security_context_rule-",
            "setting-effects-preset-any-",
            "setting-effects-pool-any-",
        ];
        for (language, files) in LOCALES {
            let text = Text::new(language);
            let mut names = HashSet::new();
            for id in ids(files[1]).filter(|id| id.starts_with("setting-")) {
                let scope = COLLECTIONS
                    .iter()
                    .copied()
                    .find(|prefix| id.starts_with(prefix))
                    .unwrap_or("");
                let name = text.get(id);
                assert!(
                    names.insert((scope, name.clone())),
                    "{language}: {name} is used twice in scope {scope:?}"
                );
            }
        }
    }

    /// The variables a message uses, for each id and attribute.
    fn variables(files: &[&str]) -> std::collections::BTreeMap<String, BTreeSet<String>> {
        let mut found = std::collections::BTreeMap::<_, BTreeSet<_>>::new();
        for file in files {
            let mut id = "";
            for line in file.lines().filter(|line| !line.starts_with('#')) {
                if let Some(next) = ids(line).next() {
                    id = next;
                }
                if id.is_empty() {
                    continue;
                }
                let names = found.entry(id.to_owned()).or_default();
                for rest in line.split('$').skip(1) {
                    let end = rest
                        .find(|c: char| !c.is_ascii_alphanumeric())
                        .unwrap_or(rest.len());
                    names.insert(rest[..end].to_owned());
                }
            }
        }
        found
    }

    #[test]
    fn translations_match_the_english_ids_and_variables() {
        let english = variables(&LOCALES[0].1);
        for (language, files) in &LOCALES[1..] {
            for (id, names) in variables(files) {
                let expected = english
                    .get(&id)
                    .unwrap_or_else(|| panic!("{language}: {id} does not exist in English"));
                assert!(
                    names.is_subset(expected),
                    "{language}: {id} uses unknown variables"
                );
            }
        }
    }

    /// The app falls back to English for gaps, so nothing else would point them out.
    #[test]
    fn lang01_translations_are_complete() {
        /// Each message, and each attribute with the message it belongs to.
        fn parts(files: &[&str]) -> BTreeSet<String> {
            let mut parts = BTreeSet::new();
            let mut id = "";
            for line in files.iter().flat_map(|file| file.lines()) {
                if let Some(next) = ids(line).next() {
                    id = next;
                    parts.insert(id.to_owned());
                } else if let Some((name, _)) = line
                    .strip_prefix("    .")
                    .and_then(|rest| rest.split_once(" ="))
                {
                    parts.insert(format!("{id}.{name}"));
                }
            }
            parts
        }
        let english = parts(&LOCALES[0].1);
        for (language, files) in &LOCALES[1..] {
            let own = parts(files);
            let missing: Vec<_> = english.difference(&own).collect();
            assert!(missing.is_empty(), "{language} lacks {missing:?}");
        }
        // A variable left out would hide a file name or a reason.
        let english = variables(&LOCALES[0].1);
        for (language, files) in &LOCALES[1..] {
            assert_eq!(variables(files), english, "{language}");
        }
    }

    #[test]
    fn lang01_action_names_are_unique_in_every_language() {
        for (language, files) in LOCALES {
            let text = Text::new(language);
            let mut names = HashSet::new();
            let actions = ids(files[3])
                .filter(|id| id.starts_with("action-") && !id.starts_with("action-group-"));
            for id in actions {
                assert!(
                    names.insert(text.get(id)),
                    "{language}: {id} shares its name"
                );
            }
        }
    }

    #[test]
    fn lang01_brazilian_portuguese_is_offered_and_used() {
        assert!(Text::languages().any(|language| language == ("pt-BR", "Português (Brasil)")));
        let text = Text::of(Some("pt-BR"));
        assert_eq!(text.get("save"), "Salvar");
        let left = |count| text.with("keep-countdown", &[("count", count)]);
        assert!(left("1").ends_with("em 1 segundo."));
        assert!(left("2").ends_with("em 2 segundos."));
        // Choices agree with the word they belong to.
        let kinds = "layout.new_exits_fullscreen";
        assert_eq!(text.choice(kinds, "floating"), "Flutuantes");
        assert_eq!(text.choice("window_rule[].title_bar", "off"), "Nunca");
    }

    #[test]
    fn code_and_messages_use_the_same_ids() {
        let source = [
            include_str!("app.rs"),
            include_str!("app/about.rs"),
            include_str!("app/animations.rs"),
            include_str!("app/app_settings.rs"),
            include_str!("app/backups.rs"),
            include_str!("app/corners.rs"),
            include_str!("app/curves.rs"),
            include_str!("app/effects.rs"),
            include_str!("app/environment.rs"),
            include_str!("app/global_shortcuts.rs"),
            include_str!("app/groups.rs"),
            include_str!("app/keybinds.rs"),
            include_str!("app/list.rs"),
            include_str!("app/recorder.rs"),
            include_str!("app/updates.rs"),
            include_str!("arrange.rs"),
            include_str!("control.rs"),
            include_str!("control/acceleration.rs"),
            include_str!("control/action.rs"),
            include_str!("control/color.rs"),
            include_str!("control/curve.rs"),
            include_str!("control/graphics.rs"),
            include_str!("control/installed.rs"),
            include_str!("main.rs"),
            include_str!("sidebar.rs"),
            include_str!("text.rs"),
            include_str!("text/desktop_entry.rs"),
        ]
        // Only strip top-level test sections; field/method `#[cfg(test)]` items are indented.
        .map(|file| file.split("\n#[cfg(test)]\n").next().unwrap())
        .concat();
        let quoted: HashSet<&str> = source.split('"').collect();
        for id in ids(LOCALES[0].1[0]) {
            assert!(quoted.contains(id), "{id} is never used");
        }
        let known: HashSet<&str> = ids(LOCALES[0].1[0]).collect();
        let compact: String = source.split_whitespace().collect();
        for call in ["text.get(\"", "text.with(\"", "self.get(\"", "self.with(\""] {
            for rest in compact.split(call).skip(1) {
                let id = rest.split('"').next().unwrap();
                assert!(known.contains(id), "{id} has no text");
            }
        }
    }

    #[test]
    fn key01_newer_actions_get_a_readable_name() {
        let action = Action {
            name: "window-do-magic".into(),
            group: "Magic & more".into(),
            description: "Does magic".into(),
            forms: vec![Vec::new()],
        };
        let text = Text::new("en-US");
        let named = |name: &str, description: &str| (name.to_owned(), description.to_owned());
        assert_eq!(text.action(&action), named("Window do magic", "Does magic"));
        assert_eq!(text.action_group(&action.group), "Magic & more");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key01_every_action_and_argument_has_text() {
        let actions = umbriel_config_core::umbriel::Umbriel::default()
            .actions()
            .unwrap();
        assert!(!actions.is_empty());
        let text = Text::new("en-US");
        let mut used = BTreeSet::new();
        let mut names = HashSet::new();
        for action in &actions {
            let id = format!("action-{}", action.name);
            for attribute in [None, Some("description")] {
                let found = text.find(&id, attribute, &[]);
                assert!(found.is_some(), "{id} {attribute:?}");
            }
            assert!(names.insert(text.action(action).0), "{id} shares its name");
            let group = text.action_group(&action.group);
            assert!(
                ids(LOCALES[0].1[3]).any(|id| text.get(id) == group),
                "{group}"
            );
            used.insert(id);
            used.extend(crate::control::action::text_ids(action));
        }
        for id in &used {
            assert!(text.optional(id).is_some(), "{id} has no text");
        }
        // No text for an action or argument that does not exist.
        for id in ids(LOCALES[0].1[3]) {
            let checked = id.starts_with("action-") && !id.starts_with("action-group-")
                || id.starts_with("form-") && id != "form-current"
                || id.starts_with("argument-") && !id.ends_with("-help") && id != "argument-form";
            assert!(!checked || used.contains(id), "{id} is never used");
        }
    }

    #[test]
    fn list09_every_sandbox_permission_has_name_and_description() {
        let text = Text::new("en-US");
        let mut names = HashSet::new();
        let mut known_ids = BTreeSet::new();
        for &global in umbriel_config_core::sandbox::KNOWN_PERMISSIONS {
            let (name, description) = text
                .sandbox_permission(global)
                .unwrap_or_else(|| panic!("{global} has no sandbox permission text"));
            assert!(!name.is_empty(), "{global} name is empty");
            assert!(!description.is_empty(), "{global} description is empty");
            assert!(
                names.insert(name.clone()),
                "sandbox permission name {name:?} is used twice"
            );
            known_ids.insert(format!("sandbox-permission-{global}"));
        }
        for id in ids(LOCALES[0].1[1]).filter(|id| id.starts_with("sandbox-permission-")) {
            assert!(
                known_ids.contains(id),
                "{id} does not match any entry in sandbox::KNOWN_PERMISSIONS"
            );
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn everything_in_the_schema_has_text() {
        let schema = umbriel_config_core::umbriel::Umbriel::default()
            .schema()
            .unwrap();
        let text = Text::new("en-US");
        for section in schema
            .sections()
            .into_iter()
            .chain(crate::sidebar::OWN.map(str::to_owned))
        {
            for attribute in [None, Some("description")] {
                let found = text.find(&format!("section-{section}"), attribute, &[]);
                assert!(found.is_some(), "{section} {attribute:?}");
            }
        }
        for opt in schema
            .editable()
            .chain(schema.per_monitor())
            .chain(schema.per_entry("window_rule"))
            .chain(schema.per_entry("layer_rule"))
            .chain(schema.per_entry("input.device"))
            .chain(schema.per_entry("workspace"))
            .chain(schema.per_entry("scratchpad"))
            .chain(schema.per_entry("security_context_rule"))
            .chain(schema.per_effect_preset())
            .chain(schema.per_effect_pool())
        {
            let id = setting_id(&opt.path);
            for attribute in [None, Some("description")] {
                assert!(
                    text.find(&id, attribute, &[]).is_some(),
                    "{id} {attribute:?}"
                );
            }
            if opt.kind == "enum" {
                for value in &opt.values {
                    let shared = text.find(&format!("choice-{value}"), None, &[]);
                    assert!(shared.is_some(), "{id} {value}");
                }
            }
        }
    }
}
