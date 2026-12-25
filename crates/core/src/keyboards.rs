//! Keyboard layouts and variants known to XKB, and the two settings that pair them by position.

use std::collections::HashMap;
use std::fs;
use std::path::{Path, PathBuf};

use crate::{Table, Value};

/// XKB drops the layouts after the fourth.
pub const MAX_LAYOUTS: usize = 4;

/// What XKB offers. Names are in English, as in its own list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Catalog {
    /// Code and name, by name.
    layouts: Vec<(String, String)>,
    /// Code and name of the variants of each layout.
    variants: HashMap<String, Vec<(String, String)>>,
}

impl Catalog {
    /// Empty if the list of XKB is missing.
    pub fn installed() -> Self {
        let roots = std::env::var_os("XKB_CONFIG_ROOT")
            .map(PathBuf::from)
            .into_iter()
            .chain([
                "/usr/share/X11/xkb".into(),
                "/usr/share/xkeyboard-config-2".into(),
            ]);
        Self::from_roots(roots)
    }

    fn from_roots(roots: impl IntoIterator<Item = PathBuf>) -> Self {
        roots
            .into_iter()
            .flat_map(|root| ["evdev.lst", "base.lst"].map(|file| root.join("rules").join(file)))
            .find_map(|path| read(&path))
            .unwrap_or_default()
    }

    /// Reads the format of `evdev.lst`.
    pub fn parse(text: &str) -> Self {
        let mut catalog = Self::default();
        let mut section = "";
        for line in text.lines() {
            if let Some(name) = line.strip_prefix('!') {
                section = name.trim();
                continue;
            }
            let Some((code, name)) = line.trim().split_once(char::is_whitespace) else {
                continue;
            };
            let name = name.trim();
            match section {
                "layout" => catalog.layouts.push((code.into(), name.into())),
                // `intl  us: English (US, intl., with dead keys)`
                "variant" => {
                    if let Some((layout, name)) = name.split_once(':') {
                        let variants = catalog.variants.entry(layout.trim().into()).or_default();
                        variants.push((code.into(), name.trim().into()));
                    }
                }
                _ => {}
            }
        }
        catalog
            .layouts
            .sort_by_cached_key(|(_, name)| name.to_lowercase());
        catalog
    }

    pub fn layouts(&self) -> &[(String, String)] {
        &self.layouts
    }

    pub fn variants(&self, layout: &str) -> &[(String, String)] {
        self.variants.get(layout).map_or(&[], Vec::as_slice)
    }

    /// The code itself for a layout that is not in the list.
    pub fn layout_name<'a>(&'a self, code: &'a str) -> &'a str {
        let known = self.layouts.iter().find(|(known, _)| known == code);
        known.map_or(code, |(_, name)| name)
    }
}

fn read(path: &Path) -> Option<Catalog> {
    let catalog = Catalog::parse(&fs::read_to_string(path).ok()?);
    (!catalog.layouts.is_empty()).then_some(catalog)
}

/// One keyboard layout with its variant, which is empty for the usual one.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layout {
    pub code: String,
    pub variant: String,
}

/// Layouts in the user's order. They are changed together with their variants, because Umbriel
/// ignores all of them when one gets a variant it does not have, or when variants are left over.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Layouts(pub Vec<Layout>);

impl Layouts {
    /// Reads the values of `layout` and `variant`. Variants without a layout are left out.
    pub fn parse(layout: &str, variant: &str) -> Self {
        if layout.trim().is_empty() {
            return Self::default();
        }
        let mut variants = variant.split(',').map(str::trim);
        let pair = |code: &str| Layout {
            code: code.trim().to_owned(),
            variant: variants.next().unwrap_or_default().to_owned(),
        };
        Self(layout.split(',').map(pair).collect())
    }

    /// The value of `layout`.
    pub fn codes(&self) -> String {
        let codes: Vec<_> = self.0.iter().map(|l| l.code.as_str()).collect();
        codes.join(",")
    }

    /// The value of `variant`, empty when no layout has one.
    pub fn variants(&self) -> String {
        if self.0.iter().all(|l| l.variant.is_empty()) {
            return String::new();
        }
        let variants: Vec<_> = self.0.iter().map(|l| l.variant.as_str()).collect();
        variants.join(",")
    }

    /// Replaces the layout at `index`, or adds one at the end. A new layout starts without a
    /// variant. Several typed with commas become several.
    pub fn put(&mut self, index: usize, codes: &str) {
        let codes = codes.split(',').map(str::trim).filter(|c| !c.is_empty());
        let new: Vec<_> = codes
            .map(|code| Layout {
                code: code.to_owned(),
                variant: String::new(),
            })
            .collect();
        if !new.is_empty() {
            let end = (index + 1).min(self.0.len());
            self.0.splice(index.min(end)..end, new);
        }
    }

    /// A comma would shift the variants of the layouts after this one, so the text ends there.
    pub fn set_variant(&mut self, index: usize, variant: &str) {
        if let Some(layout) = self.0.get_mut(index) {
            let variant = variant.split(',').next().unwrap_or_default();
            layout.variant = variant.trim().to_owned();
        }
    }

    /// Both settings in one table, the way they are previewed.
    pub fn to_table(&self) -> Table {
        Table::from_iter([
            ("layout".to_owned(), Value::String(self.codes())),
            ("variant".to_owned(), Value::String(self.variants())),
        ])
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const LIST: &str = "! model\n  pc105  Generic 105-key PC\n\n! layout\n  us   English (US)\n  \
        br   Portuguese (Brazil)\n  de   German\n\n! variant\n  \
        intl  us: English (US, intl., with dead keys)\n  dvorak  us: English (Dvorak)\n  \
        dvorak  br: Portuguese (Brazil, Dvorak)\n\n! option\n  caps  Caps Lock behavior\n";

    #[test]
    fn look03_layouts_and_variants_have_names() {
        let temp = tempfile::tempdir().unwrap();
        let root = temp.path().join("xkb");
        fs::create_dir_all(root.join("rules")).unwrap();
        fs::write(root.join("rules/evdev.lst"), LIST).unwrap();
        let catalog = Catalog::from_roots([temp.path().join("missing"), root]);
        let names: Vec<_> = catalog.layouts().iter().map(|(_, n)| n.as_str()).collect();
        assert_eq!(names, ["English (US)", "German", "Portuguese (Brazil)"]);
        assert_eq!(
            catalog.variants("br"),
            [("dvorak".into(), "Portuguese (Brazil, Dvorak)".into())]
        );
        assert_eq!(
            catalog.variants("us")[0].1,
            "English (US, intl., with dead keys)"
        );
        assert!(catalog.variants("de").is_empty());
        assert_eq!(catalog.layout_name("br"), "Portuguese (Brazil)");
        assert_eq!(catalog.layout_name("mine"), "mine");
    }

    #[test]
    fn look03_a_missing_list_offers_nothing() {
        let temp = tempfile::tempdir().unwrap();
        let catalog = Catalog::from_roots([temp.path().to_owned()]);
        assert_eq!(catalog, Catalog::default());
    }

    #[test]
    fn look03_variants_stay_with_their_layout() {
        let mut layouts = Layouts::parse("us, br,de", "intl,,nodeadkeys");
        layouts.0.swap(0, 1);
        assert_eq!(layouts.codes(), "br,us,de");
        assert_eq!(layouts.variants(), ",intl,nodeadkeys");
        layouts.0.remove(1);
        assert_eq!(layouts.variants(), ",nodeadkeys");
        // The variant belonged to German.
        layouts.put(1, "fr");
        assert_eq!(
            (layouts.codes(), layouts.variants()),
            ("br,fr".into(), "".into())
        );
    }

    #[test]
    fn look03_leftover_variants_are_dropped() {
        assert_eq!(Layouts::parse("us", "a,b,c").variants(), "a");
        assert_eq!(Layouts::parse("us,br", "intl").variants(), "intl,");
        assert_eq!(Layouts::parse("", "intl"), Layouts::default());
    }

    #[test]
    fn look03_typed_commas_do_not_shift_variants() {
        let mut layouts = Layouts::parse("us,br", "intl,dvorak");
        layouts.put(0, "de, fr");
        assert_eq!(layouts.codes(), "de,fr,br");
        assert_eq!(layouts.variants(), ",,dvorak");
        layouts.set_variant(0, "one,two");
        assert_eq!(layouts.variants(), "one,,dvorak");
        layouts.put(3, "us");
        assert_eq!(layouts.codes(), "de,fr,br,us");
        layouts.put(0, " , ");
        assert_eq!(layouts.codes(), "de,fr,br,us");
    }
}
