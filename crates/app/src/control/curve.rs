//! The menu of an animation curve, beside a graph of the chosen one (UI-014).

use eframe::egui::{self, RichText};
use umbriel_config_core::curves::{self, ActiveCurves};

use super::{Field, Known};
use crate::text::Text;

/// The curves worth offering out of Umbriel's fifty. Any other stays if the configuration has it.
const BUILTIN: &[&str] = &[
    "linear",
    "ease",
    "easein",
    "easeout",
    "easeinout",
    "smooth",
    "snappy",
    "stiff",
    "overshoot",
    "bouncy",
    "bounce",
    "elastic",
];

/// A curve or spring to make for a setting. The app asks for its name.
#[derive(Debug, Clone, PartialEq)]
pub struct NewCurve {
    /// The setting it is for.
    pub path: String,
    pub is_spring: bool,
    /// The menu it was asked for in, which gets the focus back.
    pub menu: egui::Id,
}

/// The entry of the menu that `value` means, which may be spelled in another way.
fn meant<'a>(customs: &'a ActiveCurves, value: &str) -> Option<&'a str> {
    if let Some((name, _)) = customs.find(value) {
        return Some(name);
    }
    // Only among those offered: a custom curve may have taken the name of the one meant.
    let mut offered = BUILTIN.iter().filter(|name| customs.find(name).is_none());
    offered
        .find(|name| curves::same_builtin(name, value))
        .copied()
}

/// What the menu of the setting `path` shows when its curve is `value`.
pub fn curve_name(text: &Text, known: &Known, path: &str, value: &str) -> String {
    match meant(&known.curves, value) {
        Some(custom) if known.curves.find(custom).is_some() => custom.to_owned(),
        Some(builtin) => text.choice(path, builtin),
        None => value.to_owned(),
    }
}

struct Group {
    heading: &'static str,
    /// Values and their names.
    entries: Vec<(String, String)>,
}

impl Field<'_> {
    pub(super) fn curve(&self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let graph_name = self.text.with(
            "curves-graph-name",
            &[("name", &self.text.setting(&self.opt.path).0)],
        );
        ui.horizontal(|ui| {
            crate::app::curves::draw_curve_preview(
                ui,
                self.known.curves.resolve(current),
                egui::Vec2::new(56.0, 36.0),
                &graph_name,
            );
            self.curve_menu(ui, current)
        })
        .inner
    }

    fn curve_groups(&self) -> [Group; 3] {
        let customs = &self.known.curves;
        let same = |name: &String| (name.clone(), name.clone());
        // Umbriel looks at custom curves first, then at springs, so a name an earlier one took
        // does not reach the later one.
        let builtin = BUILTIN.iter().filter(|name| customs.find(name).is_none());
        let springs = customs.springs.keys().filter(|name| {
            let mut beziers = customs.beziers.keys();
            !beziers.any(|bezier| curves::same_name(name, bezier))
        });
        [
            Group {
                heading: "curves-group-builtin",
                entries: builtin
                    .map(|name| ((*name).to_owned(), self.choice(name)))
                    .collect(),
            },
            Group {
                heading: "curves-group-custom",
                entries: customs.beziers.keys().map(same).collect(),
            },
            Group {
                heading: "curves-group-springs",
                entries: springs.map(same).collect(),
            },
        ]
    }

    fn curve_menu(&self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let groups = self.curve_groups();
        let meant = meant(&self.known.curves, current);
        let shown = curve_name(self.text, self.known, &self.opt.path, current);

        let mut chosen = None;
        let mut create = None;
        let menu = egui::ComboBox::from_id_salt(self.key)
            .selected_text(shown)
            .width(190.0)
            .height(440.0)
            .truncate()
            .show_ui(ui, |ui| {
                if meant.is_none() && ui.selectable_label(true, current).clicked() {
                    ui.close();
                }
                for group in groups.iter().filter(|group| !group.entries.is_empty()) {
                    let title = self.text.get(group.heading);
                    let heading = ui.label(RichText::new(&title).small().strong());
                    ui.ctx().accesskit_node_builder(heading.id, |node| {
                        node.set_role(egui::accesskit::Role::Heading);
                        node.set_label(title);
                    });
                    for (value, name) in &group.entries {
                        let is_current = Some(value.as_str()) == meant;
                        if ui.selectable_label(is_current, name).clicked() {
                            chosen = (!is_current).then(|| value.clone());
                            ui.close();
                        }
                    }
                }
                // The app keeps the name of a new curve only for settings with one fixed place.
                if !self.opt.is_fixed() {
                    return;
                }
                ui.separator();
                for (label, is_spring) in [("curves-create", false), ("curves-create-spring", true)]
                {
                    if ui.selectable_label(false, self.text.get(label)).clicked() {
                        create = Some(is_spring);
                        ui.close();
                    }
                }
            })
            .response
            .labelled_by(self.label);
        if let Some(is_spring) = create {
            self.known.new_curve.set(Some(NewCurve {
                path: self.opt.path.clone(),
                is_spring,
                menu: menu.id,
            }));
        }
        chosen
    }
}
