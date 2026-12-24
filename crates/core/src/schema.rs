//! The option list printed by `umbriel config schema --json`.

use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
pub struct Schema {
    pub version: String,
    pub options: Vec<Opt>,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Opt {
    /// Dotted path. `<name>` is a user-chosen key and `name[]` an array-of-tables entry.
    pub path: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub format: Option<String>,
    pub min: Option<f64>,
    pub max: Option<f64>,
    #[serde(default)]
    pub values: Vec<String>,
    pub default: Option<serde_json::Value>,
}

impl Opt {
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
        serde_json::from_str(json)
    }

    pub fn option(&self, path: &str) -> Option<&Opt> {
        self.options.iter().find(|o| o.path == path)
    }

    /// Settings the app lists: values with one fixed location, and collections the user fills in.
    pub fn editable(&self) -> impl Iterator<Item = &Opt> {
        self.options.iter().filter(|o| {
            // `environment` is a plain table in the schema, but its keys are the user's.
            let open = || {
                let child = format!("{}.<name>", o.path);
                self.options.iter().any(|other| other.path == child)
            };
            o.is_fixed() && !o.path.starts_with("include") && (o.kind != "table" || open())
        })
    }

    /// Settings each monitor has.
    pub fn per_monitor(&self) -> impl Iterator<Item = &Opt> {
        self.options
            .iter()
            .filter(|o| o.path.starts_with("output.<name>.") && o.kind != "table")
    }

    /// Leaf settings an entry of an `array_of_tables` collection (such as `window_rule` or
    /// `input.device`) can have.
    pub fn per_entry<'a>(&'a self, collection: &str) -> impl Iterator<Item = &'a Opt> {
        let prefix = format!("{collection}[].");
        self.options
            .iter()
            .filter(move |o| o.path.starts_with(&prefix) && o.kind != "table")
    }

    /// Leaf settings each effect preset (`effects.preset.<name>.*`) can have.
    pub fn per_effect_preset(&self) -> impl Iterator<Item = &Opt> {
        self.options
            .iter()
            .filter(|o| o.path.starts_with("effects.preset.<name>.") && o.kind != "table")
    }

    /// Leaf settings each effect group (`effects.pool.<name>.*`) can have.
    pub fn per_effect_pool(&self) -> impl Iterator<Item = &Opt> {
        self.options
            .iter()
            .filter(|o| o.path.starts_with("effects.pool.<name>.") && o.kind != "table")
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
