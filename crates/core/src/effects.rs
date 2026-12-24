//! Bundled Umbriel effects, custom presets (`effects.preset.*`), and effect groups
//! (`effects.pool.*`) for UI-013.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use toml::{Table, Value};

use crate::merge::External;
use crate::schema::Schema;
use crate::value;

/// Where Umbriel installs its bundled effects.
pub const BUNDLED_DIR: &str = "/usr/share/umbriel/effects";

/// Effect kinds, pool kinds, picking orders, and defaults read from `umbriel config schema --json`.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct SchemaOptions {
    pub preset_kinds: Vec<String>,
    pub pool_kinds: Vec<String>,
    pub pool_selections: Vec<String>,
    pub default_pool_selection: Option<String>,
}

impl SchemaOptions {
    pub fn from_schema(schema: &Schema) -> Self {
        let values = |path: &str| {
            schema
                .option(path)
                .map(|opt| opt.values.clone())
                .unwrap_or_default()
        };
        let pool_selections = values("effects.pool.<name>.selection");
        let default_pool_selection = schema
            .option("effects.pool.<name>.selection")
            .and_then(|opt| opt.default.as_ref())
            .and_then(serde_json::Value::as_str)
            .map(str::to_owned)
            .or_else(|| pool_selections.first().cloned());
        Self {
            preset_kinds: values("effects.preset.<name>.kind"),
            pool_kinds: values("effects.pool.<name>.kind"),
            pool_selections,
            default_pool_selection,
        }
    }

    pub fn default_preset_kind(&self) -> &str {
        self.preset_kinds.first().map_or("", String::as_str)
    }

    pub fn default_pool_kind(&self) -> &str {
        self.pool_kinds.first().map_or("", String::as_str)
    }

    pub fn default_pool_selection(&self) -> &str {
        self.default_pool_selection.as_deref().unwrap_or("")
    }
}

/// A bundled effect discovered from `<dir>/*/*/effect.toml`.
#[derive(Debug, Clone, PartialEq)]
pub struct BundledEffect {
    pub name: String,
    pub kind: String,
    pub include_path: PathBuf,
    /// Parsed `[effects.preset.<name>]` table with `shader` resolved to an absolute path.
    pub defaults: Table,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BundledState {
    Off,
    Included,
    Customized,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameError {
    Empty,
    Duplicate,
}

/// Discovers bundled effects installed with Umbriel.
pub fn discover() -> Vec<BundledEffect> {
    discover_in(Path::new(BUNDLED_DIR))
}

/// Discovers bundled effects under `dir` (recursively looking for `effect.toml` files).
pub fn discover_in(dir: &Path) -> Vec<BundledEffect> {
    let mut files = Vec::new();
    collect_effect_files(dir, 0, &mut files);
    files.sort();

    let mut found = Vec::new();
    for path in files {
        let Ok(text) = std::fs::read_to_string(&path) else {
            continue;
        };
        let Ok(table) = text.parse::<Table>() else {
            continue;
        };
        let Some(presets) = table
            .get("effects")
            .and_then(|e| e.get("preset"))
            .and_then(Value::as_table)
        else {
            continue;
        };
        let base_dir = path.parent().unwrap_or(Path::new("/"));
        for (name, preset) in presets {
            let Some(mut defaults) = preset.as_table().cloned() else {
                continue;
            };
            let Some(kind) = defaults
                .get("kind")
                .and_then(Value::as_str)
                .map(str::to_owned)
            else {
                continue;
            };
            if let Some(Value::String(shader)) = defaults.get_mut("shader")
                && !shader.is_empty()
                && !shader.starts_with(['/', '~'])
            {
                *shader = normalize(&base_dir.join(&shader))
                    .to_string_lossy()
                    .into_owned();
            }
            found.push(BundledEffect {
                name: name.clone(),
                kind,
                include_path: normalize(&path),
                defaults,
            });
        }
    }
    found.sort_by(|a, b| a.kind.cmp(&b.kind).then_with(|| a.name.cmp(&b.name)));
    let mut seen = BTreeSet::new();
    found.retain(|effect| seen.insert(effect.name.clone()));
    found
}

fn collect_effect_files(dir: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if depth > 4 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            collect_effect_files(&path, depth + 1, out);
        } else if path.file_name().is_some_and(|name| name == "effect.toml") {
            out.push(path);
        }
    }
}

fn normalize(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for part in path.components() {
        match part {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            part => out.push(part),
        }
    }
    out
}

fn same_path(a: &Path, b: &Path) -> bool {
    a == b || normalize(a) == normalize(b)
}

pub fn owned_preset<'a>(owned: &'a Table, name: &str) -> Option<&'a Table> {
    owned
        .get("effects")
        .and_then(|e| e.get("preset"))
        .and_then(|p| p.get(name))
        .and_then(Value::as_table)
}

pub fn owned_pool<'a>(owned: &'a Table, name: &str) -> Option<&'a Table> {
    owned
        .get("effects")
        .and_then(|e| e.get("pool"))
        .and_then(|p| p.get(name))
        .and_then(Value::as_table)
}

pub fn is_included(effect_includes: &[PathBuf], external: &[External], path: &Path) -> bool {
    effect_includes.iter().any(|p| same_path(p, path))
        || external
            .iter()
            .any(|e| !e.optional && same_path(&e.path, path))
}

pub fn bundled_state(
    owned: &Table,
    effect_includes: &[PathBuf],
    external: &[External],
    bundled: &BundledEffect,
) -> BundledState {
    if owned_preset(owned, &bundled.name).is_some() {
        BundledState::Customized
    } else if is_included(effect_includes, external, &bundled.include_path) {
        BundledState::Included
    } else {
        BundledState::Off
    }
}

/// Adds a bundled effect's `effect.toml` to `effect_includes` if it is not already active.
/// Returns `true` if `effect_includes` was modified.
pub fn include_bundled(
    owned: &Table,
    effect_includes: &mut Vec<PathBuf>,
    external: &[External],
    bundled: &BundledEffect,
) -> bool {
    if bundled_state(owned, effect_includes, external, bundled) != BundledState::Off {
        return false;
    }
    effect_includes.push(bundled.include_path.clone());
    effect_includes.sort();
    effect_includes.dedup_by(|a, b| same_path(a, b));
    true
}

/// Ensures the named bundled effect (if `name` matches one) is included or already owned.
/// Returns `true` if `effect_includes` was modified.
pub fn ensure_bundled_included(
    owned: &Table,
    effect_includes: &mut Vec<PathBuf>,
    external: &[External],
    bundled_list: &[BundledEffect],
    name: &str,
) -> bool {
    let Some(bundled) = bundled_list.iter().find(|b| b.name == name) else {
        return false;
    };
    include_bundled(owned, effect_includes, external, bundled)
}

/// Turns off a bundled effect by removing its include and any owned override table.
pub fn exclude_bundled(
    owned: &mut Table,
    effect_includes: &mut Vec<PathBuf>,
    external: &mut Vec<External>,
    bundled: &BundledEffect,
) {
    effect_includes.retain(|p| !same_path(p, &bundled.include_path));
    external.retain(|e| e.optional || !same_path(&e.path, &bundled.include_path));
    remove_preset(owned, &bundled.name);
}

/// Materializes a bundled effect into `owned[effects.preset.<name>]` (dropping its `effect.toml`
/// include so Umbriel never rejects a duplicate preset definition) and sets `sub_path` to `val`.
pub fn set_bundled_field(
    owned: &mut Table,
    effect_includes: &mut Vec<PathBuf>,
    external: &mut Vec<External>,
    bundled: &BundledEffect,
    sub_path: &[&str],
    val: Value,
) {
    materialize_bundled(owned, effect_includes, external, bundled);
    set_preset_field(owned, &bundled.name, sub_path, val);
    if owned_preset(owned, &bundled.name) == Some(&bundled.defaults) {
        reset_bundled_to_defaults(owned, effect_includes, external, bundled);
    }
}

/// Unsets an optional field on a bundled effect, materializing it first if needed.
pub fn unset_bundled_field(
    owned: &mut Table,
    effect_includes: &mut Vec<PathBuf>,
    external: &mut Vec<External>,
    bundled: &BundledEffect,
    sub_path: &[&str],
) {
    materialize_bundled(owned, effect_includes, external, bundled);
    unset_preset_field(owned, &bundled.name, sub_path);
    if owned_preset(owned, &bundled.name) == Some(&bundled.defaults) {
        reset_bundled_to_defaults(owned, effect_includes, external, bundled);
    }
}

/// Discards custom overrides for a bundled effect and switches back to including its `effect.toml`.
pub fn reset_bundled_to_defaults(
    owned: &mut Table,
    effect_includes: &mut Vec<PathBuf>,
    external: &[External],
    bundled: &BundledEffect,
) {
    remove_preset(owned, &bundled.name);
    include_bundled(owned, effect_includes, external, bundled);
}

fn materialize_bundled(
    owned: &mut Table,
    effect_includes: &mut Vec<PathBuf>,
    external: &mut Vec<External>,
    bundled: &BundledEffect,
) {
    if owned_preset(owned, &bundled.name).is_none() {
        let path = [
            "effects".to_owned(),
            "preset".to_owned(),
            bundled.name.clone(),
        ];
        value::set(owned, &path, Value::Table(bundled.defaults.clone()));
    }
    effect_includes.retain(|p| !same_path(p, &bundled.include_path));
    external.retain(|e| e.optional || !same_path(&e.path, &bundled.include_path));
}

pub fn add_preset(owned: &mut Table, name: &str, kind: &str, shader: &str) {
    let mut table = Table::new();
    table.insert("kind".into(), Value::String(kind.to_owned()));
    table.insert("shader".into(), Value::String(shader.to_owned()));
    let path = ["effects".to_owned(), "preset".to_owned(), name.to_owned()];
    value::set(owned, &path, Value::Table(table));
}

pub fn remove_preset(owned: &mut Table, name: &str) {
    let path = ["effects".to_owned(), "preset".to_owned(), name.to_owned()];
    value::unset(owned, &path);
}

pub fn set_preset_field(owned: &mut Table, name: &str, sub_path: &[&str], val: Value) {
    let mut path = vec!["effects".to_owned(), "preset".to_owned(), name.to_owned()];
    path.extend(sub_path.iter().map(|s| (*s).to_owned()));
    value::set(owned, &path, val);
}

pub fn unset_preset_field(owned: &mut Table, name: &str, sub_path: &[&str]) {
    let mut path = vec!["effects".to_owned(), "preset".to_owned(), name.to_owned()];
    path.extend(sub_path.iter().map(|s| (*s).to_owned()));
    value::unset(owned, &path);
}

/// Custom presets in `owned` that do not match any bundled effect.
pub fn custom_presets(owned: &Table, bundled_list: &[BundledEffect]) -> Vec<(String, Table)> {
    let Some(presets) = owned
        .get("effects")
        .and_then(|e| e.get("preset"))
        .and_then(Value::as_table)
    else {
        return Vec::new();
    };
    presets
        .iter()
        .filter(|(name, _)| !bundled_list.iter().any(|b| b.name == **name))
        .filter_map(|(name, val)| Some((name.clone(), val.as_table()?.clone())))
        .collect()
}

/// Presets defined only in external files (not owned and not bundled).
pub fn external_presets(
    owned: &Table,
    saved: &Table,
    effective: &Table,
    bundled_list: &[BundledEffect],
) -> Vec<(String, Table)> {
    let Some(presets) = effective
        .get("effects")
        .and_then(|e| e.get("preset"))
        .and_then(Value::as_table)
    else {
        return Vec::new();
    };
    presets
        .iter()
        .filter(|(name, _)| {
            owned_preset(owned, name).is_none()
                && owned_preset(saved, name).is_none()
                && !bundled_list.iter().any(|b| b.name == **name)
        })
        .filter_map(|(name, val)| Some((name.clone(), val.as_table()?.clone())))
        .collect()
}

/// Owned effect groups (`effects.pool.<name>`).
pub fn pools(owned: &Table) -> Vec<(String, Table)> {
    let Some(pools) = owned
        .get("effects")
        .and_then(|e| e.get("pool"))
        .and_then(Value::as_table)
    else {
        return Vec::new();
    };
    pools
        .iter()
        .filter_map(|(name, val)| Some((name.clone(), val.as_table()?.clone())))
        .collect()
}

/// Effect groups defined only in external files.
pub fn external_pools(owned: &Table, saved: &Table, effective: &Table) -> Vec<(String, Table)> {
    let Some(pools) = effective
        .get("effects")
        .and_then(|e| e.get("pool"))
        .and_then(Value::as_table)
    else {
        return Vec::new();
    };
    pools
        .iter()
        .filter(|(name, _)| owned_pool(owned, name).is_none() && owned_pool(saved, name).is_none())
        .filter_map(|(name, val)| Some((name.clone(), val.as_table()?.clone())))
        .collect()
}

pub fn add_pool(owned: &mut Table, name: &str, kind: &str, selection: Option<&str>) {
    let mut table = Table::new();
    table.insert("kind".into(), Value::String(kind.to_owned()));
    table.insert("choose".into(), Value::Array(Vec::new()));
    if let Some(selection) = selection.filter(|s| !s.is_empty()) {
        table.insert("selection".into(), Value::String(selection.to_owned()));
    }
    let path = ["effects".to_owned(), "pool".to_owned(), name.to_owned()];
    value::set(owned, &path, Value::Table(table));
}

pub fn remove_pool(owned: &mut Table, name: &str) {
    let path = ["effects".to_owned(), "pool".to_owned(), name.to_owned()];
    value::unset(owned, &path);
}

pub fn set_pool_kind(owned: &mut Table, name: &str, kind: &str) {
    let path = [
        "effects".to_owned(),
        "pool".to_owned(),
        name.to_owned(),
        "kind".to_owned(),
    ];
    value::set(owned, &path, Value::String(kind.to_owned()));
}

pub fn set_pool_selection(owned: &mut Table, name: &str, selection: &str) {
    let path = [
        "effects".to_owned(),
        "pool".to_owned(),
        name.to_owned(),
        "selection".to_owned(),
    ];
    value::set(owned, &path, Value::String(selection.to_owned()));
}

pub fn pool_members(pool: &Table) -> Vec<String> {
    pool.get("choose")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(|v| v.as_str().map(str::to_owned))
        .collect()
}

/// Adds `preset_name` to a pool's `choose` list, and automatically includes it if it is a
/// bundled effect not yet active.
pub fn add_pool_member(
    owned: &mut Table,
    effect_includes: &mut Vec<PathBuf>,
    external: &[External],
    bundled_list: &[BundledEffect],
    pool_name: &str,
    preset_name: &str,
) {
    ensure_bundled_included(owned, effect_includes, external, bundled_list, preset_name);
    let mut members = owned_pool(owned, pool_name)
        .map(pool_members)
        .unwrap_or_default();
    if !members.iter().any(|m| m == preset_name) {
        members.push(preset_name.to_owned());
    }
    let path = [
        "effects".to_owned(),
        "pool".to_owned(),
        pool_name.to_owned(),
        "choose".to_owned(),
    ];
    value::set(
        owned,
        &path,
        Value::Array(members.into_iter().map(Value::String).collect()),
    );
}

pub fn remove_pool_member(owned: &mut Table, pool_name: &str, index: usize) {
    let mut members = owned_pool(owned, pool_name)
        .map(pool_members)
        .unwrap_or_default();
    if index < members.len() {
        members.remove(index);
        let path = [
            "effects".to_owned(),
            "pool".to_owned(),
            pool_name.to_owned(),
            "choose".to_owned(),
        ];
        value::set(
            owned,
            &path,
            Value::Array(members.into_iter().map(Value::String).collect()),
        );
    }
}

/// All currently active presets `(kind, name)` from owned config, included bundled effects, and
/// external files.
pub fn active_presets(
    owned: &Table,
    saved: &Table,
    effective: &Table,
    effect_includes: &[PathBuf],
    external: &[External],
    bundled_list: &[BundledEffect],
) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut push = |kind: String, name: String| {
        if seen.insert(name.clone()) {
            out.push((kind, name));
        }
    };
    if let Some(presets) = owned
        .get("effects")
        .and_then(|e| e.get("preset"))
        .and_then(Value::as_table)
    {
        for (name, val) in presets {
            if let Some(kind) = val.get("kind").and_then(Value::as_str) {
                push(kind.to_owned(), name.clone());
            }
        }
    }
    for bundled in bundled_list {
        if bundled_state(owned, effect_includes, external, bundled) == BundledState::Included {
            push(bundled.kind.clone(), bundled.name.clone());
        }
    }
    for (name, table) in external_presets(owned, saved, effective, bundled_list) {
        if let Some(kind) = table.get("kind").and_then(Value::as_str) {
            push(kind.to_owned(), name);
        }
    }
    out
}

/// All currently active pools `(kind, name)` from owned config and external files.
pub fn active_pools(owned: &Table, saved: &Table, effective: &Table) -> Vec<(String, String)> {
    let mut seen = BTreeSet::new();
    let mut out = Vec::new();
    let mut push = |kind: String, name: String| {
        if seen.insert(name.clone()) {
            out.push((kind, name));
        }
    };
    for (name, table) in pools(owned) {
        if let Some(kind) = table.get("kind").and_then(Value::as_str) {
            push(kind.to_owned(), name);
        }
    }
    for (name, table) in external_pools(owned, saved, effective) {
        if let Some(kind) = table.get("kind").and_then(Value::as_str) {
            push(kind.to_owned(), name);
        }
    }
    out
}

/// Validates a new preset or pool name against all existing preset and pool names.
pub fn validate_new_name(
    owned: &Table,
    saved: &Table,
    effective: &Table,
    effect_includes: &[PathBuf],
    external: &[External],
    bundled_list: &[BundledEffect],
    name: &str,
) -> Result<(), NameError> {
    let trimmed = name.trim();
    if trimmed.is_empty() {
        return Err(NameError::Empty);
    }
    let collision = active_presets(
        owned,
        saved,
        effective,
        effect_includes,
        external,
        bundled_list,
    )
    .into_iter()
    .chain(active_pools(owned, saved, effective))
    .any(|(_, existing)| existing == trimmed)
        || bundled_list.iter().any(|b| b.name == trimmed);
    if collision {
        return Err(NameError::Duplicate);
    }
    Ok(())
}

/// Effect names that exist on disk in the loaded effective config (presets and pools).
/// Used to decide whether live preview can safely send an effect name to the running compositor.
pub fn saved_effect_names(effective: &Table) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for key in ["preset", "pool"] {
        if let Some(table) = effective
            .get("effects")
            .and_then(|e| e.get(key))
            .and_then(Value::as_table)
        {
            names.extend(table.keys().cloned());
        }
    }
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    fn write(path: &Path, content: &str) {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, content).unwrap();
    }

    fn sample_bundled_dir() -> tempfile::TempDir {
        let dir = tempfile::tempdir().unwrap();
        write(
            &dir.path().join("border/pulse/effect.toml"),
            "[effects.preset.pulse]\nkind = \"border\"\nshader = \"shader.glsl\"\nspeed = 1.0\npadding = 24\n\n[effects.preset.pulse.light]\nintensity = 1.2\n",
        );
        write(&dir.path().join("border/pulse/shader.glsl"), "// pulse");
        write(
            &dir.path().join("animation/reveal/effect.toml"),
            "[effects.preset.reveal]\nkind = \"animation\"\nshader = \"shader.glsl\"\n",
        );
        write(
            &dir.path().join("animation/reveal/shader.glsl"),
            "// reveal",
        );
        dir
    }

    #[test]
    fn look01_discovers_bundled_effects_and_absolutizes_shader() {
        let dir = sample_bundled_dir();
        let found = discover_in(dir.path());
        assert_eq!(found.len(), 2);
        assert_eq!(found[0].name, "reveal");
        assert_eq!(found[0].kind, "animation");
        assert_eq!(found[1].name, "pulse");
        assert_eq!(found[1].kind, "border");
        assert_eq!(
            found[1].defaults.get("shader").and_then(Value::as_str),
            Some(
                dir.path()
                    .join("border/pulse/shader.glsl")
                    .to_string_lossy()
                    .as_ref()
            )
        );
    }

    #[test]
    fn look01_missing_bundled_dir_returns_empty() {
        let dir = tempfile::tempdir().unwrap();
        assert!(discover_in(&dir.path().join("does-not-exist")).is_empty());
    }

    #[test]
    fn look01_include_customize_and_reset_bundled_effect() {
        let dir = sample_bundled_dir();
        let bundled = discover_in(dir.path());
        let pulse = bundled.iter().find(|b| b.name == "pulse").unwrap();

        let mut owned = Table::new();
        let mut includes = Vec::new();
        let mut external = Vec::new();

        assert_eq!(
            bundled_state(&owned, &includes, &external, pulse),
            BundledState::Off
        );

        // Including adds effect.toml to includes.
        assert!(include_bundled(&owned, &mut includes, &external, pulse));
        assert_eq!(includes, vec![pulse.include_path.clone()]);
        assert_eq!(
            bundled_state(&owned, &includes, &external, pulse),
            BundledState::Included
        );

        // Customizing a field materializes owned preset and drops the include so Umbriel won't
        // reject a duplicate preset definition.
        set_bundled_field(
            &mut owned,
            &mut includes,
            &mut external,
            pulse,
            &["speed"],
            Value::Float(2.5),
        );
        assert!(includes.is_empty());
        assert_eq!(
            bundled_state(&owned, &includes, &external, pulse),
            BundledState::Customized
        );
        assert_eq!(
            owned_preset(&owned, "pulse")
                .and_then(|p| p.get("speed"))
                .and_then(Value::as_float),
            Some(2.5)
        );

        // Setting speed back to default automatically reverts to the clean include.
        set_bundled_field(
            &mut owned,
            &mut includes,
            &mut external,
            pulse,
            &["speed"],
            Value::Float(1.0),
        );
        assert!(owned_preset(&owned, "pulse").is_none());
        assert_eq!(includes, vec![pulse.include_path.clone()]);
        assert_eq!(
            bundled_state(&owned, &includes, &external, pulse),
            BundledState::Included
        );

        // Turning off removes the include.
        exclude_bundled(&mut owned, &mut includes, &mut external, pulse);
        assert!(includes.is_empty());
        assert_eq!(
            bundled_state(&owned, &includes, &external, pulse),
            BundledState::Off
        );
    }

    #[test]
    fn look01_pool_add_member_auto_includes_bundled_effect() {
        let dir = sample_bundled_dir();
        let bundled = discover_in(dir.path());
        let pulse = bundled.iter().find(|b| b.name == "pulse").unwrap();

        let mut owned = Table::new();
        let mut includes = Vec::new();
        let external = Vec::new();

        add_pool(&mut owned, "my_borders", "border", Some("unused_first"));
        add_pool_member(
            &mut owned,
            &mut includes,
            &external,
            &bundled,
            "my_borders",
            "pulse",
        );

        assert_eq!(includes, vec![pulse.include_path.clone()]);
        assert_eq!(
            pool_members(owned_pool(&owned, "my_borders").unwrap()),
            vec!["pulse".to_owned()]
        );

        remove_pool_member(&mut owned, "my_borders", 0);
        assert!(pool_members(owned_pool(&owned, "my_borders").unwrap()).is_empty());

        remove_pool(&mut owned, "my_borders");
        assert!(owned_pool(&owned, "my_borders").is_none());
    }

    #[test]
    fn look01_name_validation_rejects_empty_and_collisions() {
        let dir = sample_bundled_dir();
        let bundled = discover_in(dir.path());
        let mut owned = Table::new();
        let saved = Table::new();
        let effective = Table::new();
        let includes = Vec::new();
        let external = Vec::new();

        assert_eq!(
            validate_new_name(
                &owned, &saved, &effective, &includes, &external, &bundled, "  "
            ),
            Err(NameError::Empty)
        );
        // Collides with bundled effect name.
        assert_eq!(
            validate_new_name(
                &owned, &saved, &effective, &includes, &external, &bundled, "pulse"
            ),
            Err(NameError::Duplicate)
        );

        add_pool(&mut owned, "my_group", "border", Some("unused_first"));
        assert_eq!(
            validate_new_name(
                &owned, &saved, &effective, &includes, &external, &bundled, "my_group"
            ),
            Err(NameError::Duplicate)
        );
        assert_eq!(
            validate_new_name(
                &owned,
                &saved,
                &effective,
                &includes,
                &external,
                &bundled,
                "other_group"
            ),
            Ok(())
        );
    }

    #[test]
    fn look01_schema_options_reads_kinds_and_selection_from_schema() {
        let schema = Schema::parse(
            r#"{
                "version": "1.2.0",
                "options": [
                    {"path": "effects.preset.<name>.kind", "type": "enum", "values": ["animation", "border", "custom_kind"]},
                    {"path": "effects.pool.<name>.kind", "type": "enum", "values": ["border", "custom_pool_kind"]},
                    {"path": "effects.pool.<name>.selection", "type": "enum", "values": ["round_robin", "weighted"], "default": "weighted"}
                ]
            }"#,
        )
        .unwrap();
        let opts = SchemaOptions::from_schema(&schema);
        assert_eq!(
            opts.preset_kinds,
            vec!["animation", "border", "custom_kind"]
        );
        assert_eq!(opts.pool_kinds, vec!["border", "custom_pool_kind"]);
        assert_eq!(opts.pool_selections, vec!["round_robin", "weighted"]);
        assert_eq!(opts.default_pool_selection(), "weighted");
        assert_eq!(opts.default_preset_kind(), "animation");
        assert_eq!(opts.default_pool_kind(), "border");
    }
}
