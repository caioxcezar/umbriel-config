//! Custom cubic Bézier curves (`animation.beziers`), custom springs (`animation.springs`),
//! curve graph rendering, and in-use removal warnings (UI-014).

use std::cell::Cell;
use std::collections::BTreeSet;

use eframe::egui::{self, Color32, Pos2, Rect, RichText, Sense, Stroke, Vec2};
use umbriel_config_core::curves::{
    self, Curve, CurveUsage, DEFAULT_BEZIER, DEFAULT_SPRING, NameError, Spring,
};
use umbriel_config_core::schema::Opt;
use umbriel_config_core::value;

use crate::control::{Known, NewCurve, number_box};
use crate::text::Text;

use super::groups::{Fold, Group};
use super::{App, animations, config_path};

#[derive(Default)]
pub(crate) struct State {
    expanded_beziers: BTreeSet<String>,
    expanded_springs: BTreeSet<String>,
    adding_bezier: Option<String>,
    adding_spring: Option<String>,
    pending_remove: Option<PendingRemove>,
    creating: Option<Creating>,
    /// The menu that gets the focus back once the question for a name is gone.
    refocus: Option<egui::Id>,
    /// A new curve or spring whose editor is not in view yet.
    reveal: Option<String>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        self.expanded_beziers.clear();
        self.expanded_springs.clear();
        self.adding_bezier = None;
        self.adding_spring = None;
        self.pending_remove = None;
        self.creating = None;
        self.refocus = None;
        self.reveal = None;
    }
}

/// A curve or spring that waits for its name.
struct Creating {
    new: NewCurve,
    name: String,
    /// Whether the question was shown already.
    opened: bool,
}

/// How the user answered the question for a name.
enum Naming {
    Add(String),
    Cancel,
}

struct PendingRemove {
    name: String,
    is_spring: bool,
    usages: Vec<CurveUsage>,
}

/// Draws a non-interactive preview graph of `curve` (or a subtle placeholder if `None`).
pub(crate) fn draw_curve_preview(
    ui: &mut egui::Ui,
    curve: Option<Curve>,
    size: Vec2,
    accessible_name: &str,
) -> egui::Response {
    let (rect, response) = ui.allocate_exact_size(size, Sense::hover());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), accessible_name)
    });

    if !ui.is_rect_visible(rect) {
        return response;
    }

    let painter = ui.painter_at(rect);
    let visuals = ui.visuals();
    painter.rect(
        rect,
        4.0,
        visuals.extreme_bg_color,
        visuals.widgets.noninteractive.bg_stroke,
        egui::StrokeKind::Inside,
    );

    let inner = rect.shrink2(Vec2::new(6.0, 5.0));
    if inner.width() <= 2.0 || inner.height() <= 2.0 {
        return response;
    }

    let Some(curve) = curve else {
        // Unknown curve: draw a subtle diagonal line so the box still looks intentional.
        let weak = Stroke::new(1.0, visuals.weak_text_color());
        painter.line_segment([inner.left_bottom(), inner.right_top()], weak);
        return response;
    };

    let samples = curve.sample(48);
    let (mut y_min, mut y_max) = (0.0_f64, 1.0_f64);
    for &(_, y) in &samples {
        if y.is_finite() {
            y_min = y_min.min(y);
            y_max = y_max.max(y);
        }
    }
    let span = (y_max - y_min).max(0.1);
    let pad = if y_min < 0.0 || y_max > 1.0 {
        span * 0.08
    } else {
        0.0
    };
    let lo = y_min - pad;
    let hi = y_max + pad;
    let map = |x: f64, y: f64| -> Pos2 {
        let nx = x.clamp(0.0, 1.0) as f32;
        let ny = ((y - lo) / (hi - lo)).clamp(0.0, 1.0) as f32;
        Pos2::new(
            inner.left() + nx * inner.width(),
            inner.bottom() - ny * inner.height(),
        )
    };

    // Baseline (y = 0) and target (y = 1) reference lines.
    let grid = Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color);
    let y0 = map(0.0, 0.0).y;
    let y1 = map(0.0, 1.0).y;
    painter.line_segment(
        [Pos2::new(inner.left(), y0), Pos2::new(inner.right(), y0)],
        grid,
    );
    painter.line_segment(
        [Pos2::new(inner.left(), y1), Pos2::new(inner.right(), y1)],
        grid,
    );

    let pts: Vec<Pos2> = samples
        .into_iter()
        .filter(|(x, y)| x.is_finite() && y.is_finite())
        .map(|(x, y)| map(x, y))
        .collect();
    let stroke = Stroke::new(1.8, visuals.selection.bg_fill);
    painter.add(egui::Shape::line(pts, stroke));

    let dot = visuals.selection.bg_fill;
    painter.circle_filled(map(0.0, 0.0), 2.0, dot);
    painter.circle_filled(map(1.0, 1.0), 2.0, dot);

    response
}

/// What the editors of custom curves and springs share.
struct Editor<'a> {
    editable: bool,
    /// Take the edit now, because the editor is about to go away.
    finish: bool,
    unfinished: &'a Cell<bool>,
    /// Part of the key of every draft, so that Discard and reloading drop them.
    generation: u64,
    text: &'a Text,
}

impl Editor<'_> {
    fn draft_id(&self, kind: &str, name: &str) -> egui::Id {
        egui::Id::unique((kind, self.generation, name))
    }

    /// Keeps `draft` while its control is in use, and hands the edit over in the first frame it is
    /// not. This does not wait for an event of the control: a click that ends an edit can also move
    /// or hide the control, which then never reports it.
    fn settle<T: Copy + PartialEq + Send + Sync + 'static, S: Send + Sync + Clone + 'static>(
        &self,
        ui: &egui::Ui,
        id: egui::Id,
        in_use: bool,
        current: T,
        draft: T,
        with: S,
    ) -> Option<T> {
        if in_use && !self.finish {
            if draft != current {
                self.unfinished.set(true);
            }
            ui.data_mut(|d| d.insert_temp(id, (draft, with)));
            return None;
        }
        ui.data_mut(|d| d.remove::<(T, S)>(id));
        (draft != current).then_some(draft)
    }
}

fn format_num(n: f64) -> String {
    let r = curves::round3(n);
    if (r - r.round()).abs() < 1e-6 {
        format!("{:.0}", r)
    } else {
        let s = format!("{r:.3}");
        s.trim_end_matches('0').trim_end_matches('.').to_owned()
    }
}

impl App {
    /// Editor for `animation.beziers`: custom cubic Bézier curves with draggable handles.
    pub(super) fn custom_beziers(&mut self, ui: &mut egui::Ui, opt: &Opt, _known: &Known) {
        let editable = self.editable();
        let (name, description) = self.text.setting(&opt.path);
        ui.horizontal_wrapped(|ui| {
            config_path::name(ui, RichText::new(name).strong().size(15.0), &opt.path);
            ui.add_enabled_ui(editable && self.curves.adding_bezier.is_none(), |ui| {
                if ui.button(self.text.get("curves-bezier-add")).clicked() {
                    self.curves.adding_bezier = Some(String::new());
                }
            });
        });
        if !description.is_empty() {
            ui.label(description);
        }
        config_path::if_unnamed(ui, &self.text, &opt.path, &opt.path);
        ui.add_space(4.0);

        if editable && self.curves.adding_bezier.is_some() {
            self.new_curve_form(ui, false);
        }

        let owned = curves::owned_beziers(&self.loaded.owned);
        let external =
            curves::external_beziers(&self.loaded.owned, &self.saved, &self.loaded.effective);

        if owned.is_empty() && external.is_empty() {
            ui.weak(self.text.get("curves-bezier-empty"));
        }

        for (curve_name, pts) in owned {
            self.owned_bezier_row(ui, editable, &curve_name, pts);
            ui.separator();
        }

        for (curve_name, pts) in external {
            ui.push_id(("external-bezier", &curve_name), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let preview_label = self
                        .text
                        .with("curves-graph-name", &[("name", &curve_name)]);
                    draw_curve_preview(
                        ui,
                        Some(Curve::Bezier(pts)),
                        Vec2::new(56.0, 36.0),
                        &preview_label,
                    );
                    ui.label(RichText::new(&curve_name).strong());
                    ui.weak(self.bezier_summary(pts));
                    ui.weak(self.text.get("set-elsewhere"));
                });
            });
            ui.separator();
        }
    }

    /// Editor for `animation.springs`: custom springs with stiffness and damping sliders.
    pub(super) fn custom_springs(&mut self, ui: &mut egui::Ui, opt: &Opt, _known: &Known) {
        let editable = self.editable();
        let (name, description) = self.text.setting(&opt.path);
        ui.horizontal_wrapped(|ui| {
            config_path::name(ui, RichText::new(name).strong().size(15.0), &opt.path);
            ui.add_enabled_ui(editable && self.curves.adding_spring.is_none(), |ui| {
                if ui.button(self.text.get("curves-spring-add")).clicked() {
                    self.curves.adding_spring = Some(String::new());
                }
            });
        });
        if !description.is_empty() {
            ui.label(description);
        }
        config_path::if_unnamed(ui, &self.text, &opt.path, &opt.path);
        ui.add_space(4.0);

        if editable && self.curves.adding_spring.is_some() {
            self.new_curve_form(ui, true);
        }

        let owned = curves::owned_springs(&self.loaded.owned);
        let external =
            curves::external_springs(&self.loaded.owned, &self.saved, &self.loaded.effective);

        if owned.is_empty() && external.is_empty() {
            ui.weak(self.text.get("curves-spring-empty"));
        }

        for (spring_name, spring) in owned {
            self.owned_spring_row(ui, editable, &spring_name, spring);
            ui.separator();
        }

        for (spring_name, spring) in external {
            ui.push_id(("external-spring", &spring_name), |ui| {
                ui.horizontal_wrapped(|ui| {
                    let preview_label = self
                        .text
                        .with("curves-graph-name", &[("name", &spring_name)]);
                    draw_curve_preview(
                        ui,
                        Some(Curve::Spring(spring)),
                        Vec2::new(56.0, 36.0),
                        &preview_label,
                    );
                    ui.label(RichText::new(&spring_name).strong());
                    ui.weak(self.spring_summary(spring));
                    ui.weak(self.text.get("set-elsewhere"));
                });
            });
            ui.separator();
        }
    }

    fn bezier_summary(&self, pts: [f64; 4]) -> String {
        let [x1, y1, x2, y2] = pts.map(format_num);
        self.text.with(
            "curves-bezier-summary",
            &[("x1", &x1), ("y1", &y1), ("x2", &x2), ("y2", &y2)],
        )
    }

    fn spring_summary(&self, spring: Spring) -> String {
        self.text.with(
            "curves-spring-summary",
            &[
                ("stiffness", &format_num(spring.stiffness)),
                ("damping", &format_num(spring.damping)),
            ],
        )
    }

    fn new_curve_form(&mut self, ui: &mut egui::Ui, is_spring: bool) {
        let adding = if is_spring {
            &mut self.curves.adding_spring
        } else {
            &mut self.curves.adding_bezier
        };
        let mut draft = adding.take().unwrap_or_default();
        let salt = if is_spring {
            "new-spring-form"
        } else {
            "new-bezier-form"
        };
        let answer = ui
            .push_id(salt, |ui| {
                egui::Frame::group(ui.style())
                    .show(ui, |ui| self.ask_name(ui, &mut draft, false))
                    .inner
            })
            .inner;
        match answer {
            Some(Naming::Add(name)) => self.add_curve(name, is_spring),
            Some(Naming::Cancel) => {}
            None if is_spring => self.curves.adding_spring = Some(draft),
            None => self.curves.adding_bezier = Some(draft),
        }
    }

    /// A field for the name of a new curve or spring, with "Add" and "Cancel".
    fn ask_name(&self, ui: &mut egui::Ui, draft: &mut String, focus: bool) -> Option<Naming> {
        let mut submit = false;
        let mut cancel = false;
        ui.horizontal_wrapped(|ui| {
            let label = ui.label(self.text.get("curves-name-label"));
            let edit = ui
                .add(
                    egui::TextEdit::singleline(draft)
                        .desired_width(180.0)
                        .hint_text(self.text.get("curves-name-hint")),
                )
                .labelled_by(label.id);
            if focus {
                edit.request_focus();
            }
            if edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter)) {
                submit = true;
            }
            let valid = self.editable() && self.new_name(draft).is_ok();
            ui.add_enabled_ui(valid, |ui| {
                if ui.button(self.text.get("add")).clicked() {
                    submit = true;
                }
            });
            if ui.button(self.text.get("cancel")).clicked() {
                cancel = true;
            }
        });
        let name = self.new_name(draft);
        if !draft.is_empty() && name == Err(NameError::Duplicate) {
            ui.label(
                RichText::new(self.text.get("curves-name-duplicate"))
                    .color(ui.visuals().error_fg_color),
            );
        }
        if cancel {
            return Some(Naming::Cancel);
        }
        let name = name.ok().filter(|_| submit && self.editable());
        name.map(Naming::Add)
    }

    fn new_name(&self, draft: &str) -> Result<String, NameError> {
        curves::validate_name(
            draft,
            &self.loaded.owned,
            &self.saved,
            &self.loaded.effective,
        )
    }

    /// Adds a curve or spring with its starting shape, and opens its editor.
    fn add_curve(&mut self, name: String, is_spring: bool) {
        if is_spring {
            let initial = DEFAULT_SPRING.clamped(&self.schema);
            curves::set_spring(&mut self.loaded.owned, &name, initial);
            self.curves.expanded_springs.insert(name);
        } else {
            curves::set_bezier(&mut self.loaded.owned, &name, DEFAULT_BEZIER);
            self.curves.expanded_beziers.insert(name);
        }
        self.message.clear();
    }

    /// Starts making a curve or spring that was asked for in the menu of a setting.
    pub(super) fn create_curve(&mut self, new: NewCurve) {
        self.curves.creating = Some(Creating {
            new,
            name: String::new(),
            opened: false,
        });
    }

    /// Asks for the name of a curve or spring made from the menu of a setting, which then uses it.
    pub(super) fn ask_for_curve_name(&mut self, ctx: &egui::Context) {
        if let Some(menu) = self.curves.refocus.take() {
            ctx.memory_mut(|memory| memory.request_focus(menu));
        }
        if self.closing || self.trial.is_some() || self.saving || self.planning {
            return;
        }
        let Some(mut creating) = self.curves.creating.take() else {
            return;
        };
        let is_spring = creating.new.is_spring;
        let (title, help) = if is_spring {
            ("curves-new-spring-title", "curves-new-spring-help")
        } else {
            ("curves-new-title", "curves-new-help")
        };
        let setting = self.text.setting(&creating.new.path).0;
        let dialog = egui::Modal::new(egui::Id::unique("creating-curve")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(self.text.get(title));
            ui.label(self.text.with(help, &[("setting", &setting)]));
            ui.add_space(8.0);
            self.ask_name(ui, &mut creating.name, !creating.opened)
        });
        creating.opened = true;
        let cancelled = dialog.should_close();
        match dialog.inner {
            Some(Naming::Add(name)) => {
                self.add_curve(name.clone(), is_spring);
                if let Some(opt) = self.schema.option(&creating.new.path).cloned() {
                    self.apply(ctx, &opt, &opt.segments(), Some(name.clone().into()));
                }
                // The setting may have been found by a search that leaves out the editor.
                self.search.clear();
                self.section = animations::SECTION.into();
                self.groups.set_open(Fold::Group(Group::Curves), true);
                self.curves.reveal = Some(name);
                ctx.request_repaint();
            }
            None if !cancelled => self.curves.creating = Some(creating),
            // In this frame the question still keeps the focus from what is behind it.
            _ => {
                self.curves.refocus = Some(creating.new.menu);
                ctx.request_repaint();
            }
        }
    }

    /// Brings the editor of a curve that was just made into view, with the focus on its button.
    fn reveal(&mut self, name: &str, row: &egui::Response, button: egui::Id) {
        if self.curves.reveal.as_deref() == Some(name) {
            self.curves.reveal = None;
            row.scroll_to_me(Some(egui::Align::Center));
            row.ctx.memory_mut(|memory| memory.request_focus(button));
        }
    }

    /// `leaving` tells that this frame is the last one of the editor.
    fn curve_editor(&self, editable: bool, leaving: bool) -> Editor<'_> {
        Editor {
            editable,
            finish: self.finish || leaving,
            unfinished: &self.unfinished,
            generation: self.generation,
            text: &self.text,
        }
    }

    fn owned_bezier_row(
        &mut self,
        ui: &mut egui::Ui,
        editable: bool,
        curve_name: &str,
        pts: [f64; 4],
    ) {
        let expanded = self.curves.expanded_beziers.contains(curve_name);
        let mut toggle_expand = false;
        let mut request_remove = false;
        let mut button = egui::Id::NULL;

        let row = ui.push_id(("owned-bezier", curve_name), |ui| {
            ui.horizontal_wrapped(|ui| {
                let preview_label = self.text.with("curves-graph-name", &[("name", curve_name)]);
                draw_curve_preview(
                    ui,
                    Some(Curve::Bezier(pts)),
                    Vec2::new(56.0, 36.0),
                    &preview_label,
                );
                ui.label(RichText::new(curve_name).strong());
                ui.weak(self.bezier_summary(pts));

                let (btn_text, btn_acc) = if expanded {
                    (
                        self.text.get("list-collapse"),
                        self.text.with("curves-hide-name", &[("name", curve_name)]),
                    )
                } else {
                    (
                        self.text.get("list-expand"),
                        self.text.with("curves-edit-name", &[("name", curve_name)]),
                    )
                };
                let btn = ui.small_button(btn_text);
                button = btn.id;
                ui.ctx()
                    .accesskit_node_builder(btn.id, |node| node.set_label(btn_acc));
                if btn.clicked() {
                    toggle_expand = true;
                }

                ui.add_enabled_ui(editable, |ui| {
                    let rm = ui.small_button(self.text.get("remove"));
                    let rm_acc = self
                        .text
                        .with("curves-remove-name", &[("name", curve_name)]);
                    ui.ctx()
                        .accesskit_node_builder(rm.id, |node| node.set_label(rm_acc));
                    if rm.clicked() {
                        request_remove = true;
                    }
                });
            });

            if expanded {
                ui.add_space(6.0);
                let editor = self.curve_editor(editable, toggle_expand || request_remove);
                if let Some(updated) = bezier_editor_canvas(ui, curve_name, pts, &editor) {
                    curves::set_bezier(&mut self.loaded.owned, curve_name, updated);
                    self.message.clear();
                }
            }
        });

        self.reveal(curve_name, &row.response, button);
        if request_remove {
            self.request_remove_curve(curve_name, false);
        } else if toggle_expand {
            if expanded {
                self.curves.expanded_beziers.remove(curve_name);
            } else {
                self.curves.expanded_beziers.insert(curve_name.to_owned());
            }
        }
    }

    fn owned_spring_row(
        &mut self,
        ui: &mut egui::Ui,
        editable: bool,
        spring_name: &str,
        spring: Spring,
    ) {
        let expanded = self.curves.expanded_springs.contains(spring_name);
        let mut toggle_expand = false;
        let mut request_remove = false;
        let mut button = egui::Id::NULL;

        let row = ui.push_id(("owned-spring", spring_name), |ui| {
            ui.horizontal_wrapped(|ui| {
                let preview_label = self
                    .text
                    .with("curves-graph-name", &[("name", spring_name)]);
                draw_curve_preview(
                    ui,
                    Some(Curve::Spring(spring)),
                    Vec2::new(56.0, 36.0),
                    &preview_label,
                );
                ui.label(RichText::new(spring_name).strong());
                ui.weak(self.spring_summary(spring));

                let (btn_text, btn_acc) = if expanded {
                    (
                        self.text.get("list-collapse"),
                        self.text.with("curves-hide-name", &[("name", spring_name)]),
                    )
                } else {
                    (
                        self.text.get("list-expand"),
                        self.text.with("curves-edit-name", &[("name", spring_name)]),
                    )
                };
                let btn = ui.small_button(btn_text);
                button = btn.id;
                ui.ctx()
                    .accesskit_node_builder(btn.id, |node| node.set_label(btn_acc));
                if btn.clicked() {
                    toggle_expand = true;
                }

                ui.add_enabled_ui(editable, |ui| {
                    let rm = ui.small_button(self.text.get("remove"));
                    let rm_acc = self
                        .text
                        .with("curves-remove-name", &[("name", spring_name)]);
                    ui.ctx()
                        .accesskit_node_builder(rm.id, |node| node.set_label(rm_acc));
                    if rm.clicked() {
                        request_remove = true;
                    }
                });
            });

            if expanded {
                ui.add_space(6.0);
                let stiffness_opt = self.schema.option("animation.springs.<name>.stiffness");
                let damping_opt = self.schema.option("animation.springs.<name>.damping");
                let k_min = stiffness_opt.and_then(|o| o.min).unwrap_or(1.0);
                let k_max = stiffness_opt.and_then(|o| o.max).unwrap_or(10000.0);
                let d_min = damping_opt.and_then(|o| o.min).unwrap_or(0.01);
                let d_max = damping_opt.and_then(|o| o.max).unwrap_or(5.0);

                let editor = self.curve_editor(editable, toggle_expand || request_remove);
                if let Some(updated) = spring_editor_panel(
                    ui,
                    spring_name,
                    spring,
                    (k_min, k_max),
                    (d_min, d_max),
                    &editor,
                ) {
                    curves::set_spring(&mut self.loaded.owned, spring_name, updated);
                    self.message.clear();
                }
            }
        });

        self.reveal(spring_name, &row.response, button);
        if request_remove {
            self.request_remove_curve(spring_name, true);
        } else if toggle_expand {
            if expanded {
                self.curves.expanded_springs.remove(spring_name);
            } else {
                self.curves.expanded_springs.insert(spring_name.to_owned());
            }
        }
    }

    fn request_remove_curve(&mut self, name: &str, is_spring: bool) {
        let usages = curves::usages(
            name,
            &self.schema,
            &self.loaded.owned,
            &self.saved,
            &self.loaded.effective,
        );
        if usages.is_empty() {
            if is_spring {
                curves::remove_spring(&mut self.loaded.owned, name);
                self.curves.expanded_springs.remove(name);
            } else {
                curves::remove_bezier(&mut self.loaded.owned, name);
                self.curves.expanded_beziers.remove(name);
            }
            self.message.clear();
        } else {
            self.curves.pending_remove = Some(PendingRemove {
                name: name.to_owned(),
                is_spring,
                usages,
            });
        }
    }

    /// Confirmation dialog when removing a custom curve or spring that is still in use.
    pub(super) fn ask_to_remove_curve(&mut self, ctx: &egui::Context) {
        if self.closing || self.trial.is_some() || self.saving || self.planning {
            return;
        }
        let Some(pending) = self.curves.pending_remove.take() else {
            return;
        };
        let setting_names: Vec<String> = pending
            .usages
            .iter()
            .map(|u| self.text.setting(&u.path).0)
            .collect();
        let count_str = setting_names.len().to_string();
        let list_str = self.text.list(&setting_names);
        let has_owned = pending.usages.iter().any(|u| !u.external);
        let has_external = pending.usages.iter().any(|u| u.external);

        let dialog = egui::Modal::new(egui::Id::unique("removing-curve")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(self.text.get("curves-remove-warning-title"));
            ui.label(self.text.with(
                "curves-remove-warning-body",
                &[
                    ("name", &pending.name),
                    ("settings", &list_str),
                    ("count", &count_str),
                ],
            ));
            if has_owned {
                ui.label(self.text.get("curves-remove-warning-reset"));
            }
            if has_external {
                ui.label(self.text.get("curves-remove-warning-external"));
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let confirm = ui
                    .button(self.text.get("curves-remove-warning-confirm"))
                    .clicked();
                let cancel = ui.button(self.text.get("cancel")).clicked();
                (confirm, cancel)
            })
            .inner
        });

        let (confirm, cancel) = dialog.inner;
        if confirm {
            if pending.is_spring {
                curves::remove_spring(&mut self.loaded.owned, &pending.name);
                self.curves.expanded_springs.remove(&pending.name);
            } else {
                curves::remove_bezier(&mut self.loaded.owned, &pending.name);
                self.curves.expanded_beziers.remove(&pending.name);
            }
            for usage in &pending.usages {
                if !usage.external
                    && let Some(opt) = self.schema.option(&usage.path).cloned()
                {
                    let segments = opt.segments();
                    self.apply(ctx, &opt, &segments, None);
                }
            }
            self.message.clear();
        } else if !cancel && !dialog.should_close() {
            self.curves.pending_remove = Some(pending);
        }
    }
}

/// Interactive two-handle cubic Bézier editor plus numeric coordinate inputs.
fn bezier_editor_canvas(
    ui: &mut egui::Ui,
    name: &str,
    current: [f64; 4],
    editor: &Editor,
) -> Option<[f64; 4]> {
    let &Editor { editable, text, .. } = editor;
    let draft_id = editor.draft_id("bezier-draft", name);
    // The points and the scale of the graph during a drag.
    let held = ui.data(|d| d.get_temp::<([f64; 4], (f64, f64))>(draft_id));
    let mut pts = held.map_or(current, |(pts, _)| pts);

    let mut commit: Option<[f64; 4]> = None;

    egui::Frame::group(ui.style()).show(ui, |ui| {
        let canvas_size = Vec2::new(240.0, 170.0);
        let (rect, canvas_resp) = ui.allocate_exact_size(canvas_size, Sense::hover());
        let canvas_label = text.with("curves-graph-name", &[("name", name)]);
        canvas_resp.widget_info(|| {
            egui::WidgetInfo::labeled(egui::Role::Image, ui.is_enabled(), &canvas_label)
        });

        let inner = rect.shrink2(Vec2::new(18.0, 18.0));
        // Keep enough vertical headroom for overshoot handles. The scale stays as it was when a
        // drag began: following the dragged point would move it again under a still pointer.
        let (y_min, y_max) = held.map_or_else(
            || {
                (
                    (-0.5_f64).min(pts[1].min(pts[3]) - 0.15),
                    (1.5_f64).max(pts[1].max(pts[3]) + 0.15),
                )
            },
            |(_, scale)| scale,
        );

        let to_screen = |x: f64, y: f64| -> Pos2 {
            let nx = x.clamp(0.0, 1.0) as f32;
            let ny = ((y - y_min) / (y_max - y_min)) as f32;
            Pos2::new(
                inner.left() + nx * inner.width(),
                inner.bottom() - ny * inner.height(),
            )
        };
        let from_screen = |pos: Pos2| -> (f64, f64) {
            let nx = ((pos.x - inner.left()) / inner.width()).clamp(0.0, 1.0) as f64;
            // A handle stays in the graph. Further out is reached by dragging again or typing.
            let ny =
                ((inner.bottom() - pos.y.clamp(rect.top(), rect.bottom())) / inner.height()) as f64;
            let y = y_min + ny * (y_max - y_min);
            (curves::round3(nx), curves::round3(y))
        };

        let mut any_dragging = false;

        let handle_specs = [
            (0usize, 1usize, "curves-handle-1-name", "p1"),
            (2usize, 3usize, "curves-handle-2-name", "p2"),
        ];
        let mut handle_hovered = [false; 2];

        for (idx, &(xi, yi, label_key, salt)) in handle_specs.iter().enumerate() {
            let center = to_screen(pts[xi], pts[yi]);
            let hit = Rect::from_center_size(center, Vec2::splat(22.0));
            let sense = if editable {
                Sense::drag()
            } else {
                Sense::hover()
            };
            let resp = ui.interact(hit, ui.scope_id().with(salt), sense);
            let acc = text.with(label_key, &[("name", name)]);
            ui.ctx()
                .accesskit_node_builder(resp.id, |node| node.set_label(acc));
            handle_hovered[idx] = resp.hovered() || resp.dragged();

            if editable && resp.dragged() {
                any_dragging = true;
                if let Some(pos) = resp.interact_pointer_pos() {
                    let (nx, ny) = from_screen(pos);
                    pts[xi] = nx;
                    pts[yi] = ny;
                }
            }
        }

        commit = editor.settle(ui, draft_id, any_dragging, current, pts, (y_min, y_max));

        // Paint the canvas.
        if ui.is_rect_visible(rect) {
            let painter = ui.painter_at(rect);
            let visuals = ui.visuals();
            painter.rect(
                rect,
                6.0,
                visuals.extreme_bg_color,
                visuals.widgets.noninteractive.bg_stroke,
                egui::StrokeKind::Inside,
            );

            let p0 = to_screen(0.0, 0.0);
            let p3 = to_screen(1.0, 1.0);
            let unit_box = Rect::from_two_pos(to_screen(0.0, 1.0), to_screen(1.0, 0.0));
            let grid_stroke = Stroke::new(1.0, visuals.widgets.noninteractive.bg_stroke.color);
            painter.rect_stroke(unit_box, 0.0, grid_stroke, egui::StrokeKind::Inside);

            // Tangent lines from endpoints to handles.
            let p1 = to_screen(pts[0], pts[1]);
            let p2 = to_screen(pts[2], pts[3]);
            let tangent = Stroke::new(1.2, visuals.weak_text_color());
            painter.line_segment([p0, p1], tangent);
            painter.line_segment([p3, p2], tangent);

            // Curve path.
            let samples = Curve::Bezier(pts).sample(64);
            let curve_pts: Vec<Pos2> = samples.into_iter().map(|(x, y)| to_screen(x, y)).collect();
            painter.add(egui::Shape::line(
                curve_pts,
                Stroke::new(2.2, visuals.selection.bg_fill),
            ));

            // Fixed endpoints.
            painter.circle_filled(p0, 3.5, visuals.text_color());
            painter.circle_filled(p3, 3.5, visuals.text_color());

            // Draggable handles.
            for (idx, pos) in [p1, p2].into_iter().enumerate() {
                let fill = if handle_hovered[idx] {
                    visuals.selection.bg_fill
                } else {
                    visuals.widgets.active.bg_fill
                };
                painter.circle(pos, 6.5, fill, Stroke::new(1.5, Color32::WHITE));
            }
        }

        ui.add_space(4.0);
        // Exact numeric boxes for keyboard and precision edits.
        let mut typed = pts;
        let mut typed_changed = false;
        ui.add_enabled_ui(editable, |ui| {
            ui.horizontal_wrapped(|ui| {
                let fields = [
                    (
                        0usize,
                        text.get("curves-x1-prefix"),
                        0.0..=1.0,
                        "curves-x1-name",
                    ),
                    (
                        1usize,
                        text.get("curves-y1-prefix"),
                        f64::MIN..=f64::MAX,
                        "curves-y1-name",
                    ),
                    (
                        2usize,
                        text.get("curves-x2-prefix"),
                        0.0..=1.0,
                        "curves-x2-name",
                    ),
                    (
                        3usize,
                        text.get("curves-y2-prefix"),
                        f64::MIN..=f64::MAX,
                        "curves-y2-name",
                    ),
                ];
                for (i, prefix, range, acc_key) in fields {
                    let resp = number_box(ui, &mut typed[i], range, |number| {
                        number.speed(0.01).max_decimals(3).prefix(prefix)
                    });
                    let acc = text.with(acc_key, &[("name", name)]);
                    ui.ctx()
                        .accesskit_node_builder(resp.id, |node| node.set_label(acc));
                    if resp.changed() {
                        typed[i] = curves::round3(typed[i]);
                        typed_changed = true;
                    }
                }
            });
        });
        if typed_changed && typed != current {
            commit = Some(typed);
        }
    });

    commit
}

/// Live spring graph plus two sliders (stiffness and damping) bounded by the schema.
fn spring_editor_panel(
    ui: &mut egui::Ui,
    name: &str,
    current: Spring,
    stiffness_range: (f64, f64),
    damping_range: (f64, f64),
    editor: &Editor,
) -> Option<Spring> {
    let &Editor { editable, text, .. } = editor;
    let draft_id = editor.draft_id("spring-draft", name);
    let mut spring = ui
        .data(|d| d.get_temp::<(Spring, ())>(draft_id))
        .map_or(current, |(spring, ())| spring);

    let path = |key: &str| value::dotted(&["animation", "springs", name, key].map(str::to_owned));
    let mut commit: Option<Spring> = None;

    egui::Frame::group(ui.style()).show(ui, |ui| {
        let graph_label = text.with("curves-graph-name", &[("name", name)]);
        draw_curve_preview(
            ui,
            Some(Curve::Spring(spring)),
            Vec2::new(240.0, 130.0),
            &graph_label,
        );
        ui.add_space(6.0);

        let mut any_active = false;

        ui.add_enabled_ui(editable, |ui| {
            // Stiffness slider (logarithmic when range is wide, matching UI-001).
            let k_log = stiffness_range.1 - stiffness_range.0 >= 999.0;
            ui.horizontal(|ui| {
                let lbl =
                    config_path::name(ui, text.get("curves-spring-stiffness"), &path("stiffness"));
                let slider_resp = ui
                    .add(
                        egui::Slider::new(
                            &mut spring.stiffness,
                            stiffness_range.0..=stiffness_range.1,
                        )
                        .logarithmic(k_log)
                        .clamping(egui::SliderClamping::Edits)
                        .show_value(false)
                        .trailing_fill(true),
                    )
                    .labelled_by(lbl.id);
                let range = stiffness_range.0..=stiffness_range.1;
                let box_resp = number_box(ui, &mut spring.stiffness, range, |number| {
                    number.speed(1.0).max_decimals(3)
                })
                .labelled_by(lbl.id);
                for resp in [slider_resp, box_resp] {
                    if resp.changed() {
                        spring.stiffness = curves::round3(spring.stiffness);
                    }
                    if resp.dragged() || resp.has_focus() {
                        any_active = true;
                    }
                }
            });

            // Damping slider.
            ui.horizontal(|ui| {
                let lbl =
                    config_path::name(ui, text.get("curves-spring-damping"), &path("damping"));
                let slider_resp = ui
                    .add(
                        egui::Slider::new(&mut spring.damping, damping_range.0..=damping_range.1)
                            .clamping(egui::SliderClamping::Edits)
                            .show_value(false)
                            .trailing_fill(true),
                    )
                    .labelled_by(lbl.id);
                let range = damping_range.0..=damping_range.1;
                let box_resp = number_box(ui, &mut spring.damping, range, |number| {
                    number.speed(0.01).max_decimals(3)
                })
                .labelled_by(lbl.id);
                for resp in [slider_resp, box_resp] {
                    if resp.changed() {
                        spring.damping = curves::round3(spring.damping);
                    }
                    if resp.dragged() || resp.has_focus() {
                        any_active = true;
                    }
                }
            });
        });

        commit = editor.settle(ui, draft_id, any_active, current, spring, ());
    });

    commit
}

#[cfg(test)]
mod tests {
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{By, NodeT, Queryable};
    use umbriel_config_core::Value;
    use umbriel_config_core::curves;
    use umbriel_config_core::store::Store;
    use umbriel_config_core::umbriel::Umbriel;

    use super::*;
    use crate::app::tests::{managed_with, settle};

    fn open_animation(config: &str) -> (tempfile::TempDir, Store, Harness<'static, App>) {
        let temp = tempfile::tempdir().unwrap();
        let (store, mut ui) = managed_with(&temp, config, Umbriel::default(), false);
        ui.state_mut().section = "animation".into();
        ui.run();
        (temp, store, ui)
    }

    fn type_into(ui: &mut Harness<'static, App>, label: &str, text: &str) {
        let field = ui.get(By::new().label(label).role(Role::TextInput));
        field.click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text(text.into()));
        ui.run();
    }

    fn drag_widget(ui: &mut Harness<'static, App>, label: &str, delta: egui::Vec2) {
        let node = ui.get_by_label(label);
        let rect = node.rect();
        let start = rect.center();
        let end = start + delta;
        ui.event(egui::Event::PointerMoved(start));
        ui.event(egui::Event::PointerButton {
            pos: start,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();
        ui.event(egui::Event::PointerMoved(end));
        ui.run();
        ui.event(egui::Event::PointerButton {
            pos: end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_chosen_curve_is_drawn() {
        let (_temp, _store, mut ui) = open_animation("[animation]\ncurve = \"easeout\"\n");
        ui.state_mut().search = "animation.curve".into();
        ui.run();

        let graph = ui.get_by_label("Curve graph for Default curve");
        assert!(graph.rect().width() >= 50.0);
        assert!(graph.rect().height() >= 30.0);

        ui.get(By::new().label("Default curve").role(Role::ComboBox))
            .click();
        ui.run();
        ui.get(By::new().label("Goes a little too far").role(Role::Button))
            .scroll_to_me();
        ui.run();
        ui.get(By::new().label("Goes a little too far").role(Role::Button))
            .click();
        ui.run();

        assert_eq!(
            value::get(
                &ui.state().loaded.owned,
                &["animation".into(), "curve".into()]
            )
            .and_then(Value::as_str),
            Some("overshoot")
        );
        // Graph remains visible after switching curves.
        ui.get_by_label("Curve graph for Default curve");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_custom_bezier_created_by_dragging_two_handles_and_saved() {
        let temp = tempfile::tempdir().unwrap();
        let (store, mut ui) = managed_with(
            &temp,
            "[animation]\ncurve = \"easeout\"\n",
            Umbriel::default(),
            true,
        );
        ui.state_mut().search = "animation.beziers".into();
        ui.run();

        assert!(ui.query_by_label("No custom curves yet.").is_some());
        ui.get_by_label("Add curve").click();
        ui.run();
        type_into(&mut ui, "Name", "silk");
        ui.get_by_label("Add").click();
        ui.run();

        let initial = curves::owned_beziers(&ui.state().loaded.owned)
            .get("silk")
            .copied()
            .expect("new bezier");
        assert_eq!(initial, curves::DEFAULT_BEZIER);

        // Drag both handles to change the curve shape.
        drag_widget(
            &mut ui,
            "First control handle for silk",
            egui::vec2(30.0, -35.0),
        );
        drag_widget(
            &mut ui,
            "Second control handle for silk",
            egui::vec2(-25.0, 25.0),
        );

        let dragged = curves::owned_beziers(&ui.state().loaded.owned)
            .get("silk")
            .copied()
            .expect("updated bezier");
        assert_ne!(dragged[0], initial[0], "handle 1 x should move");
        assert_ne!(dragged[1], initial[1], "handle 1 y should move");
        assert_ne!(dragged[2], initial[2], "handle 2 x should move");
        assert_ne!(dragged[3], initial[3], "handle 2 y should move");
        assert!((0.0..=1.0).contains(&dragged[0]));
        assert!((0.0..=1.0).contains(&dragged[2]));

        // Newly created unsaved curve appears in the curve menu and does not get reverted by live
        // preview before Save.
        ui.state_mut().search = "animation.curve".into();
        ui.run();
        ui.get(By::new().label("Default curve").role(Role::ComboBox))
            .click();
        ui.run();
        ui.get(By::new().label("silk").role(Role::Button))
            .scroll_to_me();
        ui.run();
        ui.get(By::new().label("silk").role(Role::Button)).click();
        settle(&mut ui);
        assert_eq!(
            value::get(
                &ui.state().loaded.owned,
                &["animation".into(), "curve".into()]
            )
            .and_then(Value::as_str),
            Some("silk")
        );
        assert!(
            ui.state().message.is_empty(),
            "unexpected preview error: {}",
            ui.state().message
        );

        // Save persists the custom curve and passes `umbriel config validate`.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());

        let reloaded = store.load().unwrap();
        assert_eq!(
            curves::owned_beziers(&reloaded.owned).get("silk"),
            Some(&dragged)
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_custom_spring_created_with_two_sliders_and_saved() {
        let (_temp, store, mut ui) = open_animation("[animation]\ncurve = \"easeout\"\n");
        ui.state_mut().search = "animation.springs".into();
        ui.run();

        assert!(ui.query_by_label("No custom springs yet.").is_some());
        ui.get_by_label("Add spring").click();
        ui.run();
        type_into(&mut ui, "Name", "bouncer");
        ui.get_by_label("Add").click();
        ui.run();

        let initial = curves::owned_springs(&ui.state().loaded.owned)
            .get("bouncer")
            .copied()
            .expect("new spring");

        // Adjust both sliders (Stiffness and Damping).
        let stiffness_slider = ui.get(By::new().label("Stiffness").role(Role::Slider));
        let s_rect = stiffness_slider.rect();
        ui.event(egui::Event::PointerMoved(s_rect.center()));
        ui.event(egui::Event::PointerButton {
            pos: s_rect.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();
        let s_end = egui::pos2(s_rect.right() - 10.0, s_rect.center().y);
        ui.event(egui::Event::PointerMoved(s_end));
        ui.run();
        ui.event(egui::Event::PointerButton {
            pos: s_end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();

        let damping_slider = ui.get(By::new().label("Damping").role(Role::Slider));
        let d_rect = damping_slider.rect();
        ui.event(egui::Event::PointerMoved(d_rect.center()));
        ui.event(egui::Event::PointerButton {
            pos: d_rect.center(),
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();
        let d_end = egui::pos2(d_rect.left() + 15.0, d_rect.center().y);
        ui.event(egui::Event::PointerMoved(d_end));
        ui.run();
        ui.event(egui::Event::PointerButton {
            pos: d_end,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();

        let updated = curves::owned_springs(&ui.state().loaded.owned)
            .get("bouncer")
            .copied()
            .expect("updated spring");
        assert_ne!(updated.stiffness, initial.stiffness);
        assert_ne!(updated.damping, initial.damping);

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());

        let reloaded = store.load().unwrap();
        assert_eq!(
            curves::owned_springs(&reloaded.owned).get("bouncer"),
            Some(&updated)
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_curve_in_use_warns_before_removal_and_resets_on_confirm() {
        let config = "\
[animation]
curve = \"silk\"

[animation.beziers]
silk = [0.25, 0.1, 0.25, 1.0]
spare = [0.4, 0.0, 0.2, 1.0]
";
        let (_temp, store, mut ui) = open_animation(config);
        ui.state_mut().search = "animation.beziers".into();
        ui.run();

        // Duplicate name is refused.
        ui.get_by_label("Add curve").click();
        ui.run();
        type_into(&mut ui, "Name", "silk");
        assert!(
            ui.query_by_label("A curve or spring with that name already exists.")
                .is_some()
        );
        assert!(ui.get_by_label("Add").accesskit_node().is_disabled());
        ui.get_by_label("Cancel").click();
        ui.run();

        // Unused curve is removed immediately without a warning.
        ui.get_by_label("Remove curve “spare”").click();
        ui.run();
        assert!(!curves::owned_beziers(&ui.state().loaded.owned).contains_key("spare"));
        assert!(ui.query_by_label("Remove curve?").is_none());

        // In-use curve opens a warning dialog; Cancel keeps it intact.
        ui.get_by_label("Remove curve “silk”").click();
        ui.run();
        assert!(ui.query_by_label("Remove curve?").is_some());
        assert!(
            ui.query_by_label("“silk” is currently used by Default curve.")
                .is_some()
        );
        assert!(curves::owned_beziers(&ui.state().loaded.owned).contains_key("silk"));

        ui.get_by_label("Cancel").click();
        ui.run();
        assert!(ui.query_by_label("Remove curve?").is_none());
        assert!(curves::owned_beziers(&ui.state().loaded.owned).contains_key("silk"));

        // Confirming removes the curve and resets the setting that used it so Save succeeds.
        ui.get_by_label("Remove curve “silk”").click();
        ui.run();
        ui.get_by_label("Remove anyway").click();
        ui.run();
        assert!(!curves::owned_beziers(&ui.state().loaded.owned).contains_key("silk"));
        assert!(
            value::get(
                &ui.state().loaded.owned,
                &["animation".into(), "curve".into()]
            )
            .is_none()
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());

        let reloaded = store.load().unwrap();
        assert!(curves::owned_beziers(&reloaded.owned).is_empty());
    }

    /// The heights of the drawn curve in the graph with this name, scaled so that 0 and 1 are
    /// where the curve starts and ends.
    fn drawn_heights(ui: &Harness<'static, App>, label: &str) -> Vec<f32> {
        let graph = ui.get_by_label(label).rect();
        let points = ui
            .output()
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                egui::Shape::Path(path)
                    if path.points.len() > 40
                        && path.points.iter().all(|p| graph.expand(1.0).contains(*p)) =>
                {
                    Some(path.points.clone())
                }
                _ => None,
            })
            .expect("a drawn curve");
        let (start, end) = (points[0].y, points[points.len() - 1].y);
        points
            .iter()
            .map(|p| (p.y - start) / (end - start))
            .collect()
    }

    fn highest(heights: &[f32]) -> f32 {
        heights.iter().copied().fold(f32::MIN, f32::max)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_graph_has_the_shape_of_the_chosen_curve() {
        let peak = |config: &str| {
            let (_temp, _store, mut ui) = open_animation(config);
            ui.state_mut().search = "animation.curve".into();
            ui.run();
            highest(&drawn_heights(&ui, "Curve graph for Default curve"))
        };
        let builtin = |name: &str| peak(&format!("[animation]\ncurve = \"{name}\"\n"));
        // How far a spring goes past its target follows from its damping alone.
        let past = |damping: f32| {
            1.0 + (-std::f32::consts::PI * damping / (1.0 - damping * damping).sqrt()).exp()
        };
        assert!((builtin("easeout") - 1.0).abs() < 0.005);
        assert!((builtin("bouncy") - past(0.5)).abs() < 0.02);
        assert!((builtin("defaultspring") - past(0.75)).abs() < 0.01);
        assert!((builtin("overshoot") - 1.1).abs() < 0.01);
        // The reference is written in another case than the spring.
        let custom = "[animation]\ncurve = \"Silk\"\n\
                      [animation.springs.silk]\nstiffness = 300.0\ndamping = 0.3\n";
        assert!((peak(custom) - past(0.3)).abs() < 0.02);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_curve_in_use_under_another_case_warns_before_removal() {
        let config = "[animation]\ncurve = \"Silk\"\n\
                      [animation.beziers]\nsilk = [0.25, 0.1, 0.25, 1.0]\n";
        let (_temp, store, mut ui) = open_animation(config);
        ui.state_mut().search = "animation.beziers".into();
        ui.run();

        ui.get_by_label("Add curve").click();
        ui.run();
        type_into(&mut ui, "Name", "SILK");
        assert!(ui.get_by_label("Add").accesskit_node().is_disabled());
        ui.get_by_label("Cancel").click();
        ui.run();

        ui.get_by_label("Remove curve “silk”").click();
        ui.run();
        assert!(ui.query_by_label("Remove curve?").is_some());
        assert!(curves::owned_beziers(&ui.state().loaded.owned).contains_key("silk"));
        ui.get_by_label("Remove anyway").click();
        ui.run();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());
        assert!(store.load().unwrap().owned.get("animation").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_unsaved_curve_chosen_in_another_case_is_not_previewed() {
        let temp = tempfile::tempdir().unwrap();
        let config = "[animation]\ncurve = \"easeout\"\n";
        let (_store, mut ui) = managed_with(&temp, config, Umbriel::default(), true);
        curves::set_bezier(
            &mut ui.state_mut().loaded.owned,
            "silk",
            curves::DEFAULT_BEZIER,
        );
        let path = ["animation".to_owned(), "curve".to_owned()];
        let opt = ui.state().schema.option("animation.curve").unwrap().clone();
        let ctx = ui.ctx.clone();
        ui.state_mut().apply(&ctx, &opt, &path, Some("Silk".into()));
        // A preview would be on its way now, and be refused.
        assert!(!ui.state().confirmed.contains_key(path.as_slice()));
        settle(&mut ui);
        let chosen = value::get(&ui.state().loaded.owned, &path).and_then(Value::as_str);
        assert_eq!(chosen, Some("Silk"));
        assert!(ui.state().message.is_empty(), "{}", ui.state().message);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_dragged_handle_stays_under_a_still_pointer() {
        let config = "[animation.beziers]\nsilk = [0.25, 0.1, 0.25, 1.0]\n";
        for (label, y, direction) in [
            ("Second control handle for silk", 3, -1.0),
            ("First control handle for silk", 1, 1.0),
        ] {
            let (_temp, _store, mut ui) = open_animation(config);
            ui.state_mut().search = "animation.beziers".into();
            ui.run();
            ui.get_by_label("Edit curve “silk”").click();
            ui.run();

            let start = ui.get_by_label(label).rect().center();
            let button = |pos, pressed| egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            };
            // Past the headroom the graph starts with, where the scale used to follow the handle.
            let target = start + egui::vec2(0.0, direction * 45.0);
            ui.event(egui::Event::PointerMoved(start));
            ui.event(button(start, true));
            ui.step();
            ui.event(egui::Event::PointerMoved(target));
            ui.step();
            ui.step();
            let place = ui.get_by_label(label).rect().center();
            assert!((place.y - target.y).abs() < 1.0, "{place:?} {target:?}");
            for i in 0..20 {
                let nudge = egui::vec2(0.5 * (i % 2) as f32, 0.0);
                ui.event(egui::Event::PointerMoved(target + nudge));
                ui.step();
            }
            let place = ui.get_by_label(label).rect().center();
            assert!((place.y - target.y).abs() < 1.0, "{place:?} {target:?}");
            ui.event(button(target, false));
            ui.run();

            let points = curves::owned_beziers(&ui.state().loaded.owned)["silk"];
            // 134 points of height show two units.
            let start_y = [0.25, 0.1, 0.25, 1.0][y];
            let expected = start_y - f64::from(direction) * 45.0 * 2.0 / 134.0;
            assert!((points[y] - expected).abs() < 0.02, "{points:?} {expected}");
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_opening_an_editor_changes_nothing() {
        let config = "[animation.beziers]\nsilk = [0.25, 7.0, 0.25, -100.0]\n\
                      [animation.springs.snap]\nstiffness = 1234.5678\ndamping = 0.12345\n";
        let (_temp, _store, mut ui) = open_animation(config);
        for (path, name) in [
            ("animation.beziers", "Edit curve “silk”"),
            ("animation.springs", "Edit curve “snap”"),
        ] {
            ui.state_mut().search = path.into();
            ui.run();
            ui.get_by_label(name).click();
            ui.run();
            assert!(!ui.state().dirty(), "{path}");
        }
        // Springs outside Umbriel's limits only come from files it already complains about.
        let owned = &mut ui.state_mut().loaded.owned;
        let odd = Spring {
            stiffness: 20000.0,
            damping: 9.0,
        };
        curves::set_spring(owned, "snap", odd);
        ui.run();
        assert_eq!(curves::owned_springs(&ui.state().loaded.owned)["snap"], odd);
    }

    const SNAP: &str = "[animation.springs.snap]\nstiffness = 300.0\ndamping = 0.8\n";

    /// A click as a person makes it: pressing and releasing are in separate frames.
    fn slow_click(ui: &mut Harness<'static, App>, label: &str) {
        let pos = ui.get_by_label(label).rect().center();
        ui.event(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            ui.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            ui.step();
        }
        ui.run();
    }

    fn open_snap_editor(config: &str) -> (tempfile::TempDir, Store, Harness<'static, App>) {
        let (temp, store, mut ui) = open_animation(config);
        ui.state_mut().search = "animation.springs".into();
        ui.run();
        slow_click(&mut ui, "Edit curve “snap”");
        (temp, store, ui)
    }

    fn type_damping(ui: &mut Harness<'static, App>, damping: &str) {
        let pos = ui
            .get(By::new().label("Damping").role(Role::SpinButton))
            .rect()
            .center();
        ui.event(egui::Event::PointerMoved(pos));
        for pressed in [true, false] {
            ui.event(egui::Event::PointerButton {
                pos,
                button: egui::PointerButton::Primary,
                pressed,
                modifiers: egui::Modifiers::NONE,
            });
            ui.step();
        }
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text(damping.into()));
        ui.run();
        assert!(ui.state().unfinished.get(), "the edit is in progress");
    }

    fn snap_damping(ui: &Harness<'static, App>) -> f64 {
        curves::owned_springs(&ui.state().loaded.owned)["snap"].damping
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_spring_edit_is_kept_when_the_next_click_moves_or_hides_the_editor() {
        for next in ["Add spring", "Hide curve “snap”"] {
            let (_temp, _store, mut ui) = open_snap_editor(SNAP);
            type_damping(&mut ui, "1.05");
            slow_click(&mut ui, next);
            assert_eq!(snap_damping(&ui), 1.05, "{next}");
            assert!(ui.state().dirty(), "{next}");
        }

        // The same for a slider moved with the keyboard.
        let (_temp, _store, mut ui) = open_snap_editor(SNAP);
        ui.get(By::new().label("Damping").role(Role::Slider))
            .focus();
        ui.run();
        ui.key_press(egui::Key::ArrowRight);
        ui.run();
        slow_click(&mut ui, "Add spring");
        assert!(snap_damping(&ui) > 0.8);
        assert!(ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_discarded_spring_edit_does_not_return() {
        let (_temp, _store, mut ui) = open_snap_editor(SNAP);
        // Something else to discard, which is what enables the button.
        curves::set_bezier(
            &mut ui.state_mut().loaded.owned,
            "silk",
            curves::DEFAULT_BEZIER,
        );
        ui.run();
        type_damping(&mut ui, "1.05");
        slow_click(&mut ui, "Discard");
        assert!(!ui.state().dirty());

        slow_click(&mut ui, "Edit curve “snap”");
        let shown = ui.get(By::new().label("Damping").role(Role::SpinButton));
        assert_eq!(shown.accesskit_node().numeric_value(), Some(0.8));
        ui.state_mut().search.clear();
        ui.run();
        slow_click(&mut ui, "Colors");
        assert_eq!(snap_damping(&ui), 0.8);
        assert!(!ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look02_dragged_curve_is_dropped_by_discard_and_kept_by_leaving() {
        let config = "[animation.beziers]\nsilk = [0.25, 0.1, 0.25, 1.0]\n";
        for discard in [true, false] {
            let (_temp, _store, mut ui) = open_animation(config);
            ui.state_mut().search = "animation.beziers".into();
            ui.run();
            slow_click(&mut ui, "Edit curve “silk”");
            let start = ui
                .get_by_label("First control handle for silk")
                .rect()
                .center();
            ui.event(egui::Event::PointerMoved(start));
            ui.event(egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            });
            ui.step();
            ui.event(egui::Event::PointerMoved(start + egui::vec2(30.0, -35.0)));
            ui.step();
            assert!(ui.state().unfinished.get());

            // The pointer is still down, as when the keyboard is used during a drag.
            if discard {
                let ctx = ui.ctx.clone();
                ui.state_mut().discard(&ctx);
                ui.step();
                ui.get_by_label("Edit curve “silk”").click_accesskit();
            } else {
                ui.get_by_label("Hide curve “silk”").click_accesskit();
            }
            ui.step();
            ui.step();
            let points = curves::owned_beziers(&ui.state().loaded.owned)["silk"];
            assert_eq!(points == [0.25, 0.1, 0.25, 1.0], discard, "{points:?}");
        }
    }
}
