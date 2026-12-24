use std::cell::Cell;
use std::collections::BTreeSet;
use std::rc::Rc;
use std::time::Duration;

use eframe::egui::{self, RichText};
use umbriel_config_core::action::Action;
use umbriel_config_core::layout;
use umbriel_config_core::merge::Loaded;
use umbriel_config_core::monitors::{Monitor, number, position};
use umbriel_config_core::schema::{Opt, Schema};
use umbriel_config_core::store::{Backup, Plan, Status, Store};
use umbriel_config_core::umbriel::{self, Umbriel};
use umbriel_config_core::{Error, Table, Value, value};

use crate::arrange;
use crate::control::{self, Field, Known};
use crate::sidebar;
use crate::text::Text;
use crate::trial::{Answer, Trial};

mod backups;
mod keybinds;

/// How long saved monitor changes wait to be kept.
const PATIENCE: Duration = Duration::from_secs(15);

pub struct App {
    umbriel: Umbriel,
    store: Store,
    schema: Schema,
    text: Text,
    sections: Vec<String>,
    status: Status,
    loaded: Loaded,
    /// The owned values as they are on disk.
    saved: Table,
    preview: bool,
    monitors: Vec<Monitor>,
    /// What shortcuts and screen corners can do.
    actions: Rc<Vec<Action>>,
    /// The one whose settings are shown, counted over connected and then absent ones.
    monitor: usize,
    previewed: BTreeSet<Vec<String>>,
    section: String,
    search: String,
    message: String,
    plan: Option<Plan>,
    /// The backup to restore, once the user confirms it.
    restoring: Option<Backup>,
    /// The user asked to close the window and has not been answered yet.
    closing: bool,
    /// Take open edits now, because their controls are about to go away.
    finish: bool,
    /// Whether a control holds an edit that is not in `loaded` yet.
    unfinished: Cell<bool>,
    /// Saved monitor changes the user has not decided to keep yet.
    trial: Option<Trial>,
    patience: Duration,
    keybinds: keybinds::State,
}

impl App {
    pub fn new(umbriel: Umbriel, store: Store, preview: bool, text: Text) -> Result<Self, String> {
        Self::open(umbriel, store, preview, text).map_err(|(text, error)| text.error(&error))
    }

    fn open(
        umbriel: Umbriel,
        store: Store,
        preview: bool,
        text: Text,
    ) -> Result<Self, (Text, Error)> {
        let read = || Ok((umbriel.schema()?, store.load()?, store.status()?));
        let (mut schema, loaded, status) = match read() {
            Ok(read) => read,
            Err(error) => return Err((text, error)),
        };
        let mut sections = schema.sections();
        Text::sort(&mut schema, &mut sections);
        let mut app = Self {
            sections,
            text,
            status,
            saved: loaded.owned.clone(),
            section: "appearance".into(),
            search: String::new(),
            message: String::new(),
            // Without a running compositor, only monitors in the configuration are shown.
            monitors: umbriel.monitors().unwrap_or_default(),
            // Without the list, actions can still be written as text.
            actions: Rc::new(umbriel.actions().unwrap_or_default()),
            monitor: 0,
            previewed: BTreeSet::new(),
            plan: None,
            restoring: None,
            closing: false,
            finish: false,
            unfinished: Cell::new(false),
            trial: None,
            patience: PATIENCE,
            keybinds: keybinds::State::default(),
            umbriel,
            store,
            schema,
            loaded,
            preview,
        };
        if preview {
            app.clear_leftover_previews();
        }
        Ok(app)
    }

    fn dirty(&self) -> bool {
        self.loaded.owned != self.saved
    }

    fn reload(&mut self) -> Result<(), Error> {
        self.status = self.store.status()?;
        self.loaded = self.store.load()?;
        self.saved = self.loaded.owned.clone();
        Ok(())
    }

    /// Ends previews recorded by an earlier run that did not exit cleanly.
    fn clear_leftover_previews(&mut self) {
        let stale = match self.store.previews() {
            Ok(stale) if stale.is_empty() => return,
            Ok(stale) => stale,
            Err(error) => {
                self.message = self.text.error(&error);
                return;
            }
        };
        for path in stale {
            if let Err(error) = self.umbriel.end_stale_preview(&path) {
                self.message = self.text.with(
                    "preview-end-failed",
                    &[("reason", &self.text.error(&error))],
                );
                self.previewed.insert(path);
            }
        }
        self.persist_previews();
    }

    fn persist_previews(&mut self) {
        if let Err(error) = self.store.save_previews(&self.previewed) {
            self.message = self.text.error(&error);
        }
    }

    fn end_previews(&mut self) {
        if self.previewed.is_empty() {
            return;
        }
        for path in std::mem::take(&mut self.previewed) {
            if let Err(error) = self.umbriel.end_preview(&path) {
                self.message = self.text.with(
                    "preview-end-failed",
                    &[("reason", &self.text.error(&error))],
                );
                if !umbriel::is_gone(&error) {
                    self.previewed.insert(path);
                }
            }
        }
        self.persist_previews();
    }

    fn apply(&mut self, opt: &Opt, path: &[String], new: Option<Value>) {
        let (path, new) = self.keep_sibling(path, new);
        self.message.clear();
        // A wrong resolution or a monitor turned off could leave the user without a picture.
        if self.preview
            && path[0] != "output"
            && let Some(shown) = new.clone().or_else(|| control::default(opt))
        {
            if let Err(error) = self.umbriel.preview(&path, &shown) {
                self.message = self.text.with(
                    "preview-refused",
                    &[
                        ("setting", &self.text.setting(&opt.path).0),
                        ("reason", &self.text.error(&error)),
                    ],
                );
                // If closing finished this edit, stay so that the reason can be read.
                self.closing = false;
                return;
            }
            self.track_preview(path.clone());
        }
        match new {
            Some(new) => value::set(&mut self.loaded.owned, &path, new),
            None => {
                value::unset(&mut self.loaded.owned, &path);
                if control::default(opt).is_none() {
                    self.withdraw_preview(&path);
                }
            }
        }
    }

    /// Ending the preview of a table also ends those of its parts, and Umbriel refuses to end one
    /// twice. So only the outermost of overlapping previews is remembered.
    fn track_preview(&mut self, path: Vec<String>) {
        if self.previewed.iter().any(|p| path.starts_with(p)) {
            return;
        }
        self.previewed.retain(|p| !p.starts_with(&path));
        self.previewed.insert(path);
        self.persist_previews();
    }

    /// After a reset without a known default there is nothing to preview instead. Ends the previews
    /// of the setting and its parts, and repeats that of a table it was one part of.
    fn withdraw_preview(&mut self, path: &[String]) {
        let affected: Vec<_> = self
            .previewed
            .iter()
            .filter(|p| p.starts_with(path) || path.starts_with(p))
            .cloned()
            .collect();
        if affected.is_empty() {
            return;
        }
        for path in affected {
            let result = self.umbriel.end_preview(&path).and_then(|()| {
                self.previewed.remove(&path);
                // Umbriel merges tables, so the removed part would survive in the old preview.
                if let Some(rest) = value::get(&self.loaded.owned, &path) {
                    self.umbriel.preview(&path, rest)?;
                    self.previewed.insert(path);
                }
                Ok(())
            });
            if let Err(error) = result {
                self.message = self.text.with(
                    "preview-end-failed",
                    &[("reason", &self.text.error(&error))],
                );
            }
        }
        self.persist_previews();
    }

    /// Scroll speed is one number or a table with one per direction. Setting one direction must
    /// not lose the number the other one was using.
    fn keep_sibling(&self, path: &[String], new: Option<Value>) -> (Vec<String>, Option<Value>) {
        if let [parent @ .., direction] = path
            && let Some(both) = value::get(&self.loaded.owned, parent).and_then(number)
            && let Some(new) = &new
        {
            let mut table = Table::new();
            for key in ["horizontal", "vertical"] {
                table.insert(key.into(), both.into());
            }
            table.insert(direction.clone(), new.clone());
            return (parent.to_vec(), Some(table.into()));
        }
        (path.to_vec(), new)
    }

    fn save(&mut self, ctx: &egui::Context) {
        let monitors_changed = self.loaded.owned.get("output") != self.saved.get("output");
        let result = self
            .store
            .save(
                &self.loaded.owned,
                &self.loaded.external,
                &self.sections,
                &self.umbriel,
            )
            .and_then(|saved| {
                // First of all, because the picture may be gone from now on.
                if monitors_changed {
                    let ctx = ctx.clone();
                    self.trial = Some(Trial::start(
                        self.store.clone(),
                        saved.previous,
                        self.patience,
                        move || ctx.request_repaint(),
                    ));
                }
                self.reload().map(|()| saved.warnings)
            });
        match result {
            Ok(warnings) => {
                self.message = self.text.get("saved");
                for warning in warnings {
                    self.message.push('\n');
                    self.message += &self.text.with("warning", &[("message", &warning.message)]);
                }
                self.end_previews();
            }
            Err(error) => {
                self.message = self
                    .text
                    .with("not-saved", &[("reason", &self.text.error(&error))]);
                if let Ok(status) = self.store.status() {
                    self.status = status;
                }
            }
        }
    }

    /// Asks whether to keep saved monitor changes. Escape and clicks beside the dialog are no
    /// answer, because without a picture they may be accidents.
    fn ask_to_keep(&mut self, ctx: &egui::Context) {
        let Some(trial) = &self.trial else {
            return;
        };
        let left = trial.left();
        let seconds = left.as_millis().div_ceil(1000).to_string();
        let answer = egui::Modal::new(egui::Id::unique("keeping"))
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.heading(self.text.get("keep-title"));
                ui.label(self.text.with("keep-countdown", &[("count", &seconds)]));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let keep = ui.button(self.text.get("keep-confirm")).clicked();
                    let undo = ui.button(self.text.get("keep-undo")).clicked();
                    // Undoing is the safe one, should both ever be pressed at once.
                    undo.then_some(Answer::Undo)
                        .or(keep.then_some(Answer::Keep))
                })
                .inner
            })
            .inner;
        if let Some(answer) = answer {
            self.finish_trial(answer);
        } else if !left.is_zero() {
            // When the next second starts. At the end, the trial itself wakes the window.
            let next = left.subsec_nanos().max(1_000_000);
            ctx.request_repaint_after(Duration::from_nanos(next.into()));
        }
    }

    /// Returns whether the changes were kept or undone, rather than stuck.
    fn finish_trial(&mut self, answer: Answer) -> bool {
        match self.trial.take() {
            Some(trial) => self.show_outcome(trial.finish(answer)),
            None => true,
        }
    }

    fn show_outcome(&mut self, outcome: Result<Answer, Error>) -> bool {
        let undone = match outcome {
            Ok(Answer::Keep) => return true,
            Ok(Answer::Undo) => self.reload(),
            Err(error) => Err(error),
        };
        // The window stays, so that the user sees what became of the changes.
        self.closing = false;
        match undone {
            Ok(()) => {
                self.message = self.text.get("keep-undone");
                // An edit that ended after the save is gone too.
                self.end_previews();
                true
            }
            Err(error) => {
                self.message = self
                    .text
                    .with("keep-undo-failed", &[("reason", &self.text.error(&error))]);
                if let Ok(status) = self.store.status() {
                    self.status = status;
                }
                false
            }
        }
    }

    fn discard(&mut self, ctx: &egui::Context) {
        control::action::forget_pending(ctx);
        self.keybinds.reset();
        self.loaded.owned = self.saved.clone();
        self.message.clear();
        self.end_previews();
    }

    fn take_over(&mut self, plan: &Plan) {
        self.end_previews();
        let result = self
            .store
            .take_over(plan)
            .and_then(|backup| self.reload().map(|()| backup));
        self.message = match result {
            Ok(Some(backup)) => self.text.with(
                "setup-done-backup",
                &[("folder", &backup.to_string_lossy())],
            ),
            Ok(None) => self.text.get("setup-done"),
            Err(error) => self
                .text
                .with("setup-failed", &[("reason", &self.text.error(&error))]),
        };
    }

    fn banner(&mut self, ui: &mut egui::Ui) {
        let (text, button) = match &self.status {
            Status::Managed => return,
            Status::Missing => (
                self.text.get("banner-missing"),
                self.text.get("banner-missing-button"),
            ),
            Status::Foreign => (
                self.text.get("banner-foreign"),
                self.text.get("banner-foreign-button"),
            ),
            Status::Drifted(files) => (
                self.text.with(
                    "banner-drifted",
                    &[
                        ("count", &files.len().to_string()),
                        ("files", &self.text.list(files)),
                    ],
                ),
                self.text.get("banner-drifted-button"),
            ),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(text);
            if ui.button(button).clicked() {
                match self.store.plan(&self.sections, &self.umbriel) {
                    Ok(plan) => self.plan = Some(plan),
                    Err(error) => self.message = self.text.error(&error),
                }
            }
        });
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.plan.take() else {
            return;
        };
        let mut choice = None;
        egui::Window::new(self.text.get("setup-title"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(self.text.with(
                    "setup-backup",
                    &[
                        ("folder", &self.store.config_dir.to_string_lossy()),
                        (
                            "backups",
                            &self.store.state_dir.join("backups").to_string_lossy(),
                        ),
                    ],
                ));
                ui.label(self.text.with(
                    "setup-replaced",
                    &[("root", layout::ROOT), ("sections", layout::SECTIONS)],
                ));
                for path in &plan.loaded.absorbed {
                    ui.monospace(path.display().to_string());
                }
                if !plan.loaded.external.is_empty() {
                    ui.label(self.text.get("setup-external"));
                    for external in &plan.loaded.external {
                        ui.monospace(external.path.display().to_string());
                    }
                }
                for path in &plan.loaded.missing {
                    ui.label(
                        self.text
                            .with("setup-missing", &[("file", &path.to_string_lossy())]),
                    );
                }
                if !plan.changes.is_empty() {
                    let names: Vec<_> = plan
                        .changes
                        .iter()
                        .map(|key| self.text.section(key).0)
                        .collect();
                    ui.label(
                        self.text
                            .with("setup-changes", &[("sections", &self.text.list(&names))]),
                    );
                }
                for warning in &plan.warnings {
                    ui.label(self.text.with("warning", &[("message", &warning.message)]));
                }
                ui.horizontal(|ui| {
                    if ui.button(self.text.get("setup-confirm")).clicked() {
                        choice = Some(true);
                    }
                    if ui.button(self.text.get("cancel")).clicked() {
                        choice = Some(false);
                    }
                });
            });
        match choice {
            Some(true) => self.take_over(&plan),
            Some(false) => {}
            None => self.plan = Some(plan),
        }
    }

    /// Closes the window if nothing would be lost, otherwise asks. Runs after the settings, which
    /// finish open edits while `closing` is set. Saved monitor changes must be kept first.
    fn close(&mut self, ctx: &egui::Context) {
        if self.trial.is_some() {
            return;
        }
        if self.closing && self.dirty() {
            self.ask_before_closing(ctx);
        }
        if self.closing && !self.dirty() && self.trial.is_none() {
            self.closing = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ask_before_closing(&mut self, ctx: &egui::Context) {
        let button = |ui: &mut egui::Ui, id| ui.button(self.text.get(id)).clicked();
        let dialog = egui::Modal::new(egui::Id::unique("closing")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(self.text.get("closing-title"));
            ui.label(self.text.get("closing-question"));
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let save = button(ui, "closing-save");
                let discard = button(ui, "closing-discard");
                (save, discard, button(ui, "closing-stay"))
            })
            .inner
        });
        let (save, discard, stay) = dialog.inner;
        if save {
            self.save(ctx);
            // After a failed save the window stays, with the reason in its top bar.
            self.closing = !self.dirty();
        } else if discard {
            self.discard(ctx);
        } else if stay || dialog.should_close() {
            self.closing = false;
        }
    }

    fn options(&mut self, ui: &mut egui::Ui) -> bool {
        let needle = self.search.trim().to_lowercase();
        let words: Vec<_> = needle.split_whitespace().collect();
        let shown: Vec<Opt> = self
            .schema
            .editable()
            .filter(|o| {
                if words.is_empty() {
                    return o.path.split('.').next() == Some(self.section.as_str());
                }
                let (name, description) = self.text.setting(&o.path);
                let text = format!("{name} {description} {}", o.path).to_lowercase();
                words.iter().all(|word| text.contains(word))
            })
            .cloned()
            .collect();
        if shown.is_empty() {
            ui.label(self.text.get("nothing-found"));
        }
        let known = Known::read(
            &self.loaded.effective,
            &self.loaded.owned,
            self.monitors.clone(),
            self.actions.clone(),
        );
        let mut keybinds_shown = false;
        for opt in shown {
            if opt.path == "output" {
                self.arrange(ui, &known);
            } else if opt.path == "keybinds" {
                keybinds_shown = true;
                self.keybinds(ui, &opt, &known);
            } else {
                self.row(ui, &opt, &opt.segments(), &known, None);
            }
        }
        keybinds_shown
    }

    fn arrange(&mut self, ui: &mut egui::Ui, known: &Known) {
        let editable = self.status == Status::Managed;
        let outputs = self.loaded.owned.get("output").and_then(Value::as_table);
        let section = |key: &String| outputs?.get(key)?.as_table();
        let keys: Vec<String> = known.monitors.iter().map(|m| m.key(outputs)).collect();
        // Configured, but not connected now.
        let absent: Vec<String> = outputs
            .into_iter()
            .flat_map(Table::keys)
            .filter(|key| !keys.contains(key))
            .cloned()
            .collect();
        // Monitors that are off take no space.
        let on: Vec<usize> = (0..keys.len())
            .filter(|i| {
                let enabled = section(&keys[*i]).and_then(|s| s.get("enabled"));
                enabled.and_then(Value::as_bool).unwrap_or(true)
            })
            .collect();
        let items: Vec<_> = on
            .iter()
            .map(|i| {
                let (monitor, section) = (&known.monitors[*i], section(&keys[*i]));
                let mode = section.and_then(|s| s.get("mode")).and_then(Value::as_str);
                arrange::Item {
                    name: control::monitor_name(monitor),
                    detail: monitor
                        .mode(mode)
                        .map(|mode| control::mode_name(&self.text, &mode))
                        .unwrap_or_default(),
                    area: monitor.area(section),
                }
            })
            .collect();

        ui.label(self.text.get("monitors-help"));
        self.monitor = self
            .monitor
            .min((keys.len() + absent.len()).saturating_sub(1));
        // Shown from the next frame on, after the settings of the current one took open edits.
        let mut next = self.monitor;
        if !items.is_empty() {
            let chosen = on
                .iter()
                .position(|i| *i == self.monitor)
                .unwrap_or(usize::MAX);
            let outcome = arrange::show(ui, &items, chosen, editable, self.finish);
            if outcome.held {
                self.unfinished.set(true);
            }
            if let Some(item) = outcome.selected {
                next = on[item];
            }
            if let Some((moved, area)) = outcome.moved {
                // Write every position, so that none is left for Umbriel to place by itself.
                for (item, i) in on.iter().enumerate() {
                    let area = if item == moved {
                        area
                    } else {
                        items[item].area
                    };
                    let path = ["output", &keys[*i], "position"].map(str::to_owned);
                    value::set(&mut self.loaded.owned, &path, vec![area.x, area.y].into());
                }
            }
        }

        ui.horizontal_wrapped(|ui| {
            for (i, monitor) in known.monitors.iter().enumerate() {
                let mut name = control::monitor_name(monitor);
                if !on.contains(&i) {
                    name = self.text.with("monitor-off", &[("monitor", &name)]);
                }
                ui.selectable_value(&mut next, i, name);
            }
            for (i, key) in absent.iter().enumerate() {
                let name = self.text.with("monitor-absent", &[("monitor", key)]);
                ui.selectable_value(&mut next, keys.len() + i, name);
            }
        });
        ui.separator();
        self.finish |= next != self.monitor;

        let Some(key) = keys.iter().chain(&absent).nth(self.monitor).cloned() else {
            return;
        };
        // Turning off the last one would leave no picture at all.
        let only_one_on = on == [self.monitor];
        let settings: Vec<Opt> = self.schema.per_monitor().cloned().collect();
        for opt in settings {
            if only_one_on && opt.path.ends_with(".enabled") {
                continue;
            }
            let mut path = vec!["output".to_owned(), key.clone()];
            path.extend(opt.segments().into_iter().skip(2));
            self.row(ui, &opt, &path, known, known.monitors.get(self.monitor));
        }
        self.monitor = next;
    }

    fn row(
        &mut self,
        ui: &mut egui::Ui,
        opt: &Opt,
        path: &[String],
        known: &Known,
        monitor: Option<&Monitor>,
    ) {
        let key = value::dotted(path);
        let mut change = None;
        ui.horizontal(|ui| {
            let (name, description) = self.text.setting(&opt.path);
            // Leaves room for the widest control and its Reset button.
            let width = (ui.available_width() - 350.0).clamp(200.0, 520.0);
            let label = ui
                .vertical(|ui| {
                    ui.set_width(width);
                    ui.spacing_mut().item_spacing.y = 2.0;
                    let name = ui.label(RichText::new(name).strong().size(15.0));
                    if !description.is_empty() {
                        ui.label(description);
                    }
                    ui.label(RichText::new(&key).monospace().size(10.0).weak());
                    name.id
                })
                .inner;
            let field = Field {
                opt,
                key: &key,
                label,
                text: &self.text,
                known,
                monitor,
                finish: self.finish,
                unfinished: &self.unfinished,
            };
            change = self.value(ui, &field, path);
        });
        ui.separator();
        if let Some(new) = change {
            self.apply(opt, path, new);
        }
    }

    /// The control and Reset button. The outer `Option` tells whether the user changed something;
    /// the inner one is empty when the setting was reset.
    fn value(&self, ui: &mut egui::Ui, field: &Field, path: &[String]) -> Option<Option<Value>> {
        let is_position = field.opt.path == "output.<name>.position";
        if control::kind(field.opt).is_none() && !is_position {
            ui.weak(self.text.get("no-editor"));
            return None;
        }
        let own = value::get(&self.loaded.owned, path).cloned();
        // An external file may set what the app does not. Removed values are still in `effective`.
        let elsewhere = (value::get(&self.saved, path).is_none())
            .then(|| value::get(&self.loaded.effective, path).cloned())
            .flatten();
        let is_set = own.is_some();
        let from_elsewhere = !is_set && elsewhere.is_some();
        let current = own.or(elsewhere).or_else(|| control::default(field.opt));
        let mut change = None;
        ui.add_enabled_ui(self.status == Status::Managed, |ui| {
            ui.spacing_mut().slider_width = 150.0;
            if is_position {
                let shown = current.as_ref().and_then(position);
                change = self.position(ui, field, shown).map(Some);
            } else if let Some(current) = &current {
                change = field.show(ui, current).map(Some);
            } else {
                ui.weak(self.text.get("not-set"));
                if ui.button(self.text.get("set")).clicked() {
                    change = Some(Some(initial(field)));
                }
            }
            if is_set && ui.small_button(self.text.get("reset")).clicked() {
                change = Some(None);
            }
        });
        if from_elsewhere {
            ui.weak(self.text.get("set-elsewhere"));
        }
        change
    }

    /// Exact coordinates, for the keyboard and for fine adjustments.
    fn position(&self, ui: &mut egui::Ui, field: &Field, set: Option<(i64, i64)>) -> Option<Value> {
        let live = field.monitor.map(|m| (m.position.x, m.position.y));
        let (x, y) = set.or(live).unwrap_or_default();
        let mut result = None;
        for (part, prefix, now) in [
            ("x", self.text.get("position-x"), x),
            ("y", self.text.get("position-y"), y),
        ] {
            let new = field.draft(ui, part, now, |ui, n| {
                ui.add(
                    egui::DragValue::new(n)
                        .range(-100_000..=100_000)
                        .prefix(prefix),
                )
            });
            if let Some(new) = new {
                let place = if part == "x" {
                    vec![new, y]
                } else {
                    vec![x, new]
                };
                result = Some(place.into());
            }
        }
        result
    }
}

/// What the setting does now where that is known, so that "Set" changes nothing by itself.
fn initial(field: &Field) -> Value {
    if let Some(monitor) = field.monitor {
        match field.opt.path.rsplit('.').next() {
            Some("mode") if field.opt.format.as_deref() == Some("output_mode") => {
                if let Some(mode) = monitor.modes.iter().find(|m| m.current) {
                    return mode.to_string().into();
                }
            }
            Some("scale") => return monitor.scale.into(),
            Some("transform") => return monitor.transform.clone().into(),
            _ => {}
        }
    }
    control::initial(field.opt)
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.keybinds.is_recording() {
            return;
        }
        forward_clipboard_shortcuts(ctx, raw_input);
    }

    /// Unlike `ui`, this also runs while the window is hidden. The question then waits until the
    /// window is shown again.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        let close = ctx.input(|i| i.viewport().close_requested());
        let mut settled = true;
        if let Some(outcome) = self.trial.as_ref().and_then(Trial::expired) {
            self.trial = None;
            settled = self.show_outcome(outcome);
        } else if close {
            // Closing the window is not a decision to keep the changes.
            settled = self.finish_trial(Answer::Undo);
        }
        if close && (!settled || self.dirty() || self.unfinished.get()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // If undoing failed, stay so that the reason can be read.
            self.closing = settled;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.unfinished.set(false);
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search).hint_text(self.text.get("search")),
                );
                let dirty = self.dirty();
                if ui
                    .add_enabled(dirty, egui::Button::new(self.text.get("save")))
                    .clicked()
                {
                    self.save(ui.ctx());
                }
                if ui
                    .add_enabled(dirty, egui::Button::new(self.text.get("discard")))
                    .clicked()
                {
                    self.discard(ui.ctx());
                }
                if dirty {
                    ui.label(self.text.get("unsaved"));
                }
            });
            self.banner(ui);
            if !self.message.is_empty() {
                ui.label(RichText::new(&self.message).strong());
            }
            ui.add_space(4.0);
        });
        let mut chosen = None;
        egui::Panel::left("sections")
            .resizable(false)
            .exact_size((ui.available_width() / 3.0).min(270.0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let searching = !self.search.trim().is_empty();
                    let open = (!searching).then_some(self.section.as_str());
                    chosen = sidebar::show(ui, &self.text, &self.sections, open);
                    ui.separator();
                    let own = [sidebar::BACKUPS.to_owned()];
                    chosen = sidebar::show(ui, &self.text, &own, open).or(chosen.take());
                });
            });
        let finish = self.closing || chosen.is_some();
        self.finish = finish;
        let mut keybinds_shown = false;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    if self.section == sidebar::BACKUPS && self.search.trim().is_empty() {
                        self.backups(ui);
                    } else {
                        keybinds_shown = self.options(ui);
                    }
                });
        });
        if finish {
            // The edit was taken, so a pointer that is still down must not change it further.
            ui.ctx().stop_dragging();
        }
        if let Some(section) = chosen {
            self.section = section;
            self.search.clear();
        }
        if !keybinds_shown || finish {
            self.keybinds.reset();
        }
        self.confirm(&ui.ctx().clone());
        self.ask_to_restore(&ui.ctx().clone());
        self.ask_to_keep(&ui.ctx().clone());
        self.close(&ui.ctx().clone());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.finish_trial(Answer::Undo);
        self.end_previews();
    }
}

/// Restores platform clipboard shortcuts when `NativeOptions::clipboard_shortcuts` is off so text
/// fields keep Cut/Copy/Paste while the shortcut recorder receives raw `Ctrl+C/X/V` keys.
fn forward_clipboard_shortcuts(ctx: &egui::Context, raw_input: &mut egui::RawInput) {
    let mut requested_paste = false;
    raw_input.events.retain_mut(|event| {
        let egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = *event
        else {
            return true;
        };
        if key == egui::Key::Cut || (modifiers.command_only() && key == egui::Key::X) {
            *event = egui::Event::Cut;
            true
        } else if key == egui::Key::Copy || (modifiers.command_only() && key == egui::Key::C) {
            *event = egui::Event::Copy;
            true
        } else if key == egui::Key::Paste || (modifiers.command_only() && key == egui::Key::V) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            requested_paste = true;
            false
        } else {
            true
        }
    });
    if requested_paste {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod actions;
#[cfg(test)]
mod live;

/// Need Umbriel installed: `cargo test -- --ignored`. They never touch the user's folder, and
/// preview stays off so they never touch the running compositor.
#[cfg(test)]
mod tests {
    use std::fs;

    use egui_kittest::{
        Harness,
        kittest::{NodeT, Queryable},
    };

    use super::*;

    const ORIGINAL: &str = "# note\n[appearance]\nprefer_no_csd = false\n";

    fn harness(store: &Store) -> Harness<'static, App> {
        let store = store.clone();
        Harness::builder()
            .with_size([1000.0, 1400.0])
            .build_eframe(move |cc| {
                sidebar::install_icons(&cc.egui_ctx);
                App::new(Umbriel::default(), store, false, Text::new("en-US")).unwrap()
            })
    }

    fn setup() -> (tempfile::TempDir, Store) {
        let temp = tempfile::tempdir().unwrap();
        let store = Store {
            config_dir: temp.path().join("config"),
            state_dir: temp.path().join("state"),
        };
        fs::create_dir_all(&store.config_dir).unwrap();
        fs::write(store.root(), ORIGINAL).unwrap();
        (temp, store)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn set_up_edit_and_save() {
        let (_temp, store) = setup();
        let mut ui = harness(&store);
        ui.get_by_label("Back up and set up…").click();
        ui.run();
        ui.get_by_label("Back up and continue").click();
        ui.run();
        assert_eq!(store.status().unwrap(), Status::Managed);
        let backup = store.backups().unwrap().remove(0);
        assert_eq!(
            fs::read_to_string(backup.path.join("config.toml")).unwrap(),
            ORIGINAL
        );

        ui.get_by_label("Reset").click();
        ui.run();
        ui.get_by_label("Unsaved changes");
        ui.get_by_label("Save").click();
        ui.run();
        ui.get_by_label("Saved.");
        assert!(!store.load().unwrap().owned.contains_key("appearance"));
        assert_eq!(store.status().unwrap(), Status::Managed);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn settings_show_name_description_and_path() {
        let (_temp, store) = setup();
        let mut ui = harness(&store);
        assert!(ui.query_all_by_label("Border thickness").next().is_some());
        ui.get_by_label("Thickness of the line around each window.");
        ui.get_by_label("appearance.border_width");
        ui.get_by_label("Graphics cards");
        assert!(ui.query_by_label("drm").is_none());

        // Search finds plain words and config paths.
        ui.state_mut().search = "pointer theme".into();
        ui.run();
        ui.get_by_label("input.cursor.theme");
        ui.state_mut().search = "colors.accent_primary".into();
        ui.run();
        assert!(ui.query_all_by_label("Main accent color").next().is_some());
    }

    /// Runs every section in a language that marks translated text. Text without the mark was
    /// written in the code instead of the language files.
    #[test]
    #[ignore = "needs the umbriel binary"]
    fn no_text_is_hard_coded() {
        use crate::text::tests::{MARK, marked};

        let (_temp, store) = setup();
        let opened = store.clone();
        let mut ui = Harness::builder()
            .with_size([1000.0, 1400.0])
            .build_eframe(move |cc| {
                sidebar::install_icons(&cc.egui_ctx);
                App::new(Umbriel::default(), opened, false, marked()).unwrap()
            });
        let check = |ui: &Harness<'static, App>| {
            let schema = &ui.state().schema;
            for node in ui.root().children_recursive() {
                let node = node.accesskit_node();
                // Text the user typed or that comes from the configuration is not translated.
                if node.is_text_input() {
                    continue;
                }
                let Some(text) = node.label().filter(|t| t.chars().any(char::is_alphabetic)) else {
                    continue;
                };
                // Neither are the names of monitors.
                let monitors = &ui.state().monitors;
                if monitors.iter().any(|m| text == control::monitor_name(m)) {
                    continue;
                }
                let data =
                    schema.options.iter().any(|o| o.path == text) || text.starts_with(['/', '#']);
                assert!(data || text.contains(MARK), "not translated: {text}");
            }
        };
        check(&ui);
        ui.get_by_label(&format!("{MARK}Back up and set up…"))
            .click();
        ui.run();
        check(&ui);
        ui.get_by_label(&format!("{MARK}Back up and continue"))
            .click();
        ui.run();
        for section in ui.state().sections.clone() {
            ui.state_mut().section = section;
            ui.run();
            check(&ui);
        }
        // The list of actions, and the arguments of some.
        ui.state_mut().search = "hot_corners.top_left.action".into();
        for action in ["spawn foot", "workspace-set-layout toggle", "nonsense"] {
            let path = ["hot_corners", "top_left", "action"].map(str::to_owned);
            value::set(&mut ui.state_mut().loaded.owned, &path, action.into());
            ui.run();
            check(&ui);
        }
        ui.get_by_role(egui::accesskit::Role::ComboBox).click();
        ui.run();
        check(&ui);
        ui.key_press(egui::Key::Escape);
        ui.state_mut().search.clear();
        ui.state_mut().loaded.owned.clear();
        ui.state_mut().section = sidebar::BACKUPS.into();
        ui.run();
        check(&ui);
        ui.get_by_label_contains("Restore the backup from").click();
        ui.run();
        ui.get_by_label(&format!("{MARK}{RESTORE}"));
        check(&ui);
        ui.get_by_label(&format!("{MARK}Cancel")).click();
        ui.run();
        assert!(!close_window(&mut ui));
        ui.get_by_label(&format!("{MARK}{QUESTION}"));
        check(&ui);
        ui.get_by_label(&format!("{MARK}Stay")).click();
        ui.run();
        set_scale(&mut ui);
        ui.get_by_label(&format!("{MARK}Save")).click();
        ui.run();
        ui.get_by_label(&format!("{MARK}{KEEP}"));
        check(&ui);
    }

    pub(super) fn managed(config: &str) -> (tempfile::TempDir, Store, Harness<'static, App>) {
        let (temp, store) = setup();
        fs::write(store.root(), config).unwrap();
        let umbriel = Umbriel::default();
        let sections = umbriel.schema().unwrap().sections();
        store
            .take_over(&store.plan(&sections, &umbriel).unwrap())
            .unwrap();
        let mut ui = harness(&store);
        ui.state_mut().monitors = vec![monitor("DP-1", 0), monitor("DP-2", 1920)];
        (temp, store, ui)
    }

    fn monitor(name: &str, x: i64) -> Monitor {
        serde_json::from_value(serde_json::json!({
            "name": name, "config_name": format!("Acme {name}"), "scale": 1.0,
            "transform": "normal", "position": { "x": x, "y": 0 },
            "modes": [{ "width": 1920, "height": 1080, "refresh_mhz": 60000, "current": true }],
        }))
        .unwrap()
    }

    fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    fn drag(ui: &mut Harness<'static, App>, from: egui::Pos2, by: egui::Vec2) {
        hold(ui, from, by);
        ui.event(button(from + by, false));
        ui.run();
    }

    /// Drags without letting go.
    fn hold(ui: &mut Harness<'static, App>, from: egui::Pos2, by: egui::Vec2) {
        ui.event(egui::Event::PointerMoved(from));
        ui.event(button(from, true));
        ui.step();
        for part in 1..=4 {
            ui.event(egui::Event::PointerMoved(from + by * (part as f32 / 4.0)));
            ui.step();
        }
    }

    pub(super) fn owned(ui: &Harness<'static, App>, path: &[&str]) -> Option<Value> {
        let path: Vec<_> = path.iter().map(|key| (*key).to_owned()).collect();
        value::get(&ui.state().loaded.owned, &path).cloned()
    }

    /// Asks the window to close, as the compositor does, and follows what eframe would do.
    /// Returns whether the window closed.
    pub(super) fn close_window(ui: &mut Harness<'static, App>) -> bool {
        request_close(ui);
        closes(ui)
    }

    fn request_close(ui: &mut Harness<'static, App>) {
        let viewports = &mut ui.input_mut().viewports;
        let root = viewports.entry(egui::ViewportId::ROOT).or_default();
        root.events.push(egui::ViewportEvent::Close);
    }

    /// Whether the window closes once everything that was clicked or requested is handled.
    pub(super) fn closes(ui: &mut Harness<'static, App>) -> bool {
        for _ in 0..8 {
            let requested = ui.input().viewport().close_requested();
            ui.step();
            let commands = &ui.output().viewport_output[&egui::ViewportId::ROOT].commands;
            let sent = |command| commands.contains(&command);
            if requested && !sent(egui::ViewportCommand::CancelClose) {
                return true;
            }
            if sent(egui::ViewportCommand::Close) {
                request_close(ui);
            }
        }
        false
    }

    const QUESTION: &str = "You have unsaved changes";

    /// A managed configuration with the gap changed from 3 to 9, but not saved.
    fn changed() -> (tempfile::TempDir, Store, Harness<'static, App>) {
        let (temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        let path = ["layout", "gap"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &path, 9.into());
        ui.run();
        (temp, store, ui)
    }

    fn saved_gap(store: &Store) -> Value {
        store.load().unwrap().owned["layout"]["gap"].clone()
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_closing_without_changes_does_not_ask() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        assert!(close_window(&mut ui));
        assert!(ui.query_by_label(QUESTION).is_none());

        // Neither does a field that was only entered.
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::SpinButton).click();
        ui.run();
        assert!(close_window(&mut ui));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_closing_before_setup_does_not_ask() {
        let (_temp, store) = setup();
        assert!(close_window(&mut harness(&store)));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_closing_with_changes_asks_and_save_keeps_them() {
        let (_temp, store, mut ui) = changed();
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        // Asking to close again is no answer.
        assert!(!close_window(&mut ui));
        assert_eq!(saved_gap(&store), 3.into());

        ui.get_by_label("Save and close").click();
        assert!(closes(&mut ui));
        assert_eq!(saved_gap(&store), 9.into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_discard_closes_without_saving() {
        let (_temp, store, mut ui) = changed();
        assert!(!close_window(&mut ui));
        ui.get_by_label("Discard and close").click();
        assert!(closes(&mut ui));
        assert_eq!(saved_gap(&store), 3.into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_stay_keeps_the_window_and_the_changes() {
        let (_temp, store, mut ui) = changed();
        for escape in [false, true] {
            assert!(!close_window(&mut ui));
            if escape {
                ui.key_press(egui::Key::Escape);
            } else {
                ui.get_by_label("Stay").click();
            }
            assert!(!closes(&mut ui));
            assert!(ui.query_by_label(QUESTION).is_none());
            assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
            assert_eq!(saved_gap(&store), 3.into());
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_failed_save_keeps_the_window_open_with_the_reason() {
        let (_temp, store, mut ui) = changed();
        let edited = store.config_dir.join("sections/layout.toml");
        fs::write(&edited, "[layout]\ngap = 5\n").unwrap();
        assert!(!close_window(&mut ui));
        ui.get_by_label("Save and close").click();
        assert!(!closes(&mut ui));
        assert!(ui.query_by_label(QUESTION).is_none());
        ui.get_by_label("Not saved. Changed outside the app: sections/layout.toml");
        ui.get_by_label("Unsaved changes");
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
        assert_eq!(saved_gap(&store), 5.into());

        // The next attempt asks again.
        assert!(!close_window(&mut ui));
        ui.get_by_label("Discard and close").click();
        assert!(closes(&mut ui));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_an_edit_in_progress_counts_as_a_change() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::SpinButton).click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("9".into()));
        ui.run();
        assert!(!ui.state().dirty());
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        ui.get_by_label("Save and close").click();
        assert!(closes(&mut ui));
        assert_eq!(saved_gap(&store), 9.into());
    }

    /// The new section replaces the rows in the same frame in which the click ends.
    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_an_edit_left_for_another_section_is_not_lost() {
        let (_temp, _store, mut ui) = managed("[appearance]\nborder_width = 3\n");
        ui.get_all_by_role(egui::accesskit::Role::SpinButton)
            .next()
            .unwrap()
            .click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("1".into()));
        ui.run();
        ui.get_by_label("Graphics cards").click();
        ui.run();
        assert_eq!(ui.state().section, "drm");
        assert!(ui.state().dirty());
        assert!(!close_window(&mut ui));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_an_edit_left_for_another_monitor_is_not_lost() {
        // Chosen by its name below the picture, or by dragging it in the picture.
        for by_name in [true, false] {
            let (_temp, _store, mut ui) = managed("[output.DP-1]\nposition = [0, 0]\n");
            ui.state_mut().section = "output".into();
            ui.run();
            let x = ui
                .get_all_by_role(egui::accesskit::Role::SpinButton)
                .find(|n| n.value().is_some_and(|v| v.starts_with("X ")))
                .unwrap();
            x.click();
            ui.run();
            ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            ui.event(egui::Event::Text("40".into()));
            ui.run();
            assert!(!ui.state().dirty());
            let mut places: Vec<_> = ui.get_all_by_label("DP-2").collect();
            places.sort_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
            if by_name {
                places.last().unwrap().click();
                ui.run();
            } else {
                let start = places[0].rect().center();
                drag(&mut ui, start, egui::vec2(12.0, 0.0));
            }
            assert_eq!(ui.state().monitor, 1);
            let position = owned(&ui, &["output", "DP-1", "position"]);
            assert_eq!(position, Some(vec![40_i64, 0].into()));
            assert!(!close_window(&mut ui));
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_a_monitor_still_being_dragged_counts_as_a_change() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().section = "output".into();
        ui.run();
        let start = ui.get_all_by_label("DP-2").next().unwrap().rect().center();
        let by = egui::vec2(0.0, 90.0);
        hold(&mut ui, start, by);
        assert!(!ui.state().dirty());
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        let path = ["output", "DP-2", "position"];
        let dropped = owned(&ui, &path).unwrap();
        assert_ne!(dropped, vec![1920_i64, 0].into());
        // The other one is pinned too, as after a drop.
        let other = owned(&ui, &["output", "DP-1", "position"]);
        assert_eq!(other, Some(vec![0_i64, 0].into()));

        // The drag is over, so the pointer moves nothing behind the question.
        let end = start + by + egui::vec2(-150.0, 60.0);
        ui.event(egui::Event::PointerMoved(end));
        ui.run();
        ui.event(button(end, false));
        ui.run();
        assert_eq!(owned(&ui, &path), Some(dropped.clone()));

        ui.get_by_label("Save and close").click();
        assert!(!closes(&mut ui));
        ui.get_by_label("Keep changes").click();
        assert!(closes(&mut ui));
        let saved = store.load().unwrap().owned;
        assert_eq!(saved["output"]["DP-2"]["position"], dropped);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_a_monitor_dragged_back_does_not_ask() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().section = "output".into();
        ui.run();
        let start = ui.get_all_by_label("DP-2").next().unwrap().rect().center();
        hold(&mut ui, start, egui::vec2(0.0, 90.0));
        for _ in 0..2 {
            ui.event(egui::Event::PointerMoved(start));
            ui.step();
        }
        assert!(close_window(&mut ui));
        assert!(!ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_a_slider_still_being_dragged_counts_as_a_change() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        let slider = ui.get_by_role(egui::accesskit::Role::Slider).rect();
        hold(&mut ui, slider.center(), egui::vec2(20.0, 0.0));
        assert!(!ui.state().dirty());
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        let gap = owned(&ui, &["layout", "gap"]);
        assert_ne!(gap, Some(3.into()));

        ui.event(egui::Event::PointerMoved(
            slider.center() + egui::vec2(-40.0, 0.0),
        ));
        ui.run();
        assert_eq!(owned(&ui, &["layout", "gap"]), gap);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_closing_a_hidden_window_waits_for_an_answer() {
        let (_temp, _store, mut ui) = changed();
        // eframe calls only `logic` then, without a pass of its own.
        let mut input = egui::RawInput::default();
        let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        root.minimized = Some(true);
        root.events.push(egui::ViewportEvent::Close);
        let ctx = ui.ctx.clone();
        let output = ctx.run_logic(&input, |ctx| {
            eframe::App::logic(ui.state_mut(), ctx, &mut eframe::Frame::_new_kittest());
        });
        assert!(
            output.viewport_commands[&egui::ViewportId::ROOT]
                .contains(&egui::ViewportCommand::CancelClose)
        );
        ui.run();
        ui.get_by_label(QUESTION);
    }

    const KEEP: &str = "Keep these changes?";
    const UNDONE: &str = "Undone. Your previous settings are back.";

    fn set_scale(ui: &mut Harness<'static, App>) {
        let path = ["output", "DP-1", "scale"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &path, 2.0.into());
        ui.run();
    }

    fn saved_scale(store: &Store) -> Option<f64> {
        let path = ["output", "DP-1", "scale"].map(str::to_owned);
        value::get(&store.load().unwrap().owned, &path).and_then(number)
    }

    /// A managed configuration with the scale of a monitor changed from 1 to 2 and saved.
    fn saved_monitor_change(
        patience: Duration,
    ) -> (tempfile::TempDir, Store, Harness<'static, App>) {
        let (temp, store, mut ui) = managed("[output.DP-1]\nscale = 1.0\n");
        ui.state_mut().patience = patience;
        set_scale(&mut ui);
        ui.get_by_label("Save").click();
        ui.run();
        assert_eq!(saved_scale(&store), Some(2.0));
        (temp, store, ui)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_saving_a_monitor_change_asks_and_counts_down() {
        let (_temp, store, mut ui) = saved_monitor_change(PATIENCE);
        ui.get_by_label(KEEP);
        ui.get_by_label("Undo");
        let seconds = |ui: &Harness<'static, App>| {
            let shown = |count: &u64| {
                let text = ui
                    .state()
                    .text
                    .with("keep-countdown", &[("count", &count.to_string())]);
                ui.query_by_label(&text).is_some()
            };
            (1..=15).find(shown).expect("a countdown")
        };
        let first = seconds(&ui);
        assert!((13..=15).contains(&first), "{first}");
        std::thread::sleep(Duration::from_millis(1100));
        ui.run();
        assert!(seconds(&ui) < first);

        // Neither Escape nor a click beside the dialog is an answer.
        ui.key_press(egui::Key::Escape);
        ui.run();
        let corner = egui::pos2(990.0, 1390.0);
        ui.event(egui::Event::PointerMoved(corner));
        ui.event(button(corner, true));
        ui.event(button(corner, false));
        ui.run();
        ui.get_by_label(KEEP);

        ui.get_by_label("Keep changes").click();
        ui.run();
        assert!(ui.query_by_label(KEEP).is_none());
        assert_eq!(saved_scale(&store), Some(2.0));
        assert_eq!(store.status().unwrap(), Status::Managed);
        assert!(close_window(&mut ui));
        eframe::App::on_exit(ui.state_mut(), None);
        assert_eq!(saved_scale(&store), Some(2.0));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_undo_restores_everything_that_was_saved() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n[output.DP-1]\nscale = 1.0\n");
        let gap = ["layout", "gap"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &gap, 9.into());
        set_scale(&mut ui);
        ui.get_by_label("Save").click();
        ui.run();
        assert_eq!(saved_gap(&store), 9.into());
        ui.get_by_label("Undo").click();
        ui.run();
        ui.get_by_label(UNDONE);
        assert!(ui.query_by_label(KEEP).is_none());
        assert_eq!(saved_gap(&store), 3.into());
        assert_eq!(saved_scale(&store), Some(1.0));
        assert_eq!(store.status().unwrap(), Status::Managed);
        // The controls show the restored values, with nothing left to save.
        assert!(!ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(3.into()));
    }

    /// Waits for the files, as nothing else shows that the time ran out while no frame is drawn.
    fn wait_for_scale(store: &Store, expected: Option<f64>) {
        let start = std::time::Instant::now();
        // Between two files being written, the folder counts as changed.
        while store.status().unwrap() != Status::Managed || saved_scale(store) != expected {
            assert!(start.elapsed() < Duration::from_secs(10), "not undone");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_no_answer_restores_the_files_without_drawing_a_frame() {
        let (_temp, store, mut ui) = saved_monitor_change(Duration::from_millis(1500));
        ui.get_by_label(KEEP);
        wait_for_scale(&store, Some(1.0));
        // The dialog is still on the screen. An answer now is too late.
        ui.get_by_label("Keep changes").click();
        ui.run();
        ui.get_by_label(UNDONE);
        assert!(ui.query_by_label(KEEP).is_none());
        assert_eq!(saved_scale(&store), Some(1.0));
        assert!(!ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_closing_the_app_restores_the_files() {
        let (_temp, store, mut ui) = saved_monitor_change(PATIENCE);
        assert!(close_window(&mut ui));
        assert_eq!(saved_scale(&store), Some(1.0));

        // The app can also end without the window being asked to close.
        let (_temp, store, mut ui) = saved_monitor_change(PATIENCE);
        eframe::App::on_exit(ui.state_mut(), None);
        assert_eq!(saved_scale(&store), Some(1.0));

        let (_temp, store, ui) = saved_monitor_change(PATIENCE);
        drop(ui);
        assert_eq!(saved_scale(&store), Some(1.0));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_save_and_close_waits_for_the_answer() {
        for (answer, scale) in [("Keep changes", 2.0), ("Undo", 1.0)] {
            let (_temp, store, mut ui) = managed("[output.DP-1]\nscale = 1.0\n");
            set_scale(&mut ui);
            assert!(!close_window(&mut ui));
            ui.get_by_label("Save and close").click();
            assert!(!closes(&mut ui));
            assert!(ui.query_by_label(QUESTION).is_none());
            ui.get_by_label(answer).click();
            // After an undo the window stays and says so.
            assert_eq!(closes(&mut ui), answer == "Keep changes");
            assert_eq!(saved_scale(&store), Some(scale));
            if answer == "Undo" {
                ui.get_by_label(UNDONE);
                assert!(close_window(&mut ui));
            }
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_a_failed_undo_keeps_the_window_open_with_the_reason() {
        let (_temp, store, mut ui) = saved_monitor_change(PATIENCE);
        let edited = store.config_dir.join("sections/layout.toml");
        fs::write(&edited, "[layout]\ngap = 5\n").unwrap();
        assert!(!close_window(&mut ui));
        ui.get_by_label(
            "Could not undo the saved changes. Changed outside the app: sections/layout.toml",
        );
        assert_eq!(saved_gap(&store), 5.into());
        assert!(close_window(&mut ui));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_other_changes_do_not_ask() {
        // Not even when a monitor is configured, but was not changed.
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n[output.DP-1]\nscale = 1.0\n");
        let gap = ["layout", "gap"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &gap, 9.into());
        ui.run();
        ui.get_by_label("Save").click();
        ui.run();
        ui.get_by_label("Saved.");
        assert!(ui.query_by_label(KEEP).is_none());
        assert!(close_window(&mut ui));
        assert_eq!(saved_gap(&store), 9.into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn dragging_a_monitor_moves_it_and_saves() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().section = "output".into();
        ui.run();
        // Drag the right monitor to roughly below the left one.
        let start = ui.get_all_by_label("DP-2").next().unwrap().rect();
        let left = ui.get_all_by_label("DP-1").next().unwrap().rect();
        let to = left.center() + egui::vec2(4.0, left.height() + 5.0);
        drag(&mut ui, start.center(), to - start.center());

        let position = |x: i64, y: i64| Some(Value::from(vec![x, y]));
        assert_eq!(
            owned(&ui, &["output", "DP-2", "position"]),
            position(0, 1080)
        );
        // The other one is pinned too, so that Umbriel does not place it by itself.
        assert_eq!(owned(&ui, &["output", "DP-1", "position"]), position(0, 0));
        assert!(ui.state().previewed.is_empty());

        ui.get_by_label("Save").click();
        ui.run();
        ui.get_by_label("Saved.");
        ui.get_by_label("Keep changes").click();
        ui.run();
        let saved = store.load().unwrap().owned;
        assert_eq!(
            saved["output"]["DP-2"]["position"],
            vec![0_i64, 1080].into()
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn dragging_a_slider_saves_a_rounded_value_in_range() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "appearance.drag_opacity".into();
        ui.run();
        let slider = ui.get_by_role(egui::accesskit::Role::Slider).rect();
        drag(&mut ui, slider.center(), egui::vec2(-20.0, 0.0));
        let value = owned(&ui, &["appearance", "drag_opacity"])
            .unwrap()
            .as_float()
            .unwrap();
        assert!((0.3..0.45).contains(&value), "{value}");
        assert_eq!(value, (value * 1000.0).round() / 1000.0);
        ui.get_by_label("Save").click();
        ui.run();
        assert_eq!(
            store.load().unwrap().owned["appearance"]["drag_opacity"],
            value.into()
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn automatic_numbers_have_a_checkbox() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "appearance.tab_bar.gap".into();
        ui.run();
        assert!(ui.query_by_role(egui::accesskit::Role::Slider).is_none());
        ui.get_by_label("Automatic").click();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::Slider);
        assert_eq!(
            owned(&ui, &["appearance", "tab_bar", "gap"]),
            Some(Value::Integer(8))
        );
        ui.get_by_label("Automatic").click();
        ui.run();
        assert_eq!(
            owned(&ui, &["appearance", "tab_bar", "gap"]),
            Some(Value::Integer(-1))
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn buttons_can_be_left_out_and_reordered() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "appearance.title_bar.buttons".into();
        ui.run();
        let buttons = ["appearance", "title_bar", "buttons"];
        ui.get_by_label("Maximize").click();
        ui.run();
        assert_eq!(owned(&ui, &buttons), Some(vec!["minimize", "close"].into()));
        ui.get_by_label("Move up").click();
        ui.run();
        assert_eq!(owned(&ui, &buttons), Some(vec!["close", "minimize"].into()));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn one_scroll_direction_keeps_the_other() {
        let (_temp, _store, ui) = managed("[input.mouse]\nscroll_factor = 2.0\n");
        let path = ["input", "mouse", "scroll_factor", "vertical"].map(str::to_owned);
        let (parent, both) = ui.state().keep_sibling(&path, Some(Value::Float(0.5)));
        assert_eq!(parent, path[..3]);
        let expected: Table = "horizontal = 2.0\nvertical = 0.5".parse().unwrap();
        assert_eq!(both, Some(expected.into()));
    }

    /// "Set" and the first step of every control must produce something Umbriel accepts.
    #[test]
    #[ignore = "needs the umbriel binary"]
    fn starting_values_are_valid() {
        let (_temp, store, ui) = managed("[layout]\ngap = 3\n");
        let app = ui.state();
        let mut values = Table::new();
        for opt in app.schema.editable().filter(|o| control::kind(o).is_some()) {
            // These two are tables or numbers with the same place, covered by their directions.
            if !opt.path.ends_with(".scroll_factor") {
                value::set(&mut values, &opt.segments(), control::initial(opt));
            }
        }
        for opt in app
            .schema
            .per_monitor()
            .filter(|o| control::kind(o).is_some())
        {
            let mut path = opt.segments();
            path[1] = "DP-1".into();
            // The app offers the current mode, and a minimum excludes a fixed number.
            if opt.path != "output.<name>.mode" {
                value::set(&mut values, &path, control::initial(opt));
            }
        }
        if let Err(error) = store.save(&values, &[], &app.sections, &app.umbriel) {
            panic!("{}", app.text.error(&error));
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn cancelling_setup_changes_nothing() {
        let (_temp, store) = setup();
        let mut ui = harness(&store);
        ui.get_by_label("Back up and set up…").click();
        ui.run();
        ui.get_by_label("Cancel").click();
        ui.run();
        assert_eq!(fs::read_to_string(store.root()).unwrap(), ORIGINAL);
        assert!(!store.state_dir.join("backups").exists());
    }

    const RESTORE: &str = "Restore this backup?";

    fn date(backup: &Backup) -> String {
        backup.created.strftime("%Y-%m-%d, %H:%M:%S").to_string()
    }

    /// Opens the page of backups and asks to restore one of them.
    fn ask_to_restore(ui: &mut Harness<'static, App>, backup: &Backup) {
        ui.get_by_label("Backups").click();
        ui.run();
        ui.get_by_label(&format!("Restore the backup from {}", date(backup)))
            .click();
        ui.run();
        ui.get_by_label(RESTORE);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_backups_are_listed_newest_first() {
        let (_temp, store) = setup();
        let mut ui = harness(&store);
        ui.get_by_label("Backups").click();
        ui.run();
        ui.get_by_label_contains("There are no backups yet.");

        for name in ["2025-01-02_03-04-05", "2026-01-02_03-04-05"] {
            fs::create_dir_all(store.state_dir.join("backups").join(name)).unwrap();
        }
        ui.run();
        let top = |label| ui.get_by_label(label).rect().top();
        assert!(top("2026-01-02, 03:04:05") < top("2025-01-02, 03:04:05"));
        ui.get_by_label("Restore the backup from 2025-01-02, 03:04:05");

        // Searching and choosing a section leave the page.
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        assert!(ui.query_by_label("2026-01-02, 03:04:05").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_restoring_asks_brings_the_files_back_and_offers_setup() {
        let (_temp, store, mut ui) = changed();
        let original = store.backups().unwrap().remove(0);
        for escape in [false, true] {
            ask_to_restore(&mut ui, &original);
            ui.get_by_label("Your unsaved changes will be lost.");
            if escape {
                ui.key_press(egui::Key::Escape);
            } else {
                ui.get_by_label("Cancel").click();
            }
            ui.run();
            assert!(ui.query_by_label(RESTORE).is_none());
            assert_eq!(store.status().unwrap(), Status::Managed);
            assert_eq!(store.backups().unwrap().len(), 1);
            assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
        }

        ask_to_restore(&mut ui, &original);
        ui.get_by_label("Back up and restore").click();
        ui.run();
        assert_eq!(
            fs::read_to_string(store.root()).unwrap(),
            "[layout]\ngap = 3\n"
        );
        assert!(!store.config_dir.join("sections").exists());
        let backups = store.backups().unwrap();
        assert_eq!(backups.len(), 2);
        let replaced = backups.iter().find(|b| **b != original).unwrap();
        assert!(replaced.path.join("sections/layout.toml").exists());
        ui.get_by_label(&format!(
            "The backup is restored. The files from before are backed up in {}",
            replaced.path.display()
        ));
        assert!(!ui.state().dirty());

        ui.get_by_label("Back up and set up…").click();
        ui.run();
        ui.get_by_label("Back up and continue").click();
        ui.run();
        assert_eq!(store.status().unwrap(), Status::Managed);
        assert_eq!(saved_gap(&store), 3.into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_failed_restore_shows_the_reason_and_keeps_changes() {
        let (_temp, store, mut ui) = changed();
        let original = store.backups().unwrap().remove(0);
        ask_to_restore(&mut ui, &original);
        fs::remove_dir_all(&original.path).unwrap();
        ui.get_by_label("Back up and restore").click();
        ui.run();
        ui.get_by_label_contains("Could not restore the backup.");
        assert_eq!(store.status().unwrap(), Status::Managed);
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_a_backup_that_cannot_be_read_is_still_restored() {
        let (_temp, store, mut ui) = changed();
        let original = store.backups().unwrap().remove(0);
        fs::write(original.path.join("config.toml"), "broken").unwrap();
        ask_to_restore(&mut ui, &original);
        ui.get_by_label("Back up and restore").click();
        ui.run();
        ui.get_by_label_contains("The backup is restored, but the app cannot read it.");
        assert_eq!(fs::read_to_string(store.root()).unwrap(), "broken");
        ui.get_by_label("Back up and set up…");
        assert!(!ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_closing_comes_before_an_open_restore_question() {
        let (_temp, store, mut ui) = changed();
        let original = store.backups().unwrap().remove(0);
        ask_to_restore(&mut ui, &original);
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        assert!(ui.query_by_label(RESTORE).is_none());
        ui.get_by_label("Stay").click();
        ui.run();
        ui.get_by_label(RESTORE);
        assert_eq!(store.backups().unwrap().len(), 1);
    }
}
