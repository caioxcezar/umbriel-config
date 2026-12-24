//! Open panels (layer-shell surfaces) reported by `umbriel layers --json`, and exact
//! `match.namespace` helpers (UI-006).

use std::collections::HashMap;

use serde::Deserialize;

use crate::windows::{apply_app_id, exact_pattern};
use crate::{Table, Value, value};

/// A layer-shell surface (panel) currently open in Umbriel.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct OpenLayer {
    #[serde(default)]
    pub namespace: String,
    #[serde(default)]
    pub layer: String,
}

/// Distinct open panels, skipping surfaces without a `namespace`, keeping the first non-empty
/// stacking `layer` for each namespace, and sorting case-insensitively by `namespace`.
pub fn unique_panels(layers: &[OpenLayer]) -> Vec<OpenLayer> {
    let mut by_namespace: HashMap<&str, usize> = HashMap::new();
    let mut panels: Vec<OpenLayer> = Vec::new();
    for surface in layers {
        let namespace = surface.namespace.trim();
        if namespace.is_empty() {
            continue;
        }
        let layer = surface.layer.trim();
        if let Some(&idx) = by_namespace.get(namespace) {
            if panels[idx].layer.is_empty() && !layer.is_empty() {
                panels[idx].layer = layer.to_owned();
            }
        } else {
            by_namespace.insert(namespace, panels.len());
            panels.push(OpenLayer {
                namespace: namespace.to_owned(),
                layer: layer.to_owned(),
            });
        }
    }
    panels.sort_by(|a, b| {
        a.namespace
            .to_lowercase()
            .cmp(&b.namespace.to_lowercase())
            .then_with(|| a.namespace.cmp(&b.namespace))
    });
    panels
}

/// Creates a new panel rule matching `namespace` exactly.
pub fn rule_for_panel(namespace: &str) -> Table {
    let mut rule = Table::new();
    value::set(
        &mut rule,
        &["match".into(), "namespace".into()],
        Value::String(exact_pattern(namespace)),
    );
    rule
}

/// Applies a chosen `namespace` to a rule's `match.namespace` value.
///
/// Replaces a missing or single-string value with the exact pattern, and appends without
/// duplicates when `current` is already a list of patterns.
pub fn apply_namespace(current: Option<&Value>, namespace: &str) -> Value {
    apply_app_id(current, namespace)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list03_unique_panels_deduplicates_and_skips_empty_namespaces() {
        let layers = vec![
            OpenLayer {
                namespace: "".into(),
                layer: "top".into(),
            },
            OpenLayer {
                namespace: "waybar".into(),
                layer: "".into(),
            },
            OpenLayer {
                namespace: "noctalia-bar-default".into(),
                layer: "top".into(),
            },
            OpenLayer {
                namespace: "waybar".into(),
                layer: "top".into(),
            },
            OpenLayer {
                namespace: "noctalia-bar-default".into(),
                layer: "overlay".into(),
            },
            OpenLayer {
                namespace: "noctalia-wallpaper".into(),
                layer: "background".into(),
            },
        ];

        let panels = unique_panels(&layers);
        assert_eq!(
            panels,
            vec![
                OpenLayer {
                    namespace: "noctalia-bar-default".into(),
                    layer: "top".into(),
                },
                OpenLayer {
                    namespace: "noctalia-wallpaper".into(),
                    layer: "background".into(),
                },
                OpenLayer {
                    namespace: "waybar".into(),
                    layer: "top".into(),
                },
            ]
        );
    }

    #[test]
    fn list03_rule_for_panel_and_apply_namespace_escape_and_append() {
        let rule = rule_for_panel("noctalia.bar+1");
        assert_eq!(
            value::get(&rule, &["match".into(), "namespace".into()]),
            Some(&Value::String(r"^noctalia\.bar\+1$".into()))
        );

        assert_eq!(
            apply_namespace(None, "noctalia-bar-default"),
            Value::String("^noctalia-bar-default$".into())
        );
        assert_eq!(
            apply_namespace(Some(&Value::String("^old$".into())), "waybar"),
            Value::String("^waybar$".into())
        );
        let existing = Value::Array(vec![Value::String("^waybar$".into())]);
        assert_eq!(
            apply_namespace(Some(&existing), "noctalia.bar"),
            Value::Array(vec![
                Value::String("^waybar$".into()),
                Value::String(r"^noctalia\.bar$".into()),
            ])
        );
        // No duplicate when already in the array.
        assert_eq!(apply_namespace(Some(&existing), "waybar"), existing);
    }
}
