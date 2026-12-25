//! The two groups of "Mouse and keyboard" that open and close (UI-001).

use eframe::egui::collapsing_header::paint_default_icon;
use eframe::egui::{self, FontId, Sense, StrokeKind, TextStyle, vec2};

use super::{App, leave_field};

/// The section that has groups.
pub(super) const SECTION: &str = "input";
/// The setting that has a group of its own.
const DEVICES: &str = "input.device";

const PADDING: f32 = 8.0;
const ARROW: f32 = 12.0;

/// In the order on the page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    General,
    Devices,
}

impl Group {
    /// Also places settings of a newer Umbriel, in the general group.
    pub fn of(path: &str) -> Self {
        if path == DEVICES {
            Self::Devices
        } else {
            Self::General
        }
    }
}

/// Kept until the app closes.
pub(super) struct State {
    general: bool,
    devices: bool,
    /// Asked to close, but still shown until no edit is open.
    closing: Option<Group>,
}

impl Default for State {
    /// UNSPECIFIED (OQ-011): which groups are open at first.
    fn default() -> Self {
        Self {
            general: true,
            devices: false,
            closing: None,
        }
    }
}

impl State {
    fn is_open(&self, group: Group) -> bool {
        match group {
            Group::General => self.general,
            Group::Devices => self.devices,
        }
    }

    pub fn set_open(&mut self, group: Group, open: bool) {
        match group {
            Group::General => self.general = open,
            Group::Devices => self.devices = open,
        }
    }
}

impl App {
    /// Shows the heading of a group. Returns whether to show its settings.
    pub(super) fn group_heading(&mut self, ui: &mut egui::Ui, group: Group) -> bool {
        let (name, description) = match group {
            Group::General => (
                self.text.get("input-group-general"),
                self.text.get("input-group-general-help"),
            ),
            Group::Devices => self.text.setting(DEVICES),
        };
        let groups = &mut self.input_groups;
        let open = groups.is_open(group) && groups.closing != Some(group);
        let response = heading(ui, &name, &description, open);
        if response.clicked() {
            if open {
                leave_field(&response);
                groups.closing = Some(group);
            } else {
                groups.closing = groups.closing.filter(|closing| *closing != group);
                groups.set_open(group, true);
            }
            response.ctx.request_repaint();
        }
        groups.is_open(group)
    }

    /// Runs after the settings, which tell whether an edit is still open.
    pub(super) fn close_group(&mut self, ctx: &egui::Context) {
        if self.unfinished.get() {
            return;
        }
        if let Some(group) = self.input_groups.closing.take() {
            self.input_groups.set_open(group, false);
            ctx.request_repaint();
        }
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
