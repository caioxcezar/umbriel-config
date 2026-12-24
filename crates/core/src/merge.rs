//! Reads a configuration the way Umbriel does. Mirrors `src/config/config_merge.cpp` of v1.1.0.

use std::collections::BTreeSet;
use std::path::{Component, Path, PathBuf};

use toml::{Table, Value};

use crate::{Error, IoContext, Result};

const MAX_DEPTH: usize = 32;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct External {
    pub path: PathBuf,
    pub optional: bool,
}

#[derive(Debug, Default)]
pub struct Loaded {
    /// Values from the files the app takes ownership of.
    pub owned: Table,
    /// Values from every file, as Umbriel sees them.
    pub effective: Table,
    /// Files that contributed to `owned`, the root file included.
    pub absorbed: Vec<PathBuf>,
    /// Includes that belong to someone else: optional ones, and files outside the root's folder.
    pub external: Vec<External>,
    /// Merged values for each external include file that exists on disk, paired with its entry.
    pub external_entries: Vec<(External, Table)>,
    /// Bundled effect files included from `sections/effects.toml` (CFG-001, UI-013).
    pub effect_includes: Vec<PathBuf>,
    /// Required includes that do not exist.
    pub missing: Vec<PathBuf>,
}

pub fn load(root: &Path) -> Result<Loaded> {
    let home_dir = root.parent().unwrap_or(Path::new("/")).to_owned();
    let mut loaded = Loaded::default();
    loaded.owned = Walk {
        dir: &home_dir,
        out: Some(&mut loaded),
        visited: BTreeSet::new(),
    }
    .file(root, 0)?;
    loaded.effective = Walk {
        dir: &home_dir,
        out: None,
        visited: BTreeSet::new(),
    }
    .file(root, 0)?;
    for ext in &loaded.external {
        if ext.path.exists() {
            let table = Walk {
                dir: &home_dir,
                out: None,
                visited: BTreeSet::new(),
            }
            .file(&ext.path, 0)?;
            loaded.external_entries.push((ext.clone(), table));
        }
    }
    Ok(loaded)
}

struct Walk<'a> {
    dir: &'a Path,
    /// Set while collecting owned files. When unset, external files are followed too.
    out: Option<&'a mut Loaded>,
    visited: BTreeSet<PathBuf>,
}

impl Walk<'_> {
    fn file(&mut self, path: &Path, depth: usize) -> Result<Table> {
        if depth > MAX_DEPTH {
            return Err(Error::IncludeDepth(path.to_owned()));
        }
        let key = path.canonicalize().unwrap_or_else(|_| path.to_owned());
        if !self.visited.insert(key) {
            return Ok(Table::new());
        }
        let text = std::fs::read_to_string(path).at(path)?;
        let mut table: Table = text
            .parse()
            .map_err(|e: toml::de::Error| Error::Parse(path.to_owned(), e.to_string()))?;
        if let Some(out) = &mut self.out {
            out.absorbed.push(path.to_owned());
        }

        let base_dir = path.parent().unwrap_or(Path::new("/"));
        let (required, optional) = take_includes(&mut table, path)?;
        absolutize(&mut table, base_dir);

        let effects_section = self.dir.join(crate::layout::SECTIONS).join("effects.toml");
        let is_effects_section = path.canonicalize().unwrap_or_else(|_| path.to_owned())
            == effects_section.canonicalize().unwrap_or(effects_section);

        let mut base = Table::new();
        let entries = required
            .iter()
            .map(|raw| (raw, false))
            .chain(optional.iter().map(|raw| (raw, true)));
        for (raw, optional) in entries {
            let target = expand(raw, base_dir);
            if let Some(out) = &mut self.out {
                if !optional && is_effects_section && !target.starts_with(self.dir) {
                    if !out.effect_includes.contains(&target) {
                        out.effect_includes.push(target);
                    }
                    continue;
                }
                if optional || !target.starts_with(self.dir) {
                    let external = External {
                        path: target,
                        optional,
                    };
                    if !out.external.contains(&external) {
                        out.external.push(external);
                    }
                    continue;
                }
                if !target.exists() {
                    out.missing.push(target);
                    continue;
                }
            }
            if target.exists() {
                let overlay = self.file(&target, depth + 1)?;
                deep_merge(&mut base, overlay);
            }
        }
        deep_merge(&mut base, table);
        Ok(base)
    }
}

fn take_includes(table: &mut Table, path: &Path) -> Result<(Vec<String>, Vec<String>)> {
    let Some(include) = table.remove("include") else {
        return Ok(Default::default());
    };
    let list = |value: Option<&Value>| -> Result<Vec<String>> {
        let Some(value) = value else {
            return Ok(Vec::new());
        };
        value
            .as_array()
            .and_then(|a| a.iter().map(|v| v.as_str().map(str::to_owned)).collect())
            .ok_or_else(|| Error::IncludeList(path.to_owned()))
    };
    let optional = include.get("optional").and_then(|o| o.get("files"));
    Ok((list(include.get("files"))?, list(optional)?))
}

/// Tables merge by key, arrays of tables accumulate, and everything else is replaced.
pub fn deep_merge(base: &mut Table, overlay: Table) {
    for (key, value) in overlay {
        match (base.get_mut(&key), value) {
            (Some(Value::Table(base)), Value::Table(overlay)) => deep_merge(base, overlay),
            (Some(Value::Array(base)), Value::Array(overlay))
                if !overlay.is_empty() && only_tables(base) && only_tables(&overlay) =>
            {
                base.extend(overlay);
            }
            (_, value) => {
                base.insert(key, value);
            }
        }
    }
}

fn only_tables(array: &[Value]) -> bool {
    array.iter().all(Value::is_table)
}

/// Shader and colour-profile paths are relative to the file that names them, so they must become
/// absolute before the value moves to another file.
fn absolutize(table: &mut Table, dir: &Path) {
    let fix = |value: Option<&mut Value>, keep: &[&str]| {
        if let Some(Value::String(path)) = value
            && !path.is_empty()
            && !keep.contains(&path.as_str())
            && !path.starts_with(['/', '~'])
        {
            *path = normalize(&dir.join(&path)).to_string_lossy().into_owned();
        }
    };
    if let Some(Value::Table(presets)) = table.get_mut("effects").and_then(|e| e.get_mut("preset"))
    {
        for (_, preset) in presets.iter_mut() {
            fix(preset.get_mut("shader"), &[]);
        }
    }
    if let Some(Value::Table(outputs)) = table.get_mut("output") {
        for (_, output) in outputs.iter_mut() {
            fix(output.get_mut("color_profile"), &["none", "edid"]);
        }
    }
}

fn expand(raw: &str, dir: &Path) -> PathBuf {
    let expanded = expand_env(raw);
    let home = std::env::var("HOME").ok().filter(|h| !h.is_empty());
    let path = match (expanded.strip_prefix('~'), home) {
        (Some(""), Some(home)) => PathBuf::from(home),
        (Some(rest), Some(home)) if rest.starts_with('/') => {
            Path::new(&home).join(rest.trim_start_matches('/'))
        }
        _ => PathBuf::from(expanded),
    };
    normalize(&dir.join(path))
}

fn expand_env(input: &str) -> String {
    let mut out = String::new();
    let mut rest = input;
    while let Some(at) = rest.find('$') {
        out.push_str(&rest[..at]);
        let after = &rest[at + 1..];
        let (name, next) = if let Some((name, next)) = after
            .strip_prefix('{')
            .and_then(|braced| braced.split_once('}'))
        {
            (name, next)
        } else if after.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_') {
            let end = after
                .find(|c: char| !c.is_ascii_alphanumeric() && c != '_')
                .unwrap_or(after.len());
            after.split_at(end)
        } else {
            out.push('$');
            rest = after;
            continue;
        };
        out.push_str(&std::env::var(name).unwrap_or_default());
        rest = next;
    }
    out + rest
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
