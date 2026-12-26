//! The menu of sections: an icon, a name and a short description each.

use eframe::egui::{self, FontFamily, FontId, Sense, StrokeKind, TextStyle, vec2};
use egui_phosphor::regular as icon;

use crate::text::Text;

/// The page of backups. Not one of Umbriel's sections, whose names have no dash.
pub const BACKUPS: &str = "app-backups";
/// The page with the options of this app itself.
pub const APP_SETTINGS: &str = "app-settings";
/// The page about this app itself.
pub const ABOUT: &str = "app-about";
/// The pages below Umbriel's sections, in this order.
pub const OWN: [&str; 3] = [BACKUPS, APP_SETTINGS, ABOUT];

/// Small sections without an entry of their own, and the page that shows each one below its own
/// settings, in this order.
const JOINED: [(&str, &str); 3] = [
    ("workspace", "workspaces"),
    ("events", "general"),
    ("screencast", "general"),
];

const FONT: &str = "phosphor";
const ICON_SIZE: f32 = 22.0;
const PADDING: f32 = 8.0;

/// The page that shows a section. Usually its own, also when another Umbriel lacks the page that it
/// would join.
pub fn page<'a>(section: &'a str, sections: &[String]) -> &'a str {
    let joined = JOINED.iter().find(|(joined, _)| *joined == section);
    let page = joined.map(|(_, page)| *page);
    page.filter(|page| sections.iter().any(|s| s == page))
        .unwrap_or(section)
}

/// The sections that have an entry in the menu.
pub fn pages(sections: &[String]) -> Vec<String> {
    let has_entry = |section: &&String| page(section, sections) == section.as_str();
    sections.iter().filter(has_entry).cloned().collect()
}

/// The section of a setting that is on the page of another one, and its place there.
pub fn joined(page: &str, path: &str) -> Option<(usize, &'static str)> {
    let section = path.split('.').next()?;
    let place = JOINED
        .iter()
        .position(|joined| *joined == (section, page))?;
    Some((place, JOINED[place].0))
}

/// Icons get a font family of their own, so they never replace characters in ordinary text. The
/// app's own icon is an SVG image, which needs a loader.
pub fn install_icons(ctx: &egui::Context) {
    let mut fonts = egui::FontDefinitions::default();
    let bytes = egui_phosphor::Variant::Regular.font_bytes();
    egui_phosphor::add_font_bytes_as_family(&mut fonts, FONT, bytes);
    ctx.set_fonts(fonts);
    egui_extras::install_image_loaders(ctx);
}

/// The icon of a section. A section from a newer Umbriel gets a neutral one.
fn icon(section: &str) -> Option<&'static str> {
    Some(match section {
        "appearance" => icon::APP_WINDOW,
        "colors" => icon::PALETTE,
        "layout" => icon::SQUARES_FOUR,
        "animation" => icon::FILM_STRIP,
        "effects" => icon::SPARKLE,
        "input" => icon::MOUSE,
        "keybinds" => icon::KEYBOARD,
        "global_shortcuts" => icon::COMMAND,
        "output" => icon::MONITOR,
        "workspaces" => icon::STACK,
        "workspace" => icon::TAG,
        "overview" => icon::BROWSERS,
        "hot_corners" => icon::CORNERS_OUT,
        "scratchpad" => icon::TRAY,
        "window_rule" => icon::FUNNEL,
        "layer_rule" => icon::SIDEBAR_SIMPLE,
        "general" => icon::GEAR,
        "events" => icon::LAPTOP,
        "screencast" => icon::SCREENCAST,
        "environment" => icon::TERMINAL,
        "security_context_rule" => icon::SHIELD_CHECK,
        "drm" => icon::GRAPHICS_CARD,
        BACKUPS => icon::CLOCK_COUNTER_CLOCKWISE,
        APP_SETTINGS => icon::WRENCH,
        ABOUT => icon::INFO,
        _ => return None,
    })
}

/// Shows the menu and returns the section that was clicked.
pub fn show(
    ui: &mut egui::Ui,
    text: &Text,
    sections: &[String],
    open: Option<&str>,
) -> Option<String> {
    let mut clicked = None;
    ui.spacing_mut().item_spacing.y = 2.0;
    for section in sections {
        if entry(ui, text, section, open == Some(section)).clicked() {
            clicked = Some(section.clone());
        }
    }
    clicked
}

fn entry(ui: &mut egui::Ui, text: &Text, section: &str, open: bool) -> egui::Response {
    let (name, description) = text.section(section);
    let width = ui.available_width();
    let indent = PADDING + ICON_SIZE + PADDING;
    let wrap = (width - indent - PADDING).max(40.0);
    // Colors are chosen below, once it is known whether the pointer is over the entry.
    let lay_out = |ui: &egui::Ui, text: &str, font: FontId| {
        ui.painter()
            .layout(text.to_owned(), font, egui::Color32::PLACEHOLDER, wrap)
    };
    let title = lay_out(ui, &name, TextStyle::Button.resolve(ui.style()));
    let small = FontId::proportional(11.0);
    let detail = (!description.is_empty()).then(|| lay_out(ui, &description, small));
    let text_height = title.size().y + detail.as_ref().map_or(0.0, |d| d.size().y);
    let height = text_height.max(ICON_SIZE) + PADDING;

    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::selected(egui::accesskit::Role::Button, ui.is_enabled(), open, &name)
    });
    ui.ctx()
        .accesskit_node_builder(response.id, |node| node.set_description(description));

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact_selectable(&response, open);
        if open || response.hovered() || response.has_focus() {
            let (radius, stroke) = (visuals.corner_radius, visuals.bg_stroke);
            ui.painter().rect(
                rect,
                radius,
                visuals.weak_bg_fill,
                stroke,
                StrokeKind::Inside,
            );
        }
        let color = visuals.text_color();
        ui.painter().text(
            egui::pos2(rect.left() + PADDING + ICON_SIZE / 2.0, rect.center().y),
            egui::Align2::CENTER_CENTER,
            icon(section).unwrap_or(icon::SLIDERS),
            FontId::new(ICON_SIZE, FontFamily::Name(FONT.into())),
            color,
        );
        let mut at = egui::pos2(rect.left() + indent, rect.center().y - text_height / 2.0);
        let title_height = title.size().y;
        ui.painter().galley(at, title, color);
        if let Some(detail) = detail {
            at.y += title_height;
            ui.painter().galley(at, detail, color.gamma_multiply(0.75));
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    #[test]
    fn look15_a_section_without_the_page_it_joins_keeps_its_entry() {
        let sections = ["events", "future", "workspace", "workspaces"].map(str::to_owned);
        assert_eq!(super::pages(&sections), ["events", "future", "workspaces"]);
        assert_eq!(super::page("events", &sections), "events");
        assert_eq!(super::page("workspace", &sections), "workspaces");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn every_section_has_its_own_icon() {
        let schema = umbriel_config_core::umbriel::Umbriel::default()
            .schema()
            .unwrap();
        let mut seen = HashSet::new();
        let own = super::OWN.map(str::to_owned);
        for section in schema.sections().into_iter().chain(own) {
            let icon = super::icon(&section).unwrap_or_else(|| panic!("{section} has no icon"));
            assert!(seen.insert(icon), "{section} shares its icon");
        }
    }
}
