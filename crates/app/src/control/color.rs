//! The color picker. egui has one too, but its texts are fixed in English.

use eframe::egui::{self, Color32, Pos2, Rect, Stroke, accesskit, ecolor};

use super::Field;

type Rgba = [u8; 4];

/// Hue, saturation, brightness and opacity, each from 0 to 1.
type Parts = [f32; 4];

const SATURATION: usize = 1;
const BRIGHTNESS: usize = 2;
const OPACITY: usize = 3;

const AREA: egui::Vec2 = egui::vec2(280.0, 160.0);

/// Reads `#RGB`, `#RGBA`, `#RRGGBB` and `#RRGGBBAA`. egui's own type forgets the color of
/// see-through ones.
fn parse(hex: &str) -> Option<Rgba> {
    let digits: Vec<u8> = hex
        .strip_prefix('#')?
        .chars()
        .map(|c| c.to_digit(16).map(|digit| digit as u8))
        .collect::<Option<_>>()?;
    let bytes: Vec<u8> = match digits.len() {
        3 | 4 => digits.iter().map(|digit| digit * 17).collect(),
        6 | 8 => digits.chunks(2).map(|two| two[0] * 16 + two[1]).collect(),
        _ => return None,
    };
    let opacity = bytes.get(3).copied().unwrap_or(255);
    Some([bytes[0], bytes[1], bytes[2], opacity])
}

fn format([r, g, b, a]: Rgba) -> String {
    format!("#{r:02X}{g:02X}{b:02X}{a:02X}")
}

fn to_parts(rgba: Rgba) -> Parts {
    let [r, g, b, a] = rgba.map(|byte| f32::from(byte) / 255.0);
    let (h, s, v) = ecolor::hsv_from_rgb([r, g, b]);
    [h, s, v, a]
}

fn to_rgba([h, s, v, a]: Parts) -> Rgba {
    let [r, g, b] = ecolor::rgb_from_hsv((h, s, v));
    [r, g, b, a].map(|part| (part * 255.0).round() as u8)
}

fn paint_color([r, g, b, a]: Rgba) -> Color32 {
    Color32::from_rgba_unmultiplied(r, g, b, a)
}

/// Paints a rectangle with a color for each corner of a grid. `at` gets places from 0 to 1.
fn paint_blend(
    painter: &egui::Painter,
    rect: Rect,
    columns: u32,
    rows: u32,
    at: impl Fn(f32, f32) -> Color32,
) {
    let mut mesh = egui::Mesh::default();
    for row in 0..=rows {
        for column in 0..=columns {
            let (x, y) = (column as f32 / columns as f32, row as f32 / rows as f32);
            mesh.colored_vertex(rect.lerp_inside(egui::vec2(x, y)), at(x, y));
            if row < rows && column < columns {
                let corner = row * (columns + 1) + column;
                let below = corner + columns + 1;
                mesh.add_triangle(corner, corner + 1, below);
                mesh.add_triangle(corner + 1, below, below + 1);
            }
        }
    }
    painter.add(mesh);
}

/// A ring that can be seen on any color. It is thicker while the keyboard controls it.
fn paint_handle(painter: &egui::Painter, center: Pos2, radius: f32, fill: Color32, focused: bool) {
    let width = if focused { 4.0 } else { 2.0 };
    painter.circle(
        center,
        radius,
        fill,
        Stroke::new(width + 2.0, Color32::BLACK),
    );
    painter.circle_stroke(center, radius, Stroke::new(width, Color32::WHITE));
}

impl Field<'_> {
    /// The picker, and a field for typing the color.
    pub(super) fn color(&self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let picked = parse(current)
            .and_then(|rgba| self.hold(ui, "picker", rgba, |ui, rgba| self.picker(ui, rgba)));
        let typed = self.draft(ui, "hex", current.to_owned(), |ui, hex| {
            ui.add(
                egui::TextEdit::singleline(hex)
                    .desired_width(90.0)
                    .font(egui::TextStyle::Monospace),
            )
        });
        picked
            .map(format)
            .or(typed.filter(|hex| parse(hex).is_some()))
    }

    /// A button in this color that opens the picker. Returns whether the user is still busy in it.
    fn picker(&self, ui: &mut egui::Ui, rgba: &mut Rgba) -> bool {
        let button = self.swatch(ui, *rgba);
        let popup = egui::Popup::from_toggle_button_response(&button)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .accessible_name(self.text.setting(&self.opt.path).0)
            .show(|ui| self.parts(ui, rgba));
        let Some(popup) = popup else {
            return false;
        };
        if popup.response.should_close() && ui.input(|i| i.key_pressed(egui::Key::Escape)) {
            // Whoever left with the keyboard goes on from where they came.
            button.request_focus();
        }
        popup.inner
    }

    fn swatch(&self, ui: &mut egui::Ui, rgba: Rgba) -> egui::Response {
        let size = ui.spacing().interact_size;
        let (rect, response) = ui.allocate_exact_size(size, egui::Sense::click());
        response.widget_info(|| {
            let mut info = egui::WidgetInfo::new(accesskit::Role::ColorWell);
            info.enabled = ui.is_enabled();
            info.current_text_value = Some(format(rgba));
            info
        });
        if ui.is_rect_visible(rect) {
            let stroke = ui.style().interact(&response).fg_stroke;
            let painter = ui.painter();
            egui::color_picker::show_color_at(painter, paint_color(rgba), rect);
            painter.rect_stroke(rect, 0.0, stroke, egui::StrokeKind::Inside);
        }
        response.labelled_by(self.label)
    }

    /// Everything in the popup.
    fn parts(&self, ui: &mut egui::Ui, rgba: &mut Rgba) -> bool {
        // Gray has no hue and black no saturation, so what the user chose is remembered here.
        let id = egui::Id::unique(("color parts", self.key));
        let mut parts = ui
            .data(|d| d.get_temp::<(Rgba, Parts)>(id))
            .filter(|(of, _)| of == rgba)
            .map_or_else(|| to_parts(*rgba), |(_, parts)| parts);
        let before = parts;

        ui.spacing_mut().slider_width = 150.0;
        let mut busy = self.area(ui, &mut parts);
        let names = [
            ("color-hue", 360.0, "color-degrees"),
            ("color-saturation", 100.0, "color-percent"),
            ("color-brightness", 100.0, "color-percent"),
            ("color-opacity", 100.0, "color-percent"),
        ];
        egui::Grid::new(id).num_columns(3).show(ui, |ui| {
            for (part, (name, max, unit)) in names.into_iter().enumerate() {
                let label = ui.label(self.text.get(name)).id;
                let unit = self.text.get(unit);
                for response in [
                    bar(ui, &mut parts, part, max),
                    number(ui, &mut parts[part], max, unit),
                ] {
                    let response = response.labelled_by(label);
                    busy |= response.has_focus() || response.dragged();
                }
                ui.end_row();
            }
        });

        if parts != before {
            *rgba = to_rgba(parts);
        }
        ui.data_mut(|d| d.insert_temp(id, (*rgba, parts)));
        busy
    }

    /// Saturation from left to right and brightness from bottom to top, for the pointer. The
    /// keyboard has the sliders below, so this takes no focus.
    fn area(&self, ui: &mut egui::Ui, parts: &mut Parts) -> bool {
        let (rect, response) = ui.allocate_exact_size(AREA, egui::Sense::DRAG);
        if let Some(pointer) = response.interact_pointer_pos() {
            let place = (pointer - rect.min) / rect.size();
            parts[SATURATION] = place.x.clamp(0.0, 1.0);
            parts[BRIGHTNESS] = 1.0 - place.y.clamp(0.0, 1.0);
        }
        let name = self.text.get("color-area");
        response.widget_info(|| {
            egui::WidgetInfo::labeled(accesskit::Role::Canvas, ui.is_enabled(), &name)
        });
        if ui.is_rect_visible(rect) {
            let [hue, saturation, brightness, _] = *parts;
            let color = |x: f32, y: f32| paint_color(to_rgba([hue, x, 1.0 - y, 1.0]));
            paint_blend(ui.painter(), rect, 16, 16, color);
            let place = egui::vec2(saturation, 1.0 - brightness);
            let fill = color(place.x, place.y);
            // Not cut off at the edges, where the pointer often ends.
            paint_handle(ui.painter(), rect.lerp_inside(place), 7.0, fill, false);
        }
        response.dragged()
    }
}

/// egui's slider, for its keyboard and screen reader support, painted with the colors to choose.
fn bar(ui: &mut egui::Ui, parts: &mut Parts, part: usize, max: f32) -> egui::Response {
    let before = (parts[part] * max).round();
    let mut shown = before;
    let slider = egui::Slider::new(&mut shown, 0.0..=max)
        .step_by(1.0)
        .handle_shape(egui::style::HandleShape::Circle)
        .show_value(false);
    let response = ui.add(slider);
    // Showing a color must not round it.
    if shown != before {
        parts[part] = shown / max;
    }
    let rect = response.rect;
    if ui.is_rect_visible(rect) {
        let color = |x: f32, _| {
            let mut parts = *parts;
            parts[part] = x;
            if part != OPACITY {
                parts[OPACITY] = 1.0;
            }
            if part < SATURATION {
                parts[SATURATION] = 1.0;
                parts[BRIGHTNESS] = 1.0;
            }
            paint_color(to_rgba(parts))
        };
        // As far from the ends as egui keeps the handle.
        let radius = rect.height() / 2.5;
        let rail = rect.shrink2(egui::vec2(radius, 0.0));
        if part == OPACITY {
            // Only the checkered background.
            egui::color_picker::show_color_at(ui.painter(), Color32::TRANSPARENT, rect);
        }
        // The ends of the slider beyond the handle continue the first and last color.
        let stretched = |x: f32, y| {
            let place = (rect.left() + x * rect.width() - rail.left()) / rail.width();
            color(place.clamp(0.0, 1.0), y)
        };
        paint_blend(ui.painter(), rect, 60, 1, stretched);
        let center = Pos2::new(egui::lerp(rail.x_range(), parts[part]), rect.center().y);
        let fill = color(parts[part], 0.0).to_opaque();
        paint_handle(
            ui.painter(),
            center,
            radius - 1.0,
            fill,
            response.has_focus(),
        );
    }
    response
}

fn number(ui: &mut egui::Ui, value: &mut f32, max: f32, unit: String) -> egui::Response {
    let before = (*value * max).round();
    let mut shown = before;
    let number = egui::DragValue::new(&mut shown)
        .range(0.0..=max)
        .max_decimals(0)
        .suffix(unit);
    let response = ui.add(number);
    if shown != before {
        *value = shown / max;
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn look05_every_notation_is_read_without_losing_a_see_through_color() {
        assert_eq!(parse("#1af"), Some([0x11, 0xAA, 0xFF, 0xFF]));
        assert_eq!(parse("#1af8"), Some([0x11, 0xAA, 0xFF, 0x88]));
        assert_eq!(parse("#7FC8ff"), Some([0x7F, 0xC8, 0xFF, 0xFF]));
        assert_eq!(parse("#7fc8ff00"), Some([0x7F, 0xC8, 0xFF, 0x00]));
        for wrong in ["", "#", "7fc8ff", "#12345", "#gggggg", "#ééé", "#+1+1+1"] {
            assert_eq!(parse(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn look05_colors_survive_the_way_through_hue_and_back() {
        for r in (0..=255).step_by(5) {
            for g in (0..=255).step_by(5) {
                for b in (0..=255).step_by(5) {
                    let rgba = [r, g, b, r];
                    assert_eq!(to_rgba(to_parts(rgba)), rgba);
                }
            }
        }
    }
}
