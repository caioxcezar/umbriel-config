//! The page "Animations": one row per animation, in groups (UI-001).

use eframe::egui;
use umbriel_config_core::curves::Curve;
use umbriel_config_core::schema::Opt;
use umbriel_config_core::{Value, value};

use crate::control::{self, Kind, Known};

use super::groups::{Fold, Group, Place};
use super::list::format_setting_value;
use super::{App, caption};

/// The section this page shows.
pub(super) const SECTION: &str = "animation";

/// The animations of each group, in the order on the page.
pub(super) const ANIMATIONS: [(Group, &[&str]); 2] = [
    (
        Group::Windows,
        &[
            "windows_in",
            "windows_out",
            "windows_move",
            "windows_resize",
            "windows_minimize",
            "windows_opacity",
            "windows_drag",
            "border",
            "dim_unfocused",
            "dialogs",
        ],
    ),
    (
        Group::Desktop,
        &["workspaces", "overview", "scratchpad", "layers"],
    ),
];

/// How many settings sum up an animation without a duration and curve.
const SUMMED_UP: usize = 2;

/// Where a setting of this section is shown. The general settings are in no group, and neither is
/// what a newer Umbriel adds outside the animations this app knows.
pub(super) fn place(path: &str) -> Place {
    let key = path.split('.').nth(1).unwrap_or_default();
    if ["beziers", "springs"].contains(&key) {
        return Group::Curves.into();
    }
    for (group, animations) in ANIMATIONS {
        if let Some(i) = animations.iter().position(|name| *name == key) {
            return Place {
                group: Some(group),
                animation: Some((i, animations[i])),
                ..Place::default()
            };
        }
    }
    Place::default()
}

/// The setting that turns an animation on or off.
fn switch(animation: &str) -> String {
    let key = match animation {
        "windows_drag" => "physics",
        _ => "enabled",
    };
    format!("{SECTION}.{animation}.{key}")
}

impl App {
    /// The row of an animation, and its other settings while it is open. `settings` are all it has.
    pub(super) fn animation(
        &mut self,
        ui: &mut egui::Ui,
        animation: &'static str,
        settings: &[Opt],
        known: &Known,
    ) {
        let switch = switch(animation);
        // One that a newer Umbriel describes in an unknown way is shown with the others.
        let is_switch =
            |opt: &&Opt| opt.path == switch && control::kind(opt) == Some(Kind::Checkbox);
        let on = settings.iter().find(is_switch);
        let fold = Fold::Animation(animation);
        let looks_open = self.groups.looks_open(fold);
        let name = self.text.setting(&switch).0;
        let summary = self.sum_up(animation, settings, known);
        let mut change = None;

        let button = ui.push_id((SECTION, animation), |ui| {
            let row = ui.horizontal(|ui| {
                let whole = format!("{SECTION}.{animation}");
                let key = on.map_or(&whole, |on| &on.path);
                let label = caption(ui, &self.text, &switch, Some(key));
                let controls = ui.vertical(|ui| {
                    if let Some(on) = on {
                        ui.horizontal(|ui| {
                            let field = self.field(on, key, label, known, None);
                            change = self.value(ui, &field, &on.segments());
                        });
                    }
                    let line = ui.horizontal_wrapped(|ui| {
                        let (shown, spoken) = if looks_open {
                            ("list-collapse", "list-collapse-name")
                        } else {
                            ("list-expand", "list-expand-name")
                        };
                        let button = ui.small_button(self.text.get(shown));
                        let spoken = self.text.with(spoken, &[("summary", &name)]);
                        ui.ctx().accesskit_node_builder(button.id, |node| {
                            node.set_label(spoken);
                            node.set_expanded(looks_open);
                        });
                        if !summary.is_empty() {
                            ui.weak(summary);
                        }
                        button
                    });
                    line.inner
                });
                controls.inner
            });
            row.inner
        });
        if let (Some(on), Some(new)) = (on, change) {
            self.apply(ui.ctx(), on, &on.segments(), new);
        }
        self.fold_on_click(fold, &button.inner);
        ui.separator();
        if self.groups.is_open(fold) {
            ui.indent(("settings", animation), |ui| {
                let others = settings.iter().filter(|opt| !is_switch(opt));
                for opt in others {
                    self.setting(ui, opt, known, true);
                }
            });
        }
    }

    /// A few words on how an animation plays: how long it takes and its curve. For one that has
    /// neither, its first numbers.
    fn sum_up(&self, animation: &str, settings: &[Opt], known: &Known) -> String {
        let find = |key: &str| {
            let path = format!("{SECTION}.{animation}.{key}");
            settings.iter().find(|opt| opt.path == path)
        };
        let Some(curve) = find("curve") else {
            let numbers = settings
                .iter()
                .filter(|opt| matches!(control::kind(opt), Some(Kind::Slider { .. })));
            let parts = numbers.filter_map(|opt| {
                let value = self.configured(&opt.path).cloned();
                let value = value.or_else(|| control::default(opt))?;
                Some(format_setting_value(&self.text, &opt.path, &value, false))
            });
            return self.text.list(&parts.take(SUMMED_UP).collect::<Vec<_>>());
        };

        // Umbriel passes the general value on only where it is written down. Otherwise each
        // animation has a default of its own.
        let configured = |key: &str| {
            self.configured(&format!("{SECTION}.{animation}.{key}"))
                .or_else(|| self.configured(&format!("{SECTION}.{key}")))
        };
        let chosen = configured("curve").and_then(Value::as_str);
        let duration = find("duration_ms");
        let default = duration.and_then(control::default);
        // A spring sets its own duration. The schema does not name the default curve, but it has no
        // default duration where that curve is a spring.
        let is_spring = match chosen {
            Some(chosen) => matches!(known.curves.resolve(chosen), Some(Curve::Spring(_))),
            None => default.is_none(),
        };
        let mut parts = Vec::new();
        if duration.is_some() && !is_spring {
            // With a curve that is no spring, all built-in durations are the general one.
            let general = || control::default(self.schema.option("animation.duration_ms")?);
            let value = configured("duration_ms").cloned().or(default);
            if let Some(ms) = value.or_else(general).as_ref().and_then(Value::as_integer) {
                let ms = ms.to_string();
                parts.push(self.text.with("animation-duration", &[("ms", &ms)]));
            }
        }
        parts.push(match chosen {
            Some(chosen) => control::curve_name(&self.text, known, &curve.path, chosen),
            None => self.text.get("animation-curve-standard"),
        });
        self.text.list(&parts)
    }

    /// What the configuration sets, in the app's files or in others.
    pub(super) fn configured(&self, path: &str) -> Option<&Value> {
        let path: Vec<_> = path.split('.').map(str::to_owned).collect();
        value::get(&self.loaded.owned, &path).or_else(|| self.elsewhere(&path))
    }
}
