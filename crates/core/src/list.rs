//! Shared operations on `array_of_tables` collections (rules, devices, workspaces, scratchpads).

use crate::schema::Opt;
use crate::{Table, Value, value};

/// What an entry applies to, for its one-line summary.
#[derive(Debug, Clone, PartialEq)]
pub enum SummarySubject {
    /// A plain name or cleaned match pattern (such as `"Firefox"`).
    Text(String),
    /// A match or identity setting (such as `match.is_floating = true` or `index = 1`).
    Setting {
        opt_path: String,
        value: Value,
        is_enum: bool,
    },
}

/// One configured setting of an entry, for its one-line summary.
#[derive(Debug, Clone, PartialEq)]
pub struct SummaryDetail {
    pub opt_path: String,
    pub value: Value,
    pub is_enum: bool,
}

/// Structured pieces of an entry's readable summary, formatted in the UI layer.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Summary {
    pub subjects: Vec<SummarySubject>,
    pub details: Vec<SummaryDetail>,
}

/// Reads the entries of an `array_of_tables` collection at `path`.
pub fn entries(config: &Table, path: &[String]) -> Vec<Table> {
    value::get(config, path)
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_table().cloned())
                .collect()
        })
        .unwrap_or_default()
}

/// Writes the entries of an `array_of_tables` collection at `path`, removing the key when empty.
pub fn set_entries(config: &mut Table, path: &[String], entries: Vec<Table>) {
    if entries.is_empty() {
        value::unset(config, path);
    } else {
        let array = entries.into_iter().map(Value::Table).collect();
        value::set(config, path, Value::Array(array));
    }
}

/// Appends a new entry and returns its index.
pub fn add(entries: &mut Vec<Table>, entry: Table) -> usize {
    entries.push(entry);
    entries.len() - 1
}

/// Clones the entry at `index` and inserts the copy right after it. Returns the copy's index.
pub fn copy(entries: &mut Vec<Table>, index: usize) -> Option<usize> {
    let cloned = entries.get(index)?.clone();
    let target = index + 1;
    entries.insert(target, cloned);
    Some(target)
}

/// Removes and returns the entry at `index`.
pub fn remove(entries: &mut Vec<Table>, index: usize) -> Option<Table> {
    (index < entries.len()).then(|| entries.remove(index))
}

/// Moves the entry at `index` one slot earlier. Returns its new index.
pub fn move_up(entries: &mut [Table], index: usize) -> Option<usize> {
    if index == 0 || index >= entries.len() {
        return None;
    }
    entries.swap(index, index - 1);
    Some(index - 1)
}

/// Moves the entry at `index` one slot later. Returns its new index.
pub fn move_down(entries: &mut [Table], index: usize) -> Option<usize> {
    if index + 1 >= entries.len() {
        return None;
    }
    entries.swap(index, index + 1);
    Some(index + 1)
}

/// Segments of `opt_path` relative to `collection[]`.
///
/// For example, `relative_segments("window_rule", "window_rule[].match.app_id")` returns
/// `Some(["match", "app_id"])`.
pub fn relative_segments(collection: &str, opt_path: &str) -> Option<Vec<String>> {
    let prefix = format!("{collection}[].");
    let rest = opt_path.strip_prefix(&prefix)?;
    if rest.is_empty() {
        return None;
    }
    Some(rest.split('.').map(str::to_owned).collect())
}

/// Schema options that are currently set on `entry`.
pub fn present_options<'a>(entry: &Table, collection: &str, options: &'a [Opt]) -> Vec<&'a Opt> {
    options
        .iter()
        .filter(|opt| {
            relative_segments(collection, &opt.path)
                .is_some_and(|rel| value::get(entry, &rel).is_some())
        })
        .collect()
}

/// Schema options that are not yet set on `entry`.
pub fn available_options<'a>(entry: &Table, collection: &str, options: &'a [Opt]) -> Vec<&'a Opt> {
    options
        .iter()
        .filter(|opt| {
            relative_segments(collection, &opt.path)
                .is_some_and(|rel| value::get(entry, &rel).is_none())
        })
        .collect()
}

/// Extracts the structured subject and detail parts of `entry` for its readable summary.
pub fn summarize(entry: &Table, collection: &str, options: &[Opt]) -> Summary {
    let mut summary = Summary::default();

    // Direct `name` field (devices, workspaces, scratchpads) comes first when non-empty.
    let mut used_name = false;
    if let Some(name) = entry.get("name").and_then(Value::as_str)
        && !name.trim().is_empty()
    {
        summary
            .subjects
            .push(SummarySubject::Text(name.trim().to_owned()));
        used_name = true;
    }

    for opt in options {
        let Some(rel) = relative_segments(collection, &opt.path) else {
            continue;
        };
        let Some(val) = value::get(entry, &rel) else {
            continue;
        };
        if used_name && rel.len() == 1 && rel[0] == "name" {
            continue;
        }
        let is_enum = opt.kind == "enum";
        if rel.first().map(String::as_str) == Some("match") {
            push_match_subject(&mut summary.subjects, opt, val, is_enum);
        } else if matches!(val, Value::String(s) if s.trim().is_empty())
            || matches!(val, Value::Array(items) if items.is_empty())
        {
            continue;
        } else {
            summary.details.push(SummaryDetail {
                opt_path: opt.path.clone(),
                value: val.clone(),
                is_enum,
            });
        }
    }

    // If a workspace has no `name` but has `index`, promote `index` to subject when nothing else
    // identified the entry.
    if summary.subjects.is_empty()
        && let Some(pos) = summary
            .details
            .iter()
            .position(|d| d.opt_path.ends_with("[].index"))
    {
        let detail = summary.details.remove(pos);
        summary.subjects.push(SummarySubject::Setting {
            opt_path: detail.opt_path,
            value: detail.value,
            is_enum: detail.is_enum,
        });
    }

    summary
}

fn push_match_subject(subjects: &mut Vec<SummarySubject>, opt: &Opt, val: &Value, is_enum: bool) {
    match val {
        Value::String(s) if !is_enum => {
            let cleaned = clean_pattern(s);
            if !cleaned.is_empty() {
                subjects.push(SummarySubject::Text(cleaned));
            }
        }
        Value::Array(items) if !is_enum => {
            for item in items {
                if let Some(s) = item.as_str() {
                    let cleaned = clean_pattern(s);
                    if !cleaned.is_empty() {
                        subjects.push(SummarySubject::Text(cleaned));
                    }
                }
            }
        }
        _ => {
            subjects.push(SummarySubject::Setting {
                opt_path: opt.path.clone(),
                value: val.clone(),
                is_enum,
            });
        }
    }
}

/// Strips outer `^...$` exact-match anchors (and exact-match escapes) from a regex for display,
/// keeping the pattern readable.
pub fn clean_pattern(pattern: &str) -> String {
    let trimmed = pattern.trim();
    if let Some(inner) = trimmed.strip_prefix('^').and_then(|s| s.strip_suffix('$'))
        && !inner.is_empty()
    {
        return crate::windows::unescape_exact(inner).unwrap_or_else(|| inner.to_owned());
    }
    trimmed.to_owned()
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

    #[test]
    fn list01_entries_add_copy_remove_and_reorder() {
        let mut config = Table::new();
        let path = vec!["window_rule".to_owned()];

        let mut list = entries(&config, &path);
        assert!(list.is_empty());

        // Add two entries.
        let mut first = Table::new();
        value::set(
            &mut first,
            &["match".into(), "app_id".into()],
            "^firefox$".into(),
        );
        let i0 = add(&mut list, first);
        assert_eq!(i0, 0);

        let mut second = Table::new();
        value::set(&mut second, &["blur".into()], true.into());
        let i1 = add(&mut list, second);
        assert_eq!(i1, 1);

        // Copy first entry -> inserted at index 1, shifting second to index 2.
        let copied = copy(&mut list, 0).unwrap();
        assert_eq!(copied, 1);
        assert_eq!(list.len(), 3);
        assert_eq!(list[0], list[1]);

        // Reorder: move index 2 up to 1, then move index 0 down to 1.
        assert_eq!(move_up(&mut list, 0), None);
        assert_eq!(move_up(&mut list, 2), Some(1));
        assert_eq!(
            value::get(&list[1], &["blur".into()]),
            Some(&Value::Boolean(true))
        );
        assert_eq!(move_down(&mut list, 2), None);
        assert_eq!(move_down(&mut list, 0), Some(1));
        assert_eq!(
            value::get(&list[0], &["blur".into()]),
            Some(&Value::Boolean(true))
        );

        // Remove entry and persist back to config.
        let removed = remove(&mut list, 2);
        assert!(removed.is_some());
        assert_eq!(list.len(), 2);

        set_entries(&mut config, &path, list.clone());
        assert_eq!(entries(&config, &path), list);

        // Removing all entries unsets the key.
        set_entries(&mut config, &path, Vec::new());
        assert!(value::get(&config, &path).is_none());
    }

    #[test]
    fn list01_present_and_available_options_follow_schema() {
        let schema_opts = vec![
            opt("window_rule[].match.app_id", "string_or_string_array"),
            opt("window_rule[].default_floating", "bool"),
            opt("window_rule[].blur", "bool"),
        ];
        let mut entry = Table::new();
        value::set(
            &mut entry,
            &["match".into(), "app_id".into()],
            "^Firefox$".into(),
        );
        value::set(&mut entry, &["default_floating".into()], true.into());
        // Unknown key from a newer Umbriel should not break option partition.
        value::set(&mut entry, &["future_option".into()], 42.into());

        let present: Vec<&str> = present_options(&entry, "window_rule", &schema_opts)
            .into_iter()
            .map(|o| o.path.as_str())
            .collect();
        let available: Vec<&str> = available_options(&entry, "window_rule", &schema_opts)
            .into_iter()
            .map(|o| o.path.as_str())
            .collect();

        assert_eq!(
            present,
            vec![
                "window_rule[].match.app_id",
                "window_rule[].default_floating"
            ]
        );
        assert_eq!(available, vec!["window_rule[].blur"]);
    }

    #[test]
    fn list01_summarize_extracts_subject_and_details() {
        let schema_opts = vec![
            opt("window_rule[].match.app_id", "string_or_string_array"),
            opt("window_rule[].default_floating", "bool"),
            opt("window_rule[].blur", "bool"),
        ];
        let mut entry = Table::new();
        value::set(
            &mut entry,
            &["match".into(), "app_id".into()],
            "^Firefox$".into(),
        );
        value::set(&mut entry, &["default_floating".into()], true.into());

        let summary = summarize(&entry, "window_rule", &schema_opts);
        assert_eq!(
            summary.subjects,
            vec![SummarySubject::Text("Firefox".into())]
        );
        assert_eq!(
            summary.details,
            vec![SummaryDetail {
                opt_path: "window_rule[].default_floating".into(),
                value: Value::Boolean(true),
                is_enum: false,
            }]
        );
    }

    #[test]
    fn list01_summarize_handles_named_and_nested_collections() {
        let schema_opts = vec![
            opt("input.device[].name", "string"),
            opt("input.device[].natural_scroll", "bool"),
        ];
        let mut entry = Table::new();
        value::set(&mut entry, &["name".into()], "Trackpad".into());
        value::set(&mut entry, &["natural_scroll".into()], true.into());

        let summary = summarize(&entry, "input.device", &schema_opts);
        assert_eq!(
            summary.subjects,
            vec![SummarySubject::Text("Trackpad".into())]
        );
        assert_eq!(summary.details.len(), 1);
        assert_eq!(summary.details[0].opt_path, "input.device[].natural_scroll");
    }

    #[test]
    fn list02_clean_pattern_unescapes_exact_literals_and_keeps_regexes() {
        assert_eq!(
            clean_pattern(r"^app\.zen_browser\.zen$"),
            "app.zen_browser.zen"
        );
        assert_eq!(clean_pattern("^Firefox$"), "Firefox");
        assert_eq!(clean_pattern("^firefox|chromium$"), "firefox|chromium");
        assert_eq!(clean_pattern("firefox.*"), "firefox.*");
    }

    #[test]
    fn list06_summarize_omits_empty_string_details() {
        let schema_opts = vec![
            opt("scratchpad[].name", "string"),
            opt("scratchpad[].spawn_when_empty", "string"),
        ];
        let mut entry = Table::new();
        value::set(&mut entry, &["name".into()], "".into());
        value::set(&mut entry, &["spawn_when_empty".into()], "".into());
        let summary = summarize(&entry, "scratchpad", &schema_opts);
        assert!(summary.subjects.is_empty());
        assert!(summary.details.is_empty());

        value::set(&mut entry, &["name".into()], "term".into());
        let summary = summarize(&entry, "scratchpad", &schema_opts);
        assert_eq!(summary.subjects, vec![SummarySubject::Text("term".into())]);
        assert!(summary.details.is_empty());

        value::set(&mut entry, &["spawn_when_empty".into()], "foot".into());
        let summary = summarize(&entry, "scratchpad", &schema_opts);
        assert_eq!(summary.subjects, vec![SummarySubject::Text("term".into())]);
        assert_eq!(summary.details.len(), 1);
        assert_eq!(summary.details[0].opt_path, "scratchpad[].spawn_when_empty");
    }
}
