//! Groups of settings that open and close, on the pages that have them (UI-001).

use std::collections::BTreeSet;

use eframe::egui::collapsing_header::paint_default_icon;
use eframe::egui::{self, FontId, Sense, StrokeKind, TextStyle, vec2};

use super::{App, animations, config_path, leave_field};

/// The setting that has a group of its own.
const DEVICES: &str = "input.device";

const PADDING: f32 = 8.0;
const ARROW: f32 = 12.0;

/// In the order on their page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    /// "Mouse and keyboard".
    General,
    Devices,
    /// "Animations".
    Windows,
    Desktop,
    Curves,
}

/// Where a setting is on its page. What is in no group comes first and is always visible.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place {
    pub group: Option<Group>,
    /// The animation it belongs to, by its place in the group and its key.
    pub animation: Option<(usize, &'static str)>,
}

impl Place {
    /// Also places settings of a newer Umbriel.
    pub fn of(path: &str) -> Self {
        match path.split('.').next() {
            Some("input") if path == DEVICES => Group::Devices.into(),
            Some("input") => Group::General.into(),
            Some(animations::SECTION) => animations::place(path),
            _ => Self::default(),
        }
    }
}

impl From<Group> for Place {
    fn from(group: Group) -> Self {
        Self {
            group: Some(group),
            animation: None,
        }
    }
}

/// Something that opens and closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Fold {
    Group(Group),
    /// The settings of one animation, by its key.
    Animation(&'static str),
}

/// Kept until the app closes.
pub(super) struct State {
    open: BTreeSet<Fold>,
    /// Asked to close, but still shown until no edit is open.
    closing: BTreeSet<Fold>,
}

impl Default for State {
    /// UNSPECIFIED (OQ-011, OQ-012): which groups are open at first.
    fn default() -> Self {
        Self {
            open: [Group::General, Group::Windows].map(Fold::Group).into(),
            closing: BTreeSet::new(),
        }
    }
}

impl State {
    /// Whether to show what is inside.
    pub fn is_open(&self, fold: Fold) -> bool {
        self.open.contains(&fold)
    }

    /// Whether to tell people that it is open.
    pub fn looks_open(&self, fold: Fold) -> bool {
        self.is_open(fold) && !self.closing.contains(&fold)
    }

    pub fn set_open(&mut self, fold: Fold, open: bool) {
        self.closing.remove(&fold);
        if open {
            self.open.insert(fold);
        } else {
            self.open.remove(&fold);
        }
    }

    /// Opens everything, for tests that look at every setting.
    #[cfg(test)]
    pub fn open_all(&mut self) {
        use Group::{Curves, Desktop, Devices, General, Windows};
        let groups = [General, Devices, Windows, Desktop, Curves].map(Fold::Group);
        self.open.extend(groups);
        for (_, names) in animations::ANIMATIONS {
            self.open.extend(names.iter().copied().map(Fold::Animation));
        }
    }
}

impl App {
    /// Shows the heading of a group. Returns whether to show its settings.
    pub(super) fn group_heading(&mut self, ui: &mut egui::Ui, group: Group) -> bool {
        let text = &self.text;
        let (name, description) = match group {
            Group::General => (
                text.get("input-group-general"),
                text.get("input-group-general-help"),
            ),
            Group::Devices => text.setting(DEVICES),
            Group::Windows => (
                text.get("animation-group-windows"),
                text.get("animation-group-windows-help"),
            ),
            Group::Desktop => (
                text.get("animation-group-desktop"),
                text.get("animation-group-desktop-help"),
            ),
            Group::Curves => (
                text.get("animation-group-curves"),
                text.get("animation-group-curves-help"),
            ),
        };
        let fold = Fold::Group(group);
        let mut response = heading(ui, &name, &description, self.groups.looks_open(fold));
        if group == Group::Devices {
            // This heading is also the name of a setting.
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description(format!("{description}\n{DEVICES}"));
            });
            response = config_path::on_request(response, DEVICES);
        }
        self.fold_on_click(fold, &response);
        self.groups.is_open(fold)
    }

    /// Opens or closes when this button was clicked. An edit that is still open is finished first.
    pub(super) fn fold_on_click(&mut self, fold: Fold, button: &egui::Response) {
        if !button.clicked() {
            return;
        }
        if self.groups.looks_open(fold) {
            leave_field(button);
            self.groups.closing.insert(fold);
        } else {
            self.groups.set_open(fold, true);
        }
        button.ctx.request_repaint();
    }

    /// Runs after the settings, which tell whether an edit is still open.
    pub(super) fn close_folds(&mut self, ctx: &egui::Context) {
        if self.unfinished.get() || self.groups.closing.is_empty() {
            return;
        }
        for fold in std::mem::take(&mut self.groups.closing) {
            self.groups.set_open(fold, false);
        }
        ctx.request_repaint();
    }
}

fn heading(ui: &mut egui::Ui, name: &str, description: &str, open: bool) -> egui::Response {
    let width = ui.available_width();
    let indent = PADDING + ARROW + PADDING;
    let wrap = (width - indent - PADDING).max(40.0);
    let lay_out = |text: &str, font: FontId| {
        ui.painter()
            .layout(text.to_owned(), font, egui::Color32::PLACEHOLDER, wrap)
    };
    let title = lay_out(name, TextStyle::Heading.resolve(ui.style()));
    let detail = lay_out(description, TextStyle::Body.resolve(ui.style()));
    let height = title.size().y + detail.size().y + 2.0 * PADDING;

    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), name)
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(description);
        // A click takes effect in the next frame, which tells the new state.
        node.set_expanded(open);
    });

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        ui.painter().rect(
            rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            StrokeKind::Inside,
        );
        let color = visuals.text_color();
        let at = rect.min + vec2(indent, PADDING);
        let below = at + vec2(0.0, title.size().y);
        let middle = egui::pos2(
            rect.left() + PADDING + ARROW / 2.0,
            at.y + title.size().y / 2.0,
        );
        ui.painter().galley(at, title, color);
        ui.painter()
            .galley(below, detail, color.gamma_multiply(0.75));
        let arrow = egui::Rect::from_center_size(middle, egui::Vec2::splat(ARROW));
        let arrow = response.clone().with_new_rect(arrow);
        paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &arrow);
    }
    ui.add_space(4.0);
    response
}
