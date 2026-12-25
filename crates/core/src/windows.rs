//! Open windows reported by `umbriel windows --json`, and exact `match.app_id` helpers (UI-005).

use std::collections::HashMap;

use serde::Deserialize;

use crate::{Table, Value, value};

/// A window currently open in Umbriel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OpenWindow {
    #[serde(default)]
    pub app_id: String,
    #[serde(default)]
    pub title: String,
}

fn is_regex_meta(c: char) -> bool {
    matches!(
        c,
        '\\' | '.' | '+' | '*' | '?' | '(' | ')' | '|' | '[' | ']' | '{' | '}' | '^' | '$'
    )
}

/// Builds an anchored exact-match regular expression for `app_id`.
pub fn exact_pattern(app_id: &str) -> String {
    let mut out = String::with_capacity(app_id.len() + 2);
    out.push('^');
    for c in app_id.chars() {
        if is_regex_meta(c) {
            out.push('\\');
        }
        out.push(c);
    }
    out.push('$');
    out
}

/// If `inner` (without outer `^…$`) is an exact escaped literal, returns the unescaped text.
pub fn unescape_exact(inner: &str) -> Option<String> {
    let mut out = String::with_capacity(inner.len());
    let mut chars = inner.chars();
    while let Some(c) = chars.next() {
        if c == '\\' {
            let next = chars.next()?;
            if !is_regex_meta(next) {
                return None;
            }
            out.push(next);
        } else if is_regex_meta(c) {
            return None;
        } else {
            out.push(c);
        }
    }
    Some(out)
}

/// Distinct open apps, skipping windows without an `app_id`, keeping the first non-empty title
/// for each app, and sorting case-insensitively by `app_id`.
pub fn unique_apps(windows: &[OpenWindow]) -> Vec<OpenWindow> {
    let mut by_app: HashMap<&str, usize> = HashMap::new();
    let mut apps: Vec<OpenWindow> = Vec::new();
    for window in windows {
        let app_id = window.app_id.trim();
        if app_id.is_empty() {
            continue;
        }
        let title = window.title.trim();
        if let Some(&idx) = by_app.get(app_id) {
            if apps[idx].title.is_empty() && !title.is_empty() {
                apps[idx].title = title.to_owned();
            }
        } else {
            by_app.insert(app_id, apps.len());
            apps.push(OpenWindow {
                app_id: app_id.to_owned(),
                title: title.to_owned(),
            });
        }
    }
    apps.sort_by(|a, b| {
        a.app_id
            .to_lowercase()
            .cmp(&b.app_id.to_lowercase())
            .then_with(|| a.app_id.cmp(&b.app_id))
    });
    apps
}

/// Creates a new window rule matching `app_id` exactly.
pub fn rule_for_app(app_id: &str) -> Table {
    let mut rule = Table::new();
    value::set(
        &mut rule,
        &["match".into(), "app_id".into()],
        Value::String(exact_pattern(app_id)),
    );
    rule
}

/// Applies a chosen `app_id` to a rule's `match.app_id` value.
///
/// Replaces a missing or single-string value with the exact pattern, and appends without
/// duplicates when `current` is already a list of patterns.
pub fn apply_app_id(current: Option<&Value>, app_id: &str) -> Value {
    let pattern = exact_pattern(app_id);
    if let Some(Value::Array(items)) = current {
        let mut next = items.clone();
        if !next.iter().any(|item| item.as_str() == Some(&pattern)) {
            next.push(Value::String(pattern));
        }
        return Value::Array(next);
    }
    Value::String(pattern)
}

/// The setting for all windows whose default a new font in a window rule starts from.
pub fn global_font_path(opt_path: &str) -> Option<String> {
    (opt_path == "window_rule[].title_bar_font").then(|| "appearance.title_bar.font".to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list02_exact_pattern_escapes_regex_metacharacters_and_round_trips() {
        assert_eq!(exact_pattern("foot"), "^foot$");
        assert_eq!(
            exact_pattern("app.zen_browser.zen"),
            r"^app\.zen_browser\.zen$"
        );
        assert_eq!(exact_pattern("com.app+1(test)"), r"^com\.app\+1\(test\)$");

        let p = exact_pattern("app.zen_browser.zen");
        let inner = p.strip_prefix('^').unwrap().strip_suffix('$').unwrap();
        assert_eq!(unescape_exact(inner), Some("app.zen_browser.zen".into()));
        assert_eq!(unescape_exact("firefox|chromium"), None);
        assert_eq!(unescape_exact(r"foo\d+"), None);
    }

    #[test]
    fn list02_unique_apps_deduplicates_and_skips_empty_app_ids() {
        let windows = vec![
            OpenWindow {
                app_id: "".into(),
                title: "Nameless".into(),
            },
            OpenWindow {
                app_id: "foot".into(),
                title: "".into(),
            },
            OpenWindow {
                app_id: "app.zen_browser.zen".into(),
                title: "Docs".into(),
            },
            OpenWindow {
                app_id: "foot".into(),
                title: "Terminal".into(),
            },
            OpenWindow {
                app_id: "app.zen_browser.zen".into(),
                title: "Second tab".into(),
            },
        ];

        let apps = unique_apps(&windows);
        assert_eq!(
            apps,
            vec![
                OpenWindow {
                    app_id: "app.zen_browser.zen".into(),
                    title: "Docs".into(),
                },
                OpenWindow {
                    app_id: "foot".into(),
                    title: "Terminal".into(),
                },
            ]
        );
    }

    #[test]
    fn list02_apply_app_id_sets_single_or_appends_to_existing_array() {
        assert_eq!(
            apply_app_id(None, "app.zen_browser.zen"),
            Value::String(r"^app\.zen_browser\.zen$".into())
        );
        assert_eq!(
            apply_app_id(Some(&Value::String("^old$".into())), "foot"),
            Value::String("^foot$".into())
        );
        let existing = Value::Array(vec![Value::String("^foot$".into())]);
        assert_eq!(
            apply_app_id(Some(&existing), "app.zen_browser.zen"),
            Value::Array(vec![
                Value::String("^foot$".into()),
                Value::String(r"^app\.zen_browser\.zen$".into()),
            ])
        );
        // No duplicate when already in the array.
        assert_eq!(apply_app_id(Some(&existing), "foot"), existing);
    }
}
