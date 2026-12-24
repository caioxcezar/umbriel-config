//! Helpers for named scratchpad entries (`scratchpad`, UI-009).

use std::collections::{BTreeSet, HashMap};

use crate::list;
use crate::{Table, Value, value};

/// Creates a new blank scratchpad entry with `name` and `spawn_when_empty` ready to be filled in.
pub fn blank_entry() -> Table {
    let mut entry = Table::new();
    value::set(&mut entry, &["name".into()], Value::String(String::new()));
    value::set(
        &mut entry,
        &["spawn_when_empty".into()],
        Value::String(String::new()),
    );
    entry
}

/// Copies the scratchpad entry at `index`, clearing `name` on the copy so copying does not
/// immediately create a duplicate scratchpad name.
pub fn copy_entry(entries: &mut Vec<Table>, index: usize) -> Option<usize> {
    let copied = list::copy(entries, index)?;
    if let Some(entry) = entries.get_mut(copied) {
        value::set(entry, &["name".into()], Value::String(String::new()));
    }
    Some(copied)
}

/// Returns the non-empty scratchpad `name` of a `scratchpad` entry, if set.
pub fn entry_name(entry: &Table) -> Option<&str> {
    entry
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
}

/// Exact scratchpad names contributed by external include files (not in `saved`).
pub fn external_names(effective: &Table, saved: &Table) -> BTreeSet<String> {
    let path = vec!["scratchpad".to_owned()];
    let mut counts: HashMap<String, usize> = HashMap::new();
    for entry in list::entries(effective, &path) {
        if let Some(name) = entry_name(&entry) {
            *counts.entry(name.to_owned()).or_insert(0) += 1;
        }
    }
    for entry in list::entries(saved, &path) {
        if let Some(name) = entry_name(&entry)
            && let Some(count) = counts.get_mut(name)
        {
            *count = count.saturating_sub(1);
        }
    }
    counts
        .into_iter()
        .filter_map(|(name, count)| (count > 0).then_some(name))
        .collect()
}

/// Whether `name` duplicates another entry in `entries` (at an index other than `index`)
/// or an entry in an external include file. Matches Umbriel's case-sensitive duplicate check.
pub fn is_name_duplicate(
    entries: &[Table],
    external: &BTreeSet<String>,
    name: &str,
    index: usize,
) -> bool {
    if name.is_empty() {
        return false;
    }
    if external.contains(name) {
        return true;
    }
    entries
        .iter()
        .enumerate()
        .any(|(i, entry)| i != index && entry_name(entry) == Some(name))
}

/// Whether the scratchpad entry at `index` has a non-empty `name` that duplicates another entry
/// or an external include file.
pub fn entry_has_duplicate_name(
    entries: &[Table],
    external: &BTreeSet<String>,
    index: usize,
) -> bool {
    let Some(name) = entries.get(index).and_then(entry_name) else {
        return false;
    };
    is_name_duplicate(entries, external, name, index)
}

/// Maps a `scratchpad[].layout.<rest>` option path to the corresponding global `layout.<rest>`
/// path so newly added scratchpad layout overrides can start from the schema's global default.
pub fn global_layout_path(opt_path: &str) -> Option<String> {
    let rest = opt_path.strip_prefix("scratchpad[].layout.")?;
    (!rest.is_empty()).then(|| format!("layout.{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Table {
        let mut t = Table::new();
        value::set(&mut t, &["name".into()], Value::String(name.into()));
        t
    }

    #[test]
    fn list06_blank_and_copy_entries_prepare_fields_and_avoid_duplicates() {
        let blank = blank_entry();
        assert_eq!(blank.get("name"), Some(&Value::String(String::new())));
        assert_eq!(
            blank.get("spawn_when_empty"),
            Some(&Value::String(String::new()))
        );
        assert_eq!(entry_name(&blank), None);

        let mut pad = named("term");
        value::set(
            &mut pad,
            &["spawn_when_empty".into()],
            Value::String("foot".into()),
        );
        value::set(&mut pad, &["sticky".into()], Value::Boolean(true));
        value::set(
            &mut pad,
            &["layout".into(), "mode".into()],
            Value::String("dwindle".into()),
        );
        let mut entries = vec![pad];

        let copy_idx = copy_entry(&mut entries, 0).unwrap();
        assert_eq!(copy_idx, 1);
        assert_eq!(entry_name(&entries[copy_idx]), None);
        assert_eq!(
            value::get(&entries[copy_idx], &["spawn_when_empty".into()]),
            Some(&Value::String("foot".into()))
        );
        assert_eq!(
            value::get(&entries[copy_idx], &["sticky".into()]),
            Some(&Value::Boolean(true))
        );
        assert_eq!(
            value::get(&entries[copy_idx], &["layout".into(), "mode".into()]),
            Some(&Value::String("dwindle".into()))
        );
    }

    #[test]
    fn list06_duplicate_names_detected_case_sensitively_and_across_externals() {
        let entries = vec![named("term"), named("Term"), named("term"), blank_entry()];
        let external = BTreeSet::from(["music".to_owned()]);

        // Exact duplicates in the same list are both flagged.
        assert!(entry_has_duplicate_name(&entries, &external, 0));
        assert!(entry_has_duplicate_name(&entries, &external, 2));
        // Different case is distinct in Umbriel 1.1.0.
        assert!(!entry_has_duplicate_name(&entries, &external, 1));
        // Blank name is not a duplicate.
        assert!(!entry_has_duplicate_name(&entries, &external, 3));

        // External include collision is flagged.
        let with_ext = vec![named("music")];
        assert!(entry_has_duplicate_name(&with_ext, &external, 0));
    }

    #[test]
    fn list06_external_names_subtracts_saved_entries() {
        let mut effective = Table::new();
        list::set_entries(
            &mut effective,
            &["scratchpad".into()],
            vec![named("term"), named("music"), named("term")],
        );
        let mut saved = Table::new();
        list::set_entries(&mut saved, &["scratchpad".into()], vec![named("term")]);

        // One "term" and one "music" remain from external includes.
        let ext = external_names(&effective, &saved);
        assert_eq!(ext, BTreeSet::from(["music".to_owned(), "term".to_owned()]));
    }

    #[test]
    fn list06_global_layout_path_maps_nested_layout_options() {
        assert_eq!(
            global_layout_path("scratchpad[].layout.mode").as_deref(),
            Some("layout.mode")
        );
        assert_eq!(
            global_layout_path("scratchpad[].layout.scrolling.center_focused").as_deref(),
            Some("layout.scrolling.center_focused")
        );
        assert_eq!(global_layout_path("scratchpad[].name"), None);
    }
}
