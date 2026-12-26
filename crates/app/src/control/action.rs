//! The action picker (UI-004): what a shortcut or a screen corner does.

use eframe::egui::text::LayoutJob;
use eframe::egui::{self, FontSelection, RichText};
use umbriel_config_core::action::{Action, Call, Part, Slot};

use super::{Field, Known};
use crate::text::Text;

const WIDTH: f32 = 280.0;

/// A choice that is not in the configuration, because something is missing or being written.
#[derive(Clone)]
pub struct Pending {
    /// The action text it is meant to replace. When that changes, the choice is outdated.
    base: String,
    /// `None` while the user writes the text of an action.
    call: Option<Call>,
}

enum Picked {
    Action(Action),
    Text,
}

/// An action in a few words, for lists.
pub struct Summary {
    pub name: String,
    /// Its arguments. Empty when it has none.
    pub details: String,
    /// Umbriel's name of its group. `None` for an action that cannot be read.
    pub group: Option<String>,
}

pub fn summary(text: &Text, known: &Known, current: &str) -> Summary {
    let on_one_line = |text: &str| text.split_whitespace().collect::<Vec<_>>().join(" ");
    let Some(call) = Call::parse(current, &known.actions) else {
        return Summary {
            name: text.get("action-custom"),
            details: on_one_line(current),
            group: None,
        };
    };
    let mut details = Vec::new();
    for (part, values) in call.parts().iter().zip(&call.values) {
        details.extend(values.iter().filter(|value| !value.is_empty()).map(
            |value| match &part.slot {
                Slot::Word(_) if !part.optional => text.named("form", form_id(&call, call.form)),
                Slot::Word(_) => text.named("argument", &part.id),
                Slot::Choice(_) | Slot::Several(_) => text.named("choice", value),
                Slot::Number { .. } => {
                    let (scale, unit) = unit(text, &part.id);
                    format!("{}{unit}", shown_number(value, scale))
                }
                Slot::Command => on_one_line(value),
                Slot::Text => match (role(&call.action.name, &part.id), value.as_str()) {
                    ("submap", "reset") => text.get("submap-reset"),
                    ("effect", "off") => text.get("effect-off"),
                    _ => value.clone(),
                },
            },
        ));
    }
    Summary {
        name: text.action(&call.action).0,
        details: text.list(&details),
        group: Some(call.action.group),
    }
}

/// How a number is shown: what to multiply it by, and its unit.
fn unit(text: &Text, id: &str) -> (f64, String) {
    let (scale, unit) = match id {
        "delta" | "fraction" => (100.0, Some("percent")),
        "nits" => (1.0, Some("nits")),
        "x" | "y" | "delta-x" | "delta-y" => (1.0, Some("pixels")),
        _ => (1.0, None),
    };
    (
        scale,
        unit.map_or_else(String::new, |unit| text.named("unit", unit)),
    )
}

fn shown_number(value: &str, scale: f64) -> f64 {
    (value.parse::<f64>().unwrap_or_default() * scale * 10.0).round() / 10.0
}

impl Field<'_> {
    pub fn action(&self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let id = pending_id(self.key);
        let pending = ui
            .data(|d| d.get_temp::<Pending>(id))
            .filter(|pending| pending.base == current);
        let waiting = pending.is_some();
        let mut call = pending.map_or_else(
            || Call::parse(current, &self.known.actions),
            |pending| pending.call,
        );
        let (mut changed, mut cancelled, mut result) = (false, false, None);
        ui.vertical(|ui| {
            // Help wraps here, so that the Reset button beside it stays in the window.
            ui.set_max_width(WIDTH.min(ui.available_width()));
            let is = |call: &Option<Call>, action: &Action| {
                call.as_ref().is_some_and(|c| c.action.name == action.name)
            };
            match self.pick(ui, call.as_ref()) {
                // Picking what is already chosen keeps its arguments.
                Some(Picked::Action(action)) if is(&call, &action) => {}
                Some(Picked::Action(action)) => {
                    let used = Call::parse(current, &self.known.actions);
                    // So does going back to the action in use from a choice that is not used yet.
                    cancelled = is(&used, &action);
                    changed = !cancelled;
                    call = if cancelled {
                        used
                    } else {
                        Some(Call::new(action))
                    };
                }
                Some(Picked::Text) => {
                    changed = true;
                    call = None;
                }
                None => {}
            }
            if let Some(call) = &mut call {
                // Once scratchpads are defined, Umbriel ignores an action that names none.
                if !self.known.scratchpads.is_empty() {
                    call.action.require("scratchpad");
                }
                changed |= self.arguments(ui, call);
                result = call.text().filter(|_| changed);
                // Also in the frame that completes it, or a click on the button below would be lost
                // because the button moves.
                if waiting || !call.is_complete() {
                    ui.weak(self.text.get("action-incomplete"));
                }
            } else {
                let label = self.argument_label(ui, &self.text.get("action-text"));
                let field = Field { label, ..*self };
                result = field
                    .line(ui, "text", current)
                    .map(|typed| typed.trim().to_owned())
                    .filter(|typed| !typed.is_empty());
            }
            if waiting {
                let name = self.text.get("cancel");
                let cancel = ui.small_button(&name);
                self.name_in_full(&cancel, &name);
                // Pressing it already takes the focus from a text field, which finishes the edit.
                let pressed = result.is_some() && cancel.is_pointer_button_down_on();
                cancelled |= cancel.clicked() || pressed;
            }
        });
        if cancelled {
            result = None;
        }
        if cancelled || result.is_some() || self.finish {
            ui.data_mut(|d| d.remove::<Pending>(id));
        } else if changed || waiting {
            let base = current.to_owned();
            ui.data_mut(|d| d.insert_temp(id, Pending { base, call }));
        }
        result.filter(|text| text != current)
    }

    /// The menu of all actions, with a search field.
    fn pick(&self, ui: &mut egui::Ui, call: Option<&Call>) -> Option<Picked> {
        let now = call.map(|call| call.action.name.as_str());
        let shown = call.map_or_else(
            || self.text.get("action-custom"),
            |call| self.text.action(&call.action).0,
        );
        let id = egui::Id::unique(("action search", self.key));
        let menu = egui::ComboBox::from_id_salt((self.key, "action"))
            .selected_text(shown)
            .width(WIDTH.min(ui.available_width()))
            // Room for the list, the search field and the last choice, so that only the list scrolls.
            .height(400.0)
            // The end of a name often tells it from others, so it must not be cut off.
            .wrap_mode(egui::TextWrapMode::Wrap)
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.set_width(340.0);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let query = ui.data(|d| d.get_temp::<String>(id));
                let opened = query.is_none();
                let mut query = query.unwrap_or_default();
                let name = self.text.get("action-search");
                let search = ui.add(
                    egui::TextEdit::singleline(&mut query)
                        .hint_text(name.clone())
                        .desired_width(f32::INFINITY),
                );
                ui.ctx()
                    .accesskit_node_builder(search.id, |node| node.set_label(name.clone()));
                self.name_in_full(&search, &name);
                if opened {
                    search.request_focus();
                }
                let picked = self.list(ui, &query, now);
                ui.data_mut(|d| d.insert_temp(id, query));
                ui.separator();
                let write = ui.selectable_label(call.is_none(), self.text.get("action-write"));
                let picked = picked.or(write.clicked().then_some(Picked::Text));
                if picked.is_some() {
                    ui.close();
                }
                picked
            });
        menu.response.labelled_by(self.label);
        if menu.inner.is_none() {
            ui.data_mut(|d| d.remove::<String>(id));
        }
        menu.inner.flatten()
    }

    fn list(&self, ui: &mut egui::Ui, query: &str, now: Option<&str>) -> Option<Picked> {
        let query = query.to_lowercase();
        let words: Vec<_> = query.split_whitespace().collect();
        let mut picked = None;
        let mut group = None;
        egui::ScrollArea::vertical()
            .max_height(300.0)
            .auto_shrink([false, true])
            .show(ui, |ui| {
                for action in self.known.actions.iter() {
                    let (name, description) = self.text.action(action);
                    let text = format!("{name} {description} {}", action.name).to_lowercase();
                    if !words.iter().all(|word| text.contains(word)) {
                        continue;
                    }
                    if group.replace(&action.group) != Some(&action.group) {
                        ui.label(RichText::new(self.text.action_group(&action.group)).strong());
                    }
                    let selected = now == Some(&action.name);
                    let row = row(ui, &name, &description);
                    let width = ui.available_width();
                    let button =
                        egui::Button::selectable(selected, row).min_size(egui::vec2(width, 0.0));
                    if ui.add(button).clicked() {
                        picked = Some(Picked::Action(action.clone()));
                    }
                }
                if group.is_none() {
                    ui.label(self.text.get("nothing-found"));
                }
            });
        picked
    }

    /// Controls for the arguments. Returns whether one was changed.
    fn arguments(&self, ui: &mut egui::Ui, call: &mut Call) -> bool {
        let mut changed = false;
        if call.action.forms.len() > 1 {
            let forms: Vec<_> = (0..call.action.forms.len())
                .map(|form| {
                    (
                        form.to_string(),
                        self.text.named("form", form_id(call, form)),
                    )
                })
                .collect();
            let now = call.form.to_string();
            let chosen = self.argument(ui, call, "form", |field, ui| field.menu(ui, &now, &forms));
            if let Some(form) = chosen.and_then(|form| form.parse().ok()) {
                call.choose_form(form);
                changed = true;
            }
        }
        for (i, part) in call.parts().to_vec().iter().enumerate() {
            let now = &call.values[i];
            let new = match &part.slot {
                // Belongs to the form, so there is nothing to decide.
                Slot::Word(_) if !part.optional => None,
                Slot::Word(word) => {
                    let mut on = !now.is_empty();
                    let name = self.text.named("argument", &part.id);
                    let part = ui.checkbox(&mut on, &name);
                    self.name_in_full(&part, &name);
                    part.changed()
                        .then(|| on.then(|| word.clone()).into_iter().collect())
                }
                Slot::Several(values) => self.argument(ui, call, &part.id, |field, ui| {
                    let new = field.pick_several(ui, now, values, true);
                    (new != *now).then_some(new)
                }),
                _ => {
                    let now = now.first().map_or("", String::as_str);
                    let role = role(&call.action.name, &part.id);
                    let new = self.argument(ui, call, role, |field, ui| {
                        field.single(ui, &call.action.name, part, now)
                    });
                    new.map(|value| {
                        let value = value.trim().to_owned();
                        (!value.is_empty()).then_some(value).into_iter().collect()
                    })
                }
            };
            if let Some(new) = new.filter(|new| *new != call.values[i]) {
                call.values[i] = new;
                changed = true;
            }
            let help = match (part.id.as_str(), part.optional) {
                ("window" | "window-id", true) => "window",
                (id, _) => id,
            };
            if let Some(help) = self.text.optional(&format!("argument-{help}-help")) {
                ui.weak(help);
            }
        }
        changed
    }

    /// The name of an argument, and below it the control, which carries that name.
    fn argument<T>(
        &self,
        ui: &mut egui::Ui,
        call: &Call,
        role: &str,
        add: impl FnOnce(&Field, &mut egui::Ui) -> Option<T>,
    ) -> Option<T> {
        let label = self.argument_label(ui, &self.text.named("argument", role));
        let key = format!("{} {} {} {role}", self.key, call.action.name, call.form);
        let field = Field {
            label,
            key: &key,
            ..*self
        };
        ui.horizontal(|ui| add(&field, ui)).inner
    }

    /// The visible name of a control, which carries it for screen readers.
    fn argument_label(&self, ui: &mut egui::Ui, name: &str) -> egui::Id {
        let label = ui.label(name);
        if let Some(setting) = self.full_name {
            let variables = [("setting", setting), ("control", name)];
            let spoken = self.text.with("control-name", &variables);
            // The name of a label is its value.
            ui.ctx()
                .accesskit_node_builder(label.id, |node| node.set_value(spoken));
        }
        label.id
    }

    fn single(&self, ui: &mut egui::Ui, action: &str, part: &Part, now: &str) -> Option<String> {
        match &part.slot {
            Slot::Choice(values) => {
                let values: Vec<_> = values
                    .iter()
                    .map(|v| (v.clone(), self.text.named("choice", v)))
                    .collect();
                self.menu(ui, now, &values)
            }
            Slot::Number { min, max, whole } => {
                self.amount(ui, &part.id, now, (*min, *max), *whole)
            }
            Slot::Text => {
                let mut values = self.candidates(action, &part.id);
                let omitted = match (action, part.id.as_str()) {
                    ("dpms-off" | "dpms-on", "output") => "output-all",
                    (_, id) => id,
                };
                let omitted = self.text.optional(&format!("omitted-{omitted}"));
                if let Some(omitted) = omitted.filter(|_| part.optional) {
                    values.insert(0, (String::new(), omitted));
                } else if values.is_empty() {
                    return self.line(ui, "", now);
                } else if now.is_empty() {
                    values.insert(0, (String::new(), self.text.get("action-choose")));
                }
                self.suggest_from(ui, now, values)
            }
            _ => self.line(ui, "", now),
        }
    }

    /// A slider unless the range is very wide, and a box for an exact number.
    fn amount(
        &self,
        ui: &mut egui::Ui,
        id: &str,
        now: &str,
        (min, max): (f64, f64),
        whole: bool,
    ) -> Option<String> {
        let (scale, unit) = unit(self.text, id);
        // As the box shows it, so that only entering the box changes nothing.
        let shown = shown_number(now, scale);
        let range = min * scale..=max * scale;
        let mut dragged = None;
        if max - min <= 1000.0 {
            dragged = self.draft(ui, "bar", shown, |ui, n| {
                let mut slider = egui::Slider::new(n, range.clone())
                    .show_value(false)
                    .trailing_fill(true);
                // Steps would also move a number that lies between them.
                if whole {
                    slider = slider.step_by(1.0);
                }
                ui.add(slider)
            });
        }
        let typed = self.draft(ui, "box", shown, |ui, n| {
            let decimals = if whole { 0 } else { 1 };
            let number = egui::DragValue::new(n).range(range).suffix(unit);
            ui.add(number.max_decimals(decimals))
        });
        let new = dragged.or(typed)?;
        Some(if whole {
            (new.round() as i64).to_string()
        } else {
            ((new / scale * 1000.0).round() / 1000.0).to_string()
        })
    }

    /// Known values for an argument that takes a name, with the words to show for them.
    fn candidates(&self, action: &str, id: &str) -> Vec<(String, String)> {
        let raw = |v: &String| (v.clone(), v.clone());
        let known = self.known;
        // `effect-border-set` takes effects made for borders.
        let kind = action.split('-').nth(1).unwrap_or_default();
        let of_kind = |effects: &[(String, String)]| -> Vec<_> {
            let fitting = effects.iter().filter(|(k, _)| k == kind);
            fitting.map(|(_, name)| raw(name)).collect()
        };
        match role(action, id) {
            "output" | "destination" => self.monitors(),
            "workspace" => known.workspaces.iter().map(raw).collect(),
            "scratchpad" => known.scratchpads.iter().map(raw).collect(),
            "submap" => [("reset".into(), self.text.get("submap-reset"))]
                .into_iter()
                .chain(known.submaps.iter().map(raw))
                .collect(),
            "effect" => [("off".into(), self.text.get("effect-off"))]
                .into_iter()
                .chain(of_kind(&known.effects))
                .collect(),
            "pool" => of_kind(&known.pools),
            _ => Vec::new(),
        }
    }
}

/// `<name>` means something else for each kind of action.
fn role<'a>(action: &str, id: &'a str) -> &'a str {
    match id {
        "name" if action == "submap" => "submap",
        "name" if action.starts_with("effect-") => "effect",
        "name" if action.contains("workspace") => "workspace",
        id => id,
    }
}

/// What sets a form apart: its first argument that not every form has.
fn form_id(call: &Call, form: usize) -> &str {
    let forms = &call.action.forms;
    let shared = |part: &&Part| forms.iter().all(|f| f.iter().any(|p| p.id == part.id));
    let own = forms[form].iter().find(|part| !shared(part));
    own.map_or("current", |part| part.id.as_str())
}

fn row(ui: &egui::Ui, name: &str, description: &str) -> LayoutJob {
    let mut job = LayoutJob::default();
    let add = |text: RichText, job: &mut LayoutJob| {
        text.append_to(job, ui.style(), FontSelection::Default, egui::Align::Center);
    };
    add(RichText::new(name), &mut job);
    if !description.is_empty() {
        add(
            RichText::new(format!("\n{description}")).small().weak(),
            &mut job,
        );
    }
    job
}

fn pending_id(key: &str) -> egui::Id {
    egui::Id::unique(("action", key))
}

/// Forgets the choice of one picker that was not used yet.
pub fn forget_pending_of(ctx: &egui::Context, key: &str) {
    ctx.data_mut(|d| d.remove::<Pending>(pending_id(key)));
}

/// Lets the choice of one picker that was not used yet follow its setting to a new name.
pub fn move_pending(ctx: &egui::Context, old: &str, new: &str) {
    ctx.data_mut(|d| {
        let pending = d.get_temp::<Pending>(pending_id(old));
        d.remove::<Pending>(pending_id(old));
        d.remove::<Pending>(pending_id(new));
        if let Some(pending) = pending {
            d.insert_temp(pending_id(new), pending);
        }
    });
}

/// Forgets all choices that were not used yet, also those of pickers that are not shown.
pub fn forget_pending(ctx: &egui::Context) {
    ctx.data_mut(|d| d.remove_by_type::<Pending>());
}

/// Every id in `actions.ftl` that these controls can ask for, besides those of actions.
#[cfg(test)]
pub fn text_ids(action: &Action) -> Vec<String> {
    let mut ids = Vec::new();
    let call = Call::new(action.clone());
    for (form, parts) in action.forms.iter().enumerate() {
        if action.forms.len() > 1 {
            ids.push(format!("form-{}", form_id(&call, form)));
        }
        for part in parts {
            if !matches!(part.slot, Slot::Word(_)) || part.optional {
                ids.push(format!("argument-{}", role(&action.name, &part.id)));
            }
            if let Slot::Choice(values) | Slot::Several(values) = &part.slot {
                ids.extend(values.iter().map(|v| format!("choice-{v}")));
            }
        }
    }
    ids
}
