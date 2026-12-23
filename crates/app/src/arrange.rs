//! The space where monitors are dragged into place.

use eframe::egui::{self, Align2, Pos2, Rect, Sense, Stroke, StrokeKind, Vec2, pos2, vec2};
use umbriel_config_core::monitors::{Area, settle, snap};

pub struct Item {
    pub name: String,
    pub detail: String,
    pub area: Area,
}

#[derive(Default)]
pub struct Outcome {
    pub selected: Option<usize>,
    /// The monitor that was dropped, and where.
    pub moved: Option<(usize, Area)>,
    /// A monitor is still being dragged.
    pub held: bool,
}

/// `finish` drops a monitor that is still being dragged where it is now.
pub fn show(
    ui: &mut egui::Ui,
    items: &[Item],
    selected: usize,
    editable: bool,
    finish: bool,
) -> Outcome {
    let mut outcome = Outcome::default();
    let size = vec2(ui.available_width().min(720.0), 320.0);
    let (space, _) = ui.allocate_exact_size(size, Sense::hover());
    let visuals = ui.visuals().clone();
    let painter = ui.painter_at(space);
    painter.rect_filled(space, 8.0, visuals.extreme_bg_color);
    let Some(view) = View::fit(space, items) else {
        return outcome;
    };

    for (i, item) in items.iter().enumerate() {
        let id = ui.scope_id().with(("monitor", &item.name));
        let home = view.rect(&item.area);
        let sense = if editable {
            Sense::click_and_drag()
        } else {
            Sense::click()
        };
        let response = ui.interact(home, id, sense);
        response.widget_info(|| {
            egui::WidgetInfo::selected(
                egui::accesskit::Role::Button,
                true,
                i == selected,
                &item.name,
            )
        });
        if response.clicked() || response.drag_started() {
            outcome.selected = Some(i);
        }

        let mut area = item.area;
        let offset_id = id.with("offset");
        if response.dragged() || response.drag_stopped() {
            let mut offset: Vec2 = ui.data(|d| d.get_temp(offset_id)).unwrap_or_default();
            offset += response.drag_delta();
            ui.data_mut(|d| d.insert_temp(offset_id, offset));
            let logical = offset / view.zoom;
            area.x += logical.x.round() as i64;
            area.y += logical.y.round() as i64;
            let others: Vec<_> = items
                .iter()
                .enumerate()
                .filter(|(o, _)| *o != i)
                .map(|(_, o)| o.area)
                .collect();
            area = snap(area, &others, (10.0 / view.zoom) as i64);
            outcome.held = response.dragged() && !finish;
            if !outcome.held {
                ui.data_mut(|d| d.remove::<Vec2>(offset_id));
                area = settle(area, &others);
                if area != item.area {
                    outcome.moved = Some((i, area));
                }
            }
        }

        let style = if i == selected {
            (visuals.selection.bg_fill, visuals.selection.stroke.color)
        } else {
            let widget = ui.style().interact(&response);
            (widget.bg_fill, widget.text_color())
        };
        let rect = view.rect(&area);
        painter.rect_filled(rect, 4.0, style.0);
        painter.rect_stroke(rect, 4.0, Stroke::new(1.0, style.1), StrokeKind::Inside);
        let painter = painter.with_clip_rect(rect.intersect(space));
        let font = egui::TextStyle::Body.resolve(ui.style());
        painter.text(
            rect.center(),
            Align2::CENTER_BOTTOM,
            &item.name,
            font,
            style.1,
        );
        let font = egui::TextStyle::Small.resolve(ui.style());
        painter.text(
            rect.center(),
            Align2::CENTER_TOP,
            &item.detail,
            font,
            style.1,
        );
        if editable {
            response.on_hover_cursor(egui::CursorIcon::Grab);
        }
    }
    outcome
}

/// Fits all monitors in the space with room around them to drag into.
struct View {
    origin: Pos2,
    zoom: f32,
}

impl View {
    fn fit(space: Rect, items: &[Item]) -> Option<Self> {
        let bounds = items
            .iter()
            .map(|i| Rect::from_min_size(corner(&i.area), extent(&i.area)))
            .reduce(Rect::union)?;
        let room = space.size() * 0.6;
        let zoom = (room.x / bounds.width()).min(room.y / bounds.height());
        let origin = space.center() - bounds.center().to_vec2() * zoom;
        Some(Self { origin, zoom })
    }

    fn rect(&self, area: &Area) -> Rect {
        let min = self.origin + corner(area).to_vec2() * self.zoom;
        // A gap of a point keeps neighbors apart to the eye.
        Rect::from_min_size(min, extent(area) * self.zoom).shrink(1.0)
    }
}

fn corner(area: &Area) -> Pos2 {
    pos2(area.x as f32, area.y as f32)
}

fn extent(area: &Area) -> Vec2 {
    vec2(area.width as f32, area.height as f32)
}
