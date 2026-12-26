//! The config path of a setting, which people see only when they ask for it (UI-001).

use eframe::egui::{self, Popup, PopupKind, Response, RichText, Sense};

use crate::text::Text;

/// The name of a setting. Pointing at it shows the path, and so does reaching it with the keyboard.
pub(super) fn name(ui: &mut egui::Ui, name: impl Into<RichText>, path: &str) -> Response {
    let label = egui::Label::new(name.into()).sense(Sense::focusable_noninteractive());
    let response = ui.add(label);
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_description(path));
    if response.gained_focus() {
        // Otherwise the path may appear outside the visible part of the page.
        response.scroll_to_me(None);
    }
    on_request(response, path)
}

/// Shows the path next to this widget while the pointer or the focus is on it.
pub(super) fn on_request(response: Response, path: &str) -> Response {
    if !response.has_focus() {
        // Also before the app manages the configuration, when parts of the page are off.
        return response
            .on_hover_ui(|ui| line(ui, path))
            .on_disabled_hover_ui(|ui| line(ui, path));
    }
    // No `Tooltip`, because only one can be open and this would hide those of other names.
    let width = response.ctx.global_style().spacing.tooltip_width;
    Popup::from_response(&response)
        .kind(PopupKind::Tooltip)
        .gap(4.0)
        .width(width)
        .sense(Sense::hover())
        .show(|ui| line(ui, path));
    response
}

/// Shows the path right away if the app has no name for this setting. The name made from the path
/// leaves out where the setting belongs, so it may not be the only one.
pub(super) fn if_unnamed(ui: &mut egui::Ui, text: &Text, setting: &str, path: &str) {
    if !text.names(setting) {
        line(ui, path);
    }
}

fn line(ui: &mut egui::Ui, path: &str) {
    ui.label(RichText::new(path).monospace().size(10.0).weak());
}
