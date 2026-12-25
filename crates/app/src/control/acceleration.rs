//! The editor of custom pointer acceleration: a graph of pointer speed against hand speed.

use eframe::egui::{self, Color32, Pos2, Rect, Sense, Shape, Stroke, Vec2};
use umbriel_config_core::acceleration::{Acceleration, SPEED, STEP};
use umbriel_config_core::curves::round3;

use super::{CUSTOM, Field, number_box, typing_id};

const GRAPH: Vec2 = Vec2::new(240.0, 170.0);
const MARGIN: f32 = 14.0;
/// How large a point is for the pointer.
const GRIP: f32 = 22.0;

/// The highest speed in the graph, with room to drag points up. The steady line always fits.
fn height(curve: &Acceleration) -> f64 {
    let highest = curve.points.iter().copied().fold(curve.reach(), f64::max);
    highest * 1.25
}

impl Field<'_> {
    /// The menu of profiles, and the editor for one of the user's own.
    pub(super) fn acceleration(&self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let custom = Acceleration::parse(current);
        let mut values = self.suggestions();
        let offered = values.iter().any(|(value, _)| value == current);
        if custom.is_none() && !offered && !current.trim().is_empty() {
            // A value the graph cannot show stays as text.
            return self.suggest(ui, current);
        }
        values.push((CUSTOM.into(), self.text.get("custom")));

        let id = typing_id(self.key);
        let opened = custom.is_some() || ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
        let shown = if opened { CUSTOM } else { current };
        if !opened {
            // Without an editor, stay level with the Reset button.
            let chosen = self.menu(ui, shown, &values)?;
            if chosen == CUSTOM {
                ui.data_mut(|d| d.insert_temp(id, true));
                return None;
            }
            return Some(chosen);
        }

        let (chosen, edited) = ui
            .vertical(|ui| {
                let chosen = self.menu(ui, shown, &values);
                (chosen, self.acceleration_editor(ui, custom))
            })
            .inner;
        if chosen.is_some() || edited.is_some() {
            // A custom value shows the editor by itself.
            ui.data_mut(|d| d.remove::<bool>(id));
        }
        chosen
            .or(edited.map(|curve| curve.to_string()))
            .filter(|new| new != current)
    }

    /// Without a curve in use, starts from a steady one and leaves the setting as it is until the
    /// user edits or accepts that.
    fn acceleration_editor(
        &self,
        ui: &mut egui::Ui,
        custom: Option<Acceleration>,
    ) -> Option<Acceleration> {
        let in_use = custom.is_some();
        let current = custom.unwrap_or_default();
        let start = current.clone();
        let mut accepted = false;
        let frame = egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.set_max_width(GRAPH.x);
            // The scale follows the saved curve, not the edit, which would move it under the pointer.
            let top = height(&current);
            let edited = self.hold(ui, "acceleration", current, |ui, curve| {
                let dragged = self.acceleration_graph(ui, curve, top);
                self.acceleration_numbers(ui, curve) || dragged
            });
            if !in_use {
                ui.label(self.text.get("accel-not-used"));
                accepted = ui.button(self.text.get("accel-use")).clicked();
            }
            edited
        });
        frame.inner.or(accepted.then_some(start))
    }

    /// Returns whether a point is being dragged.
    fn acceleration_graph(&self, ui: &mut egui::Ui, curve: &mut Acceleration, top: f64) -> bool {
        let setting = self.text.setting(&self.opt.path).0;
        let (rect, response) = ui.allocate_exact_size(GRAPH, Sense::hover());
        let label = self.text.with("accel-graph-name", &[("setting", &setting)]);
        response
            .widget_info(|| egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), &label));

        let inner = rect.shrink(MARGIN);
        let spacing = inner.width() / (curve.points.len() - 1) as f32;
        let place = |i: usize, speed: f64| {
            Pos2::new(
                inner.left() + i as f32 * spacing,
                inner.bottom() - (speed / top) as f32 * inner.height(),
            )
        };

        let mut dragging = false;
        let mut active = None;
        for i in 0..curve.points.len() {
            // One beyond the top can still be grabbed.
            let mut center = place(i, curve.points[i]);
            center.y = center.y.max(rect.top());
            let grip = Rect::from_center_size(center, Vec2::new(GRIP.min(spacing), GRIP));
            let id = egui::Id::unique(("acceleration point", self.key, i));
            // The keyboard uses the number boxes below.
            let point = ui.interact(grip, id, Sense::DRAG);
            let label = self.point_name(i, &setting);
            point.widget_info(|| {
                egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), &label)
            });
            if point.drag_started() {
                ui.data_mut(|d| d.insert_temp(id, curve.points[i]));
            }
            if point.dragged() {
                dragging = true;
                let origin = ui.input(|input| input.pointer.press_origin());
                let from = ui.data(|d| d.get_temp::<f64>(id));
                if let (Some(pos), Some(origin), Some(from)) =
                    (point.interact_pointer_pos(), origin, from)
                    && pos.y != origin.y
                {
                    // Relative to where it was grabbed, so that a mere click does not move it.
                    let by = f64::from((origin.y - pos.y) / inner.height()) * top;
                    let limit = top.max(from).min(*SPEED.end());
                    curve.points[i] = round3((from + by).clamp(*SPEED.start(), limit));
                }
            }
            if point.hovered() || point.dragged() {
                active = Some(i);
            }
        }
        if active.is_some() {
            ui.ctx().set_cursor_icon(egui::CursorIcon::ResizeVertical);
        }

        let painter = ui.painter_at(rect);
        let visuals = ui.visuals();
        let line = visuals.widgets.noninteractive.bg_stroke;
        painter.rect(
            rect,
            6.0,
            visuals.extreme_bg_color,
            line,
            egui::StrokeKind::Inside,
        );
        painter.line_segment([inner.left_top(), inner.left_bottom()], line);
        painter.line_segment([inner.left_bottom(), inner.right_bottom()], line);
        let steady = [place(0, 0.0), place(curve.points.len() - 1, curve.reach())];
        let weak = Stroke::new(1.2, visuals.weak_text_color());
        painter.extend(Shape::dashed_line(&steady, weak, 5.0, 4.0));

        let places: Vec<Pos2> = (0..curve.points.len())
            .map(|i| place(i, curve.points[i]))
            .collect();
        let accent = visuals.selection.bg_fill;
        painter.add(Shape::line(places.clone(), Stroke::new(2.2, accent)));
        // Many points stay apart.
        let radius = (spacing / 2.0).clamp(1.5, 6.0);
        for (i, center) in places.into_iter().enumerate() {
            let fill = if active == Some(i) {
                accent
            } else {
                visuals.widgets.active.bg_fill
            };
            let ring = Stroke::new(radius / 4.0, Color32::WHITE);
            painter.circle(center, radius, fill, ring);
        }
        dragging
    }

    /// Exact numbers. Returns whether the user is busy in one of them.
    fn acceleration_numbers(&self, ui: &mut egui::Ui, curve: &mut Acceleration) -> bool {
        let setting = self.text.setting(&self.opt.path).0;
        ui.label(self.text.get("accel-explanation"));
        let mut busy = false;
        let mut number = |ui: &mut egui::Ui, n: &mut f64, range, prefix: String, name: String| {
            let response = number_box(ui, n, range, |number| {
                number.speed(0.01).max_decimals(3).prefix(prefix)
            });
            ui.ctx()
                .accesskit_node_builder(response.id, |node| node.set_label(name));
            if response.changed() {
                *n = round3(*n);
            }
            busy |= response.has_focus() || response.dragged();
        };
        let name = self.text.with("accel-step-name", &[("setting", &setting)]);
        let prefix = self.text.get("accel-step-prefix");
        number(ui, &mut curve.step, STEP, prefix, name);
        ui.horizontal_wrapped(|ui| {
            for (i, point) in curve.points.iter_mut().enumerate() {
                let place = (i + 1).to_string();
                let prefix = self.text.with("accel-point-prefix", &[("number", &place)]);
                number(ui, point, SPEED, prefix, self.point_name(i, &setting));
            }
        });
        ui.horizontal_wrapped(|ui| {
            let mut button = |id: &str, name: &str, enabled: bool| {
                let button = egui::Button::new(self.text.get(id)).small();
                let response = ui.add_enabled(enabled, button);
                let name = self.text.with(name, &[("setting", &setting)]);
                ui.ctx()
                    .accesskit_node_builder(response.id, |node| node.set_label(name));
                response.clicked()
            };
            if button("accel-add", "accel-add-name", curve.can_add()) {
                curve.add_point();
            }
            if button("accel-remove", "accel-remove-name", curve.can_remove()) {
                curve.remove_last_point();
            }
        });
        busy
    }

    fn point_name(&self, i: usize, setting: &str) -> String {
        let number = (i + 1).to_string();
        self.text.with(
            "accel-point-name",
            &[("setting", setting), ("number", &number)],
        )
    }
}
