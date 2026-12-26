//! One line of a list that opens and closes what is below it (UI-001, UI-003).

use std::sync::Arc;

use eframe::egui::collapsing_header::paint_default_icon;
use eframe::egui::text::LayoutJob;
use eframe::egui::{self, FontSelection, Galley, RichText, Sense, vec2};

const PADDING: f32 = 6.0;
const ARROW: f32 = 10.0;

/// How wide the left column is at least, and at most as a share of the row.
const LEAD: (f32, f32) = (120.0, 0.4);

pub(super) struct Row<'a> {
    /// The left column: what the row is about.
    pub lead: Vec<RichText>,
    pub text: &'a str,
    /// Weaker, after the text.
    pub details: &'a str,
    /// How many lines the text and details may take before they are cut off.
    pub max_rows: usize,
    /// Small, below the text.
    pub below: &'a str,
    /// The name for screen readers.
    pub spoken: &'a str,
    /// What else screen readers say.
    pub description: &'a str,
    pub open: bool,
}

/// The width of the left column. It is the same for all rows of a list, so that their texts stand
/// below each other.
pub(super) fn lead_width(ui: &egui::Ui, leads: impl Iterator<Item = Vec<RichText>>) -> f32 {
    let widths = leads.map(|lead| lay_out(ui, lead, f32::INFINITY, usize::MAX).size().x);
    let most = (ui.available_width() * LEAD.1).max(LEAD.0);
    // Rounded up, or else the widest one could wrap.
    widths.fold(LEAD.0, f32::max).ceil().min(most)
}

fn lay_out(ui: &egui::Ui, parts: Vec<RichText>, width: f32, rows: usize) -> Arc<Galley> {
    let mut job = LayoutJob::default();
    for part in parts {
        let align = egui::Align::Center;
        part.append_to(&mut job, ui.style(), FontSelection::Default, align);
    }
    job.wrap.max_width = width.max(40.0);
    job.wrap.max_rows = rows;
    ui.painter().layout_job(job)
}

impl Row<'_> {
    pub fn show(self, ui: &mut egui::Ui, lead_width: f32) -> egui::Response {
        let width = ui.available_width();
        let indent = PADDING + ARROW + PADDING;
        let text_at = indent + lead_width + 2.0 * PADDING;
        let room = width - text_at - PADDING;
        let color = ui.visuals().text_color();
        let weak = ui.visuals().weak_text_color();
        let lead = lay_out(ui, self.lead, lead_width, usize::MAX);
        let mut text = vec![RichText::new(self.text).color(color)];
        if !self.details.is_empty() {
            text.push(RichText::new(format!("   {}", self.details)).color(weak));
        }
        let text = lay_out(ui, text, room, self.max_rows);
        let below = (!self.below.is_empty()).then(|| {
            let below = RichText::new(self.below).small().color(weak);
            lay_out(ui, vec![below], room, usize::MAX)
        });

        let more = below.as_ref().map_or(0.0, |below| below.size().y);
        let height = lead.size().y.max(text.size().y + more) + 2.0 * PADDING;
        let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
        response.widget_info(|| {
            egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), self.spoken)
        });
        ui.ctx().accesskit_node_builder(response.id, |node| {
            if !self.description.is_empty() {
                node.set_description(self.description);
            }
            node.set_expanded(self.open);
        });
        if !ui.is_rect_visible(rect) {
            return response;
        }

        let visuals = ui.style().interact(&response);
        if self.open || response.hovered() || response.has_focus() {
            ui.painter()
                .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        if response.has_focus() {
            let stroke = ui.visuals().selection.stroke;
            let inside = egui::StrokeKind::Inside;
            ui.painter()
                .rect_stroke(rect, visuals.corner_radius, stroke, inside);
        }
        let first = lead.rows.first().map_or(0.0, |row| row.height());
        let middle = rect.min + vec2(PADDING + ARROW / 2.0, PADDING + first / 2.0);
        let arrow = egui::Rect::from_center_size(middle, egui::Vec2::splat(ARROW));
        let arrow = response.clone().with_new_rect(arrow);
        paint_default_icon(ui, if self.open { 1.0 } else { 0.0 }, &arrow);
        ui.painter()
            .galley(rect.min + vec2(indent, PADDING), lead, color);
        let at = rect.min + vec2(text_at, PADDING);
        let below_at = at + vec2(0.0, text.size().y);
        ui.painter().galley(at, text, color);
        if let Some(below) = below {
            ui.painter().galley(below_at, below, weak);
        }
        response
    }
}
