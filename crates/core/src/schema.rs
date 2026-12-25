//! The option list printed by `umbriel config schema --json`.

use serde::Deserialize;
use serde_json::Value;

/// The versions of Umbriel this app was tested with. Add one after the whole merge gate passed with
/// it installed, here and in the README.
pub const TESTED_VERSIONS: &[&str] = &["1.1.0"];

#[derive(Debug, Clone)]
pub struct Schema {
    /// Empty if Umbriel does not tell.
    pub version: String,
    pub options: Vec<Opt>,
}

#[derive(Debug, Clone)]
pub struct Opt {
    /// Dotted path. `<name>` is a user-chosen key and `name[]` an array-of-tables entry.
    pub path: String,
    /// The type. Empty if it is written in a way this app does not know.
    pub kind: String,
    pub format: Option<String>,
    /// Never above `max`.
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub values: Vec<String>,
    pub default: Option<Value>,
}

impl Opt {
    /// Leaves out what a newer Umbriel describes in an unknown way, so that one new setting cannot
    /// hide all others. `None` without a path.
    fn read(raw: &Value) -> Option<Self> {
        let text = |key: &str| raw.get(key).and_then(Value::as_str).map(str::to_owned);
        let number = |key: &str| raw.get(key).and_then(Value::as_f64);
        let (min, max) = match (number("min"), number("max")) {
            (Some(min), Some(max)) if min > max => (None, None),
            limits => limits,
        };
        let values = raw.get("values").and_then(Value::as_array);
        Some(Self {
            path: text("path").filter(|path| !path.is_empty())?,
            kind: text("type").unwrap_or_default(),
            format: text("format"),
            min,
            max,
            // Saving some of them as texts would be wrong if others are not.
            values: values
                .and_then(|all| all.iter().map(|v| v.as_str().map(str::to_owned)).collect())
                .unwrap_or_default(),
            default: raw.get("default").filter(|v| !v.is_null()).cloned(),
        })
    }

    pub fn segments(&self) -> Vec<String> {
        self.path.split('.').map(str::to_owned).collect()
    }

    /// True for options with one fixed location, which a generic control can edit.
    pub fn is_fixed(&self) -> bool {
        !self.path.contains('<') && !self.path.contains("[]")
    }
}

impl Schema {
    pub fn parse(json: &str) -> Result<Self, serde_json::Error> {
        #[derive(Deserialize)]
        struct Raw {
            #[serde(default)]
            version: Value,
            options: Vec<Value>,
        }
        let raw: Raw = serde_json::from_str(json)?;
        Ok(Self {
            version: raw.version.as_str().unwrap_or_default().to_owned(),
            options: raw.options.iter().filter_map(Opt::read).collect(),
        })
    }

    /// Whether this app was tested with this version of Umbriel.
    pub fn is_tested(&self) -> bool {
        TESTED_VERSIONS.contains(&self.version.as_str())
    }

    pub fn option(&self, path: &str) -> Option<&Opt> {
        self.options.iter().find(|o| o.path == path)
    }

    /// Whether this holds a value, rather than only grouping other settings.
    fn holds_value(&self, opt: &Opt) -> bool {
        // `environment` is a plain table in the schema, but its keys are the user's.
        let open = || {
            let child = format!("{}.<name>", opt.path);
            self.options.iter().any(|other| other.path == child)
        };
        opt.kind != "table" || open()
    }

    /// Settings the app lists: values with one fixed location, and collections the user fills in.
    pub fn editable(&self) -> impl Iterator<Item = &Opt> {
        self.options.iter().filter(|o| {
            let include = o.path.split('.').next() == Some("include");
            o.is_fixed() && !include && self.holds_value(o)
        })
    }

    /// Settings with this beginning. Those of a collection further inside have no fixed place, so
    /// only the collection itself is among them.
    fn inside(&self, prefix: String) -> impl Iterator<Item = &Opt> {
        self.options.iter().filter(move |o| {
            o.path
                .strip_prefix(&prefix)
                .is_some_and(|rest| !rest.contains('<') && !rest.contains("[]"))
                && self.holds_value(o)
        })
    }

    /// Settings each monitor has.
    pub fn per_monitor(&self) -> impl Iterator<Item = &Opt> {
        self.inside("output.<name>.".into())
    }

    /// Leaf settings an entry of an `array_of_tables` collection (such as `window_rule` or
    /// `input.device`) can have.
    pub fn per_entry(&self, collection: &str) -> impl Iterator<Item = &Opt> {
        self.inside(format!("{collection}[]."))
    }

    /// Leaf settings each effect preset (`effects.preset.<name>.*`) can have.
    pub fn per_effect_preset(&self) -> impl Iterator<Item = &Opt> {
        self.inside("effects.preset.<name>.".into())
    }

    /// Leaf settings each effect group (`effects.pool.<name>.*`) can have.
    pub fn per_effect_pool(&self) -> impl Iterator<Item = &Opt> {
        self.inside("effects.pool.<name>.".into())
    }

    /// Top-level keys in alphabetical order, without `include`, which the app owns.
    pub fn sections(&self) -> Vec<String> {
        let names: std::collections::BTreeSet<_> = self
            .options
            .iter()
            .filter_map(|o| o.path.split('.').next())
            .map(|name| name.trim_end_matches("[]").to_owned())
            .filter(|name| name != "include")
            .collect();
        names.into_iter().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn newer() -> Schema {
        Schema::parse(include_str!("../tests/data/newer-schema.json")).unwrap()
    }

    fn paths<'a>(options: impl Iterator<Item = &'a Opt>) -> Vec<&'a str> {
        options.map(|o| o.path.as_str()).collect()
    }

    #[test]
    fn rel03_unknown_forms_do_not_reject_the_schema() {
        let schema = newer();
        let odd = schema.option("future.odd").unwrap();
        assert_eq!(odd.kind, "");
        assert_eq!((odd.min, odd.max), (None, None));
        assert!(odd.format.is_none() && odd.values.is_empty() && odd.default.is_none());
        let reversed = schema.option("future.reversed").unwrap();
        assert_eq!((reversed.min, reversed.max), (None, None));
        // The rest is read as usual.
        let gap = schema.option("layout.gap").unwrap();
        assert_eq!((gap.kind.as_str(), gap.max), ("int", Some(100.0)));
        // Something else than a schema is still an error.
        assert!(Schema::parse("{}").is_err());
        assert!(Schema::parse("not json").is_err());
    }

    #[test]
    fn rel03_only_tested_versions_count_as_tested() {
        assert!(!newer().is_tested());
        for version in TESTED_VERSIONS {
            let json = format!(r#"{{"version": "{version}", "options": []}}"#);
            assert!(Schema::parse(&json).unwrap().is_tested());
        }
        let unknown = Schema::parse(r#"{"options": []}"#).unwrap();
        assert!(unknown.version.is_empty() && !unknown.is_tested());
    }

    #[test]
    fn rel03_unknown_settings_are_listed() {
        let schema = newer();
        let listed = paths(schema.editable());
        for path in ["future.odd", "future.shape", "include_rules", "standalone"] {
            assert!(listed.contains(&path), "{path}");
        }
        assert!(!listed.contains(&"include.files"));
        assert!(schema.sections().contains(&"future".to_owned()));
        assert!(paths(schema.per_monitor()).contains(&"output.<name>.future_glow"));
    }

    #[test]
    fn rel03_nested_collections_are_not_plain_settings() {
        let schema = newer();
        assert_eq!(
            paths(schema.per_entry("window_rule")),
            [
                "window_rule[].match.app_id",
                "window_rule[].future_mark",
                "window_rule[].future_shape",
                "window_rule[].future_steps",
                "window_rule[].future_variables",
            ]
        );
    }
}
