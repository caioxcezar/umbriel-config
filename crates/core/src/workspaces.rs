//! Helpers for named and numbered workspace entries (`workspace`, UI-008).

use std::collections::{BTreeSet, HashMap};

use crate::list;
use crate::schema::Opt;
use crate::{Table, Value, value};

/// Creates a new blank named workspace entry with `name` ready to be filled in.
pub fn blank_entry() -> Table {
    let mut entry = Table::new();
    value::set(&mut entry, &["name".into()], Value::String(String::new()));
    entry
}

/// Copies the workspace entry at `index`.
///
/// For named workspaces, clears `name` on the copy so copying does not immediately create a
/// duplicate workspace name. Numbered workspace entries (without `name`) are copied as-is.
pub fn copy_entry(entries: &mut Vec<Table>, index: usize) -> Option<usize> {
    let copied = list::copy(entries, index)?;
    if let Some(entry) = entries.get_mut(copied)
        && entry.contains_key("name")
    {
        value::set(entry, &["name".into()], Value::String(String::new()));
    }
    Some(copied)
}

/// Returns the non-empty workspace `name` of a `workspace` entry, if set.
pub fn entry_name(entry: &Table) -> Option<&str> {
    entry
        .get("name")
        .and_then(Value::as_str)
        .filter(|name| !name.is_empty())
}

/// Exact workspace names contributed by external include files (not in `saved`).
pub fn external_names(effective: &Table, saved: &Table) -> BTreeSet<String> {
    let path = vec!["workspace".to_owned()];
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

/// Whether the workspace entry at `index` has a non-empty `name` that duplicates another entry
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

/// Schema options not yet set on `entry` that are valid for its kind (named vs. numbered).
///
/// Umbriel 1.1.0 rejects `index` and `output` on named workspaces, and rejects `name`,
/// `home_output`, `persistent`, and `order` on numbered workspaces. Unknown options from a newer
/// Umbriel are always offered.
pub fn available_options<'a>(entry: &Table, options: &'a [Opt]) -> Vec<&'a Opt> {
    let has_name = entry.contains_key("name");
    let has_index = entry.contains_key("index");
    list::available_options(entry, "workspace", options)
        .into_iter()
        .filter(|opt| {
            let Some(key) = opt.path.strip_prefix("workspace[].") else {
                return true;
            };
            if has_name {
                !matches!(key, "index" | "output")
            } else if has_index {
                !matches!(key, "name" | "home_output" | "persistent" | "order")
            } else {
                true
            }
        })
        .collect()
}

/// Maps a `workspace[].layout.<rest>` option path to the corresponding global `layout.<rest>`
/// path so newly added workspace layout overrides can start from the schema's global default.
pub fn global_layout_path(opt_path: &str) -> Option<String> {
    let rest = opt_path.strip_prefix("workspace[].layout.")?;
    (!rest.is_empty()).then(|| format!("layout.{rest}"))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opt(path: &str, kind: &str) -> Opt {
        Opt {
            path: path.into(),
            kind: kind.into(),
            format: None,
            min: None,
            max: None,
            values: Vec::new(),
            default: None,
        }
    }

    fn named(name: &str) -> Table {
        let mut t = Table::new();
        value::set(&mut t, &["name".into()], Value::String(name.into()));
        t
    }

    fn numbered(index: i64) -> Table {
        let mut t = Table::new();
        value::set(&mut t, &["index".into()], Value::Integer(index));
        t
    }

    #[test]
    fn list05_blank_and_copy_entries_prevent_accidental_duplicates() {
        let blank = blank_entry();
        assert_eq!(blank.get("name"), Some(&Value::String(String::new())));
        assert_eq!(entry_name(&blank), None);

        let mut ws = named("web");
        value::set(
            &mut ws,
            &["home_output".into()],
            Value::String("DP-1".into()),
        );
        value::set(
            &mut ws,
            &["layout".into(), "mode".into()],
            Value::String("dwindle".into()),
        );
        let mut entries = vec![ws, numbered(1)];

        // Copying a named workspace preserves settings and clears name.
        let copy_idx = copy_entry(&mut entries, 0).unwrap();
        assert_eq!(copy_idx, 1);
        assert_eq!(entry_name(&entries[copy_idx]), None);
        assert_eq!(
            value::get(&entries[copy_idx], &["home_output".into()]),
            Some(&Value::String("DP-1".into()))
        );
        assert_eq!(
            value::get(&entries[copy_idx], &["layout".into(), "mode".into()]),
            Some(&Value::String("dwindle".into()))
        );

        // Copying a numbered workspace leaves index untouched and does not inject name.
        let num_copy = copy_entry(&mut entries, 2).unwrap();
        assert_eq!(num_copy, 3);
        assert!(!entries[num_copy].contains_key("name"));
        assert_eq!(
            value::get(&entries[num_copy], &["index".into()]),
            Some(&Value::Integer(1))
        );
    }

    #[test]
    fn list05_duplicate_names_detected_case_sensitively_and_across_externals() {
        let entries = vec![named("web"), named("Web"), named("web"), blank_entry()];
        let external = BTreeSet::from(["chat".to_owned()]);

        // Exact duplicates in the same list are both flagged.
        assert!(entry_has_duplicate_name(&entries, &external, 0));
        assert!(entry_has_duplicate_name(&entries, &external, 2));
        // Different case is distinct in Umbriel 1.1.0.
        assert!(!entry_has_duplicate_name(&entries, &external, 1));
        // Blank name is not a duplicate.
        assert!(!entry_has_duplicate_name(&entries, &external, 3));

        // External include collision is flagged.
        let with_ext = vec![named("chat")];
        assert!(entry_has_duplicate_name(&with_ext, &external, 0));
    }

    #[test]
    fn list05_external_names_subtracts_saved_entries() {
        let mut effective = Table::new();
        list::set_entries(
            &mut effective,
            &["workspace".into()],
            vec![named("web"), named("mail"), named("web")],
        );
        let mut saved = Table::new();
        list::set_entries(&mut saved, &["workspace".into()], vec![named("web")]);

        // One "web" and one "mail" remain from external includes.
        let ext = external_names(&effective, &saved);
        assert_eq!(ext, BTreeSet::from(["mail".to_owned(), "web".to_owned()]));
    }

    #[test]
    fn list05_available_options_respect_named_vs_numbered_rules() {
        let schema_opts = vec![
            opt("workspace[].name", "string"),
            opt("workspace[].index", "int"),
            opt("workspace[].home_output", "string"),
            opt("workspace[].output", "string"),
            opt("workspace[].persistent", "bool"),
            opt("workspace[].order", "int"),
            opt("workspace[].layout.mode", "enum"),
            opt("workspace[].future_option", "bool"),
        ];

        // Named workspace omits index and output, keeps home_output, persistent, order, layout, and future options.
        let named_avail: Vec<&str> = available_options(&named("web"), &schema_opts)
            .into_iter()
            .map(|o| o.path.as_str())
            .collect();
        assert_eq!(
            named_avail,
            vec![
                "workspace[].home_output",
                "workspace[].persistent",
                "workspace[].order",
                "workspace[].layout.mode",
                "workspace[].future_option",
            ]
        );

        // Numbered workspace omits name, home_output, persistent, order, keeps output, layout, and future options.
        let num_avail: Vec<&str> = available_options(&numbered(2), &schema_opts)
            .into_iter()
            .map(|o| o.path.as_str())
            .collect();
        assert_eq!(
            num_avail,
            vec![
                "workspace[].output",
                "workspace[].layout.mode",
                "workspace[].future_option",
            ]
        );

        // Empty table (neither name nor index) offers everything.
        let empty_avail = available_options(&Table::new(), &schema_opts);
        assert_eq!(empty_avail.len(), schema_opts.len());
    }

    #[test]
    fn list05_global_layout_path_maps_nested_layout_options() {
        assert_eq!(
            global_layout_path("workspace[].layout.mode").as_deref(),
            Some("layout.mode")
        );
        assert_eq!(
            global_layout_path("workspace[].layout.scrolling.center_focused").as_deref(),
            Some("layout.scrolling.center_focused")
        );
        assert_eq!(global_layout_path("workspace[].name"), None);
    }
}
