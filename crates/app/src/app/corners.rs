//! The page "Screen corners": one row per corner (UI-001).

use eframe::egui::{self, RichText};
use umbriel_config_core::schema::Opt;

use crate::control::{self, Known};

use super::groups::Place;
use super::{App, caption_within, config_path};

/// The section this page shows.
pub(super) const SECTION: &str = "hot_corners";

/// The setting with the name of the corner, which turns it on or off.
const SWITCH: &str = "enabled";

/// The other settings in the row of a corner, with their short names there.
const PARTS: [(&str, &str); 2] = [("action", "corner-action"), ("delay_ms", "corner-delay")];

/// How wide the name of a corner is, at least and at most.
const NAME: (f32, f32) = (200.0, 520.0);

/// In the order on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Corner {
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
    /// What a newer Umbriel adds outside the corners this app knows.
    Unknown,
}

impl Corner {
    /// Its table in the section.
    fn key(self) -> Option<&'static str> {
        Some(match self {
            Corner::TopLeft => "top_left",
            Corner::TopRight => "top_right",
            Corner::BottomLeft => "bottom_left",
            Corner::BottomRight => "bottom_right",
            Corner::Unknown => return None,
        })
    }

    /// The corner a setting belongs to. `None` for settings of other sections.
    fn of(path: &str) -> Option<Self> {
        let rest = path.strip_prefix(SECTION)?.strip_prefix('.')?;
        let table = rest.split_once('.').map(|(table, _)| table);
        let known = [
            Corner::TopLeft,
            Corner::TopRight,
            Corner::BottomLeft,
            Corner::BottomRight,
        ];
        let found = known
            .into_iter()
            .find(|corner| table.is_some() && corner.key() == table);
        Some(found.unwrap_or(Corner::Unknown))
    }
}

/// Where a setting of this section is shown.
pub(super) fn place(path: &str) -> Place {
    Place {
        corner: Corner::of(path),
        ..Place::default()
    }
}

/// Whether the names of all controls of this setting say which one it is, because the settings of
/// the corners are alike.
pub(super) fn is_named_in_full(path: &str) -> bool {
    Corner::of(path).is_some()
}

impl App {
    /// The row of a corner. `settings` are all it has. Those of a newer Umbriel follow below.
    pub(super) fn corner(
        &mut self,
        ui: &mut egui::Ui,
        corner: Corner,
        settings: &[Opt],
        known: &Known,
    ) {
        let Some(table) = corner.key() else {
            for opt in settings {
                self.setting(ui, opt, known, true);
            }
            return;
        };
        let path = |key: &str| format!("{SECTION}.{table}.{key}");
        let find = |key: &str| settings.iter().find(|opt| opt.path == path(key));
        let switch = find(SWITCH);
        let parts = PARTS.map(|(key, name)| Some((find(key)?, name)));
        let parts: Vec<_> = parts.into_iter().flatten().collect();

        // As many settings side by side as fit next to the name, or else all below it.
        let gap = ui.spacing().item_spacing.x;
        let block = control::control_width(ui, &self.text.get("reset"));
        let room = ui.available_width();
        let left = |columns: usize| room - columns as f32 * (block + gap);
        let columns = (1..=parts.len().max(1)).rfind(|columns| left(*columns) >= NAME.0);
        let name_width = columns.map_or(room, |columns| left(columns).clamp(NAME.0, NAME.1));

        let mut changes = Vec::new();
        ui.push_id((SECTION, table), |ui| {
            let draw = |ui: &mut egui::Ui| {
                let label = caption_within(
                    ui,
                    &self.text,
                    &path(SWITCH),
                    Some(&path(SWITCH)),
                    name_width,
                );
                ui.vertical(|ui| {
                    if let Some(opt) = switch {
                        let new = self.corner_setting(ui, opt, label, known);
                        changes.extend(new.map(|new| (opt, new)));
                    }
                    let mut add = |ui: &mut egui::Ui| {
                        for (opt, name) in &parts {
                            ui.vertical(|ui| {
                                ui.set_max_width(block.min(ui.available_width()));
                                let label = self.corner_label(ui, opt, name);
                                let new = self.corner_setting(ui, opt, label, known);
                                changes.extend(new.map(|new| (*opt, new)));
                            });
                        }
                    };
                    if columns.is_some_and(|columns| columns > 1) {
                        ui.horizontal_top(add);
                    } else {
                        add(ui);
                    }
                });
            };
            if columns.is_some() {
                ui.horizontal_top(draw);
            } else {
                ui.vertical(draw);
            }
        });
        for (opt, new) in changes {
            self.apply(ui.ctx(), opt, &opt.segments(), new);
        }
        ui.separator();

        let in_row = |opt: &Opt| {
            let shown = parts.iter().map(|(part, _)| *part).chain(switch);
            shown.into_iter().any(|part| part.path == opt.path)
        };
        for opt in settings.iter().filter(|opt| !in_row(opt)) {
            self.setting(ui, opt, known, true);
        }
    }

    /// The short name of a setting in the row. Screen readers get the one with the corner.
    fn corner_label(&self, ui: &mut egui::Ui, opt: &Opt, name: &str) -> egui::Id {
        let name = RichText::new(self.text.get(name));
        let label = config_path::name(ui, name, &opt.path);
        let spoken = self.text.setting(&opt.path).0;
        ui.ctx()
            .accesskit_node_builder(label.id, |node| node.set_value(spoken));
        label.id
    }

    /// The control of a setting in the row, with its own Reset button.
    fn corner_setting(
        &self,
        ui: &mut egui::Ui,
        opt: &Opt,
        label: egui::Id,
        known: &Known,
    ) -> Option<Option<umbriel_config_core::Value>> {
        let name = self.text.setting(&opt.path).0;
        let mut field = self.field(opt, &opt.path, label, known, None);
        field.full_name = Some(&name);
        // Wraps, so that Reset stays visible in a very narrow window.
        ui.horizontal_wrapped(|ui| self.value(ui, &field, &opt.segments()))
            .inner
    }
}
