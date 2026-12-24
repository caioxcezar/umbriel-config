//! Keyboard and pointer shortcuts editor (UI-003).

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::{self, RichText};
use umbriel_config_core::Value;
use umbriel_config_core::keybinds::{self, Bind, Defaults, Modifier};
use umbriel_config_core::schema::Opt;
use umbriel_config_core::store::Status;

use crate::control::{Field, Known};

use super::App;

#[derive(Default)]
pub(crate) struct State {
    filter: String,
    expanded: BTreeSet<String>,
    adding: Option<NewShortcut>,
    recording: Option<Recording>,
    /// Conflicting or invalid chord edits kept out of `loaded.owned` so nothing is overwritten.
    pending_chords: BTreeMap<String, String>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        self.adding = None;
        self.recording = None;
        self.pending_chords.clear();
    }

    pub(crate) fn is_recording(&self) -> bool {
        self.recording.is_some()
    }
}

struct NewShortcut {
    submap: String,
    keys: String,
    action: String,
}

#[derive(Clone, PartialEq, Eq)]
enum RecordTarget {
    New,
    Existing(String),
}

struct Recording {
    target: RecordTarget,
    modifiers: BTreeSet<Modifier>,
    /// Skip input on the frame that opened recording so clicking "Record" is not captured.
    just_started: bool,
}

impl App {
    pub(super) fn keybinds(&mut self, ui: &mut egui::Ui, opt: &Opt, known: &Known) {
        if self.finish {
            self.keybinds.reset();
        }
        let editable = self.status == Status::Managed;
        let defaults = Defaults::from_schema(&self.schema);
        let external_chords = self.external_chords();
        let mod_key = keybinds::mod_key(&self.loaded.owned, &self.saved, &self.loaded.effective);
        if editable && self.resolve_pending_chords(&external_chords, mod_key) {
            ui.ctx().request_repaint();
        }

        ui.label(self.text.get("shortcuts-help"));
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(editable && self.keybinds.adding.is_none(), |ui| {
                if ui.button(self.text.get("shortcuts-add")).clicked() {
                    self.keybinds.adding = Some(NewShortcut {
                        submap: String::new(),
                        keys: String::new(),
                        action: "overview-open".into(),
                    });
                    self.keybinds.recording = None;
                }
            });
            let filter_label = self.text.get("shortcuts-filter");
            let filter = ui.add(
                egui::TextEdit::singleline(&mut self.keybinds.filter)
                    .hint_text(filter_label.clone())
                    .desired_width(220.0),
            );
            ui.ctx()
                .accesskit_node_builder(filter.id, |node| node.set_label(filter_label));
        });
        ui.separator();

        // Snapshot current entries so we can mutate `self.loaded.owned` safely after rendering.
        let entries: Vec<(String, Value)> = self
            .loaded
            .owned
            .get("keybinds")
            .and_then(Value::as_table)
            .map(|table| table.iter().map(|(k, v)| (k.clone(), v.clone())).collect())
            .unwrap_or_default();
        let owned_empty = entries.is_empty();
        let mut all_chords: Vec<String> = entries.iter().map(|(k, _)| k.clone()).collect();
        all_chords.extend(external_chords.iter().cloned());
        let existing_conflicts = keybinds::all_conflicts(&all_chords, mod_key);

        if editable && self.keybinds.adding.is_some() {
            self.new_shortcut_form(ui, opt, known, &defaults, &all_chords, mod_key);
            ui.separator();
        }

        let needle = self.keybinds.filter.trim().to_lowercase();
        let words: Vec<&str> = needle.split_whitespace().collect();

        let visible: Vec<(String, Value)> = entries
            .into_iter()
            .filter(|(chord, value)| matches_filter(chord, value, &defaults, &words))
            .collect();

        if visible.is_empty() {
            if owned_empty {
                ui.weak(self.text.get("shortcuts-empty"));
            } else {
                ui.weak(self.text.get("nothing-found"));
            }
        } else {
            for (chord, value) in visible {
                self.shortcut_row(
                    ui,
                    opt,
                    known,
                    &defaults,
                    editable,
                    &chord,
                    &value,
                    &all_chords,
                    &existing_conflicts,
                    mod_key,
                );
                ui.separator();
            }

            if editable && self.resolve_pending_chords(&external_chords, mod_key) {
                ui.ctx().request_repaint();
            }
        }

        self.prune_hidden_recording(editable, &defaults, &words);
    }

    /// Clears any active recording whose target is no longer editable or visible (for example,
    /// because the row was filtered out), so clipboard shortcuts are not left disabled with no
    /// recorder on screen.
    fn prune_hidden_recording(&mut self, editable: bool, defaults: &Defaults, words: &[&str]) {
        let Some(rec) = self.keybinds.recording.as_ref() else {
            return;
        };
        let visible = editable
            && match &rec.target {
                RecordTarget::New => self.keybinds.adding.is_some(),
                RecordTarget::Existing(chord) => self
                    .loaded
                    .owned
                    .get("keybinds")
                    .and_then(Value::as_table)
                    .and_then(|table| table.get(chord))
                    .is_some_and(|value| matches_filter(chord, value, defaults, words)),
            };
        if !visible {
            self.keybinds.recording = None;
        }
    }

    /// External files may define shortcuts that the app does not own. Removed owned shortcuts
    /// are still in `effective`, so exclude keys that were in `saved`.
    fn external_chords(&self) -> Vec<String> {
        let saved_table = self.saved.get("keybinds").and_then(Value::as_table);
        self.loaded
            .effective
            .get("keybinds")
            .and_then(Value::as_table)
            .map(|table| {
                table
                    .keys()
                    .filter(|k| saved_table.is_none_or(|s| !s.contains_key(*k)))
                    .cloned()
                    .collect()
            })
            .unwrap_or_default()
    }

    /// Applies any pending chord edits whose conflict has since been resolved, and drops stale
    /// entries whose original chord no longer exists. Returns `true` if any shortcut was renamed.
    fn resolve_pending_chords(&mut self, external_chords: &[String], mod_key: Modifier) -> bool {
        if self.keybinds.pending_chords.is_empty() {
            return false;
        }
        let mut changed = false;
        loop {
            let mut pass_changed = false;
            let pending: Vec<(String, String)> = self
                .keybinds
                .pending_chords
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (chord, candidate) in pending {
                let exists = self
                    .loaded
                    .owned
                    .get("keybinds")
                    .and_then(Value::as_table)
                    .is_some_and(|table| table.contains_key(&chord));
                if !exists {
                    self.keybinds.pending_chords.remove(&chord);
                    continue;
                }
                let candidate = candidate.trim();
                if candidate.is_empty() {
                    continue;
                }
                if candidate == chord {
                    self.keybinds.pending_chords.remove(&chord);
                    continue;
                }
                let mut all_chords: Vec<&str> = self
                    .loaded
                    .owned
                    .get("keybinds")
                    .and_then(Value::as_table)
                    .map(|table| table.keys().map(String::as_str).collect())
                    .unwrap_or_default();
                all_chords.extend(external_chords.iter().map(String::as_str));
                if keybinds::conflicts_with(candidate, all_chords, Some(&chord), mod_key).is_none()
                    && keybinds::rename(&mut self.loaded.owned, &chord, candidate, mod_key)
                {
                    self.keybinds.pending_chords.remove(&chord);
                    if self.keybinds.expanded.remove(&chord) {
                        self.keybinds.expanded.insert(candidate.to_owned());
                    }
                    if let Some(rec) = self.keybinds.recording.as_mut()
                        && rec.target == RecordTarget::Existing(chord.clone())
                    {
                        rec.target = RecordTarget::Existing(candidate.to_owned());
                    }
                    pass_changed = true;
                    changed = true;
                }
            }
            if !pass_changed {
                break;
            }
        }
        changed
    }

    fn new_shortcut_form(
        &mut self,
        ui: &mut egui::Ui,
        opt: &Opt,
        known: &Known,
        defaults: &Defaults,
        all_chords: &[String],
        mod_key: Modifier,
    ) {
        let mut commit = None;
        let mut cancel = false;

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(self.text.get("shortcut-new-title")).strong());

            let Some(draft) = self.keybinds.adding.as_mut() else {
                return;
            };
            let mut full_chord = keybinds::with_submap(
                (!draft.submap.is_empty()).then_some(draft.submap.as_str()),
                &draft.keys,
            );

            ui.horizontal_wrapped(|ui| {
                let chord_label = ui.label(self.text.get("shortcut-chord")).id;
                let edit = ui
                    .add(
                        egui::TextEdit::singleline(&mut draft.keys)
                            .desired_width(180.0)
                            .font(egui::TextStyle::Monospace),
                    )
                    .labelled_by(chord_label);
                if edit.changed() {
                    full_chord = keybinds::with_submap(
                        (!draft.submap.is_empty()).then_some(draft.submap.as_str()),
                        &draft.keys,
                    );
                }

                let is_recording = self
                    .keybinds
                    .recording
                    .as_ref()
                    .is_some_and(|r| r.target == RecordTarget::New);
                if !is_recording {
                    let record = ui.button(self.text.get("shortcut-record"));
                    let name = self.text.get("shortcut-record-new");
                    ui.ctx()
                        .accesskit_node_builder(record.id, |node| node.set_label(name));
                    if record.clicked() {
                        self.keybinds.recording = Some(Recording {
                            target: RecordTarget::New,
                            modifiers: BTreeSet::new(),
                            just_started: true,
                        });
                    }
                }

                let submap_label = ui.label(self.text.get("shortcut-in-submap")).id;
                let field = Field {
                    opt,
                    key: "keybinds.new.in_submap",
                    label: submap_label,
                    text: &self.text,
                    known,
                    monitor: None,
                    finish: self.finish,
                    unfinished: &self.unfinished,
                };
                if let Some(submap) = submap_picker(&field, ui, &draft.submap, &self.text, false) {
                    draft.submap = submap;
                    full_chord = keybinds::with_submap(
                        (!draft.submap.is_empty()).then_some(draft.submap.as_str()),
                        &draft.keys,
                    );
                }
            });

            if let Some(captured) = self.recorder_ui(ui, &RecordTarget::New)
                && let Some(draft) = self.keybinds.adding.as_mut()
            {
                draft.keys = captured;
                full_chord = keybinds::with_submap(
                    (!draft.submap.is_empty()).then_some(draft.submap.as_str()),
                    &draft.keys,
                );
            }

            let conflict = (!full_chord.trim().is_empty()).then(|| {
                keybinds::conflicts_with(
                    &full_chord,
                    all_chords.iter().map(String::as_str),
                    None,
                    mod_key,
                )
            });
            if let Some(Some(other)) = conflict {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    self.text.with("shortcut-conflict", &[("other", other)]),
                );
            }

            if let Some(draft) = self.keybinds.adding.as_mut() {
                ui.horizontal_wrapped(|ui| {
                    let action_label = ui.label(self.text.get("shortcut-action")).id;
                    let field = Field {
                        opt,
                        key: "keybinds.new.action",
                        label: action_label,
                        text: &self.text,
                        known,
                        monitor: None,
                        finish: self.finish,
                        unfinished: &self.unfinished,
                    };
                    if let Some(action) = field.action(ui, &draft.action) {
                        draft.action = action;
                    }
                });

                let can_add = !draft.keys.trim().is_empty()
                    && !draft.action.trim().is_empty()
                    && conflict.flatten().is_none();
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            can_add,
                            egui::Button::new(self.text.get("shortcut-new-add")),
                        )
                        .clicked()
                    {
                        commit = Some((full_chord.clone(), draft.action.clone()));
                    }
                    if ui.button(self.text.get("cancel")).clicked() {
                        cancel = true;
                    }
                });
            }
        });

        if let Some((chord, action)) = commit {
            keybinds::set(
                &mut self.loaded.owned,
                &chord,
                &Bind::new(action, defaults),
                defaults,
            );
            self.keybinds.adding = None;
            self.keybinds.recording = None;
        } else if cancel {
            self.keybinds.adding = None;
            if self
                .keybinds
                .recording
                .as_ref()
                .is_some_and(|r| r.target == RecordTarget::New)
            {
                self.keybinds.recording = None;
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn shortcut_row(
        &mut self,
        ui: &mut egui::Ui,
        opt: &Opt,
        known: &Known,
        defaults: &Defaults,
        editable: bool,
        chord: &str,
        value: &Value,
        all_chords: &[String],
        existing_conflicts: &BTreeMap<String, Vec<String>>,
        mod_key: Modifier,
    ) {
        let mut bind = Bind::from_value(value, defaults);
        let original_bind = bind.clone();
        let (in_submap, keys_part) = keybinds::split_submap(chord);
        let (displayed_submap, displayed_keys) = match self.keybinds.pending_chords.get(chord) {
            Some(pending) if pending.is_empty() => (in_submap.map(str::to_owned), String::new()),
            Some(pending) => {
                let (submap, keys) = keybinds::split_submap(pending);
                (submap.map(str::to_owned), keys.to_owned())
            }
            None => (in_submap.map(str::to_owned), keys_part.to_owned()),
        };

        let mut new_full_chord: Option<String> = None;
        let mut remove = false;
        let target = RecordTarget::Existing(chord.to_owned());

        ui.add_enabled_ui(editable, |ui| {
            ui.horizontal_wrapped(|ui| {
                // Chord text field (direct typing).
                let chord_label = ui.label(self.text.get("shortcut-chord")).id;
                let chord_key = format!("keybinds.chord.{chord}");
                let field = Field {
                    opt,
                    key: &chord_key,
                    label: chord_label,
                    text: &self.text,
                    known,
                    monitor: None,
                    finish: self.finish,
                    unfinished: &self.unfinished,
                };
                if let Some(typed) = field.line(ui, "keys", &displayed_keys) {
                    let typed = typed.trim().to_owned();
                    let candidate = keybinds::with_submap(displayed_submap.as_deref(), &typed);
                    if typed.is_empty()
                        || keybinds::conflicts_with(
                            &candidate,
                            all_chords.iter().map(String::as_str),
                            Some(chord),
                            mod_key,
                        )
                        .is_some()
                    {
                        let stored = if typed.is_empty() {
                            String::new()
                        } else {
                            candidate
                        };
                        self.keybinds
                            .pending_chords
                            .insert(chord.to_owned(), stored);
                    } else {
                        self.keybinds.pending_chords.remove(chord);
                        new_full_chord = Some(candidate);
                    }
                }

                // Record button.
                let is_recording = self
                    .keybinds
                    .recording
                    .as_ref()
                    .is_some_and(|r| r.target == target);
                if !is_recording {
                    let record = ui.button(self.text.get("shortcut-record"));
                    let name = self.text.with("shortcut-record-name", &[("chord", chord)]);
                    ui.ctx()
                        .accesskit_node_builder(record.id, |node| node.set_label(name));
                    if record.clicked() {
                        self.keybinds.recording = Some(Recording {
                            target: target.clone(),
                            modifiers: BTreeSet::new(),
                            just_started: true,
                        });
                    }
                }

                // Press action picker (UI-004).
                let action_label = ui.label(self.text.get("shortcut-action")).id;
                let action_key = format!("keybinds.action.{chord}");
                let field = Field {
                    opt,
                    key: &action_key,
                    label: action_label,
                    text: &self.text,
                    known,
                    monitor: None,
                    finish: self.finish,
                    unfinished: &self.unfinished,
                };
                if let Some(current_action) = &bind.action {
                    if let Some(updated) = field.action(ui, current_action) {
                        bind.action = Some(updated);
                    }
                    // Allow clearing the press action only when a release action is set.
                    if bind.release.is_some() && ui.small_button(self.text.get("reset")).clicked() {
                        bind.action = None;
                    }
                } else {
                    ui.weak(self.text.get("not-set"));
                    if ui.small_button(self.text.get("set")).clicked() {
                        bind.action = Some("overview-open".into());
                    }
                }

                // Expand/collapse options.
                let expanded = self.keybinds.expanded.contains(chord);
                let toggle_label = if expanded {
                    self.text.get("shortcut-options-hide")
                } else {
                    self.text.get("shortcut-options")
                };
                if ui.small_button(toggle_label).clicked() {
                    if expanded {
                        self.keybinds.expanded.remove(chord);
                    } else {
                        self.keybinds.expanded.insert(chord.to_owned());
                    }
                }

                // Remove button.
                let del = ui.small_button(self.text.get("remove"));
                let name = self.text.with("shortcut-remove-name", &[("chord", chord)]);
                ui.ctx()
                    .accesskit_node_builder(del.id, |node| node.set_label(name));
                if del.clicked() {
                    remove = true;
                }
            });

            // Recorder panel if active for this row.
            if let Some(captured) = self.recorder_ui(ui, &target) {
                let candidate = keybinds::with_submap(displayed_submap.as_deref(), &captured);
                if keybinds::conflicts_with(
                    &candidate,
                    all_chords.iter().map(String::as_str),
                    Some(chord),
                    mod_key,
                )
                .is_some()
                {
                    self.keybinds
                        .pending_chords
                        .insert(chord.to_owned(), candidate);
                } else {
                    self.keybinds.pending_chords.remove(chord);
                    new_full_chord = Some(candidate);
                }
            }

            // Show conflict or empty warning for pending chord edit or pre-existing conflict.
            if let Some(pending) = self.keybinds.pending_chords.get(chord).cloned() {
                ui.horizontal(|ui| {
                    if pending.is_empty() {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            self.text.get("shortcut-chord-empty"),
                        );
                    } else if let Some(other) = keybinds::conflicts_with(
                        &pending,
                        all_chords.iter().map(String::as_str),
                        Some(chord),
                        mod_key,
                    ) {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            self.text.with("shortcut-conflict", &[("other", other)]),
                        );
                    }
                    if ui.small_button(self.text.get("cancel")).clicked() {
                        self.keybinds.pending_chords.remove(chord);
                    }
                });
            } else if let Some(others) = existing_conflicts.get(chord)
                && let Some(first) = others.first()
            {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    self.text.with("shortcut-conflict", &[("other", first)]),
                );
            }

            // Compact summary of non-default options when collapsed.
            let expanded = self.keybinds.expanded.contains(chord);
            if !expanded {
                let summary = self.option_summary(in_submap, &bind, defaults);
                if !summary.is_empty() {
                    ui.weak(self.text.list(&summary));
                }
            } else {
                ui.indent(format!("keybinds.opts.{chord}"), |ui| {
                    // In shortcut set (submap prefix on chord).
                    ui.horizontal(|ui| {
                        let label = ui.label(self.text.get("shortcut-in-submap")).id;
                        let key = format!("keybinds.in_submap.{chord}");
                        let field = Field {
                            opt,
                            key: &key,
                            label,
                            text: &self.text,
                            known,
                            monitor: None,
                            finish: self.finish,
                            unfinished: &self.unfinished,
                        };
                        if let Some(chosen) = submap_picker(
                            &field,
                            ui,
                            displayed_submap.as_deref().unwrap_or_default(),
                            &self.text,
                            false,
                        ) {
                            let keys_for_submap = if displayed_keys.trim().is_empty() {
                                keys_part
                            } else {
                                displayed_keys.as_str()
                            };
                            let candidate = keybinds::with_submap(
                                (!chosen.is_empty()).then_some(chosen.as_str()),
                                keys_for_submap,
                            );
                            if keybinds::conflicts_with(
                                &candidate,
                                all_chords.iter().map(String::as_str),
                                Some(chord),
                                mod_key,
                            )
                            .is_some()
                            {
                                self.keybinds
                                    .pending_chords
                                    .insert(chord.to_owned(), candidate);
                            } else {
                                self.keybinds.pending_chords.remove(chord);
                                new_full_chord = Some(candidate);
                            }
                        }
                    });
                    ui.weak(self.text.get("shortcut-in-submap-description"));

                    // Switch to set (`submap` field).
                    ui.horizontal(|ui| {
                        let label = ui.label(self.text.get("shortcut-switch-submap")).id;
                        let key = format!("keybinds.submap.{chord}");
                        let field = Field {
                            opt,
                            key: &key,
                            label,
                            text: &self.text,
                            known,
                            monitor: None,
                            finish: self.finish,
                            unfinished: &self.unfinished,
                        };
                        if let Some(chosen) =
                            submap_picker(&field, ui, &bind.submap, &self.text, true)
                        {
                            bind.submap = chosen;
                        }
                    });
                    ui.weak(self.text.get("shortcut-switch-submap-description"));

                    // Checkboxes: repeat, allow_when_locked, allow_when_inhibited.
                    ui.checkbox(&mut bind.repeat, self.text.get("shortcut-repeat"));
                    ui.weak(self.text.get("shortcut-repeat-description"));
                    ui.checkbox(
                        &mut bind.allow_when_locked,
                        self.text.get("shortcut-allow-locked"),
                    );
                    ui.weak(self.text.get("shortcut-allow-locked-description"));
                    ui.checkbox(
                        &mut bind.allow_when_inhibited,
                        self.text.get("shortcut-allow-inhibited"),
                    );
                    ui.weak(self.text.get("shortcut-allow-inhibited-description"));

                    // Cooldown in ms (range from schema).
                    ui.horizontal(|ui| {
                        let label = ui.label(self.text.get("shortcut-cooldown")).id;
                        let key = format!("keybinds.cooldown.{chord}");
                        let field = Field {
                            opt,
                            key: &key,
                            label,
                            text: &self.text,
                            known,
                            monitor: None,
                            finish: self.finish,
                            unfinished: &self.unfinished,
                        };
                        let range = defaults.cooldown_min..=defaults.cooldown_max;
                        let unit = self.text.get("shortcut-cooldown-unit");
                        let dragged = field.draft(ui, "bar", bind.cooldown_ms, |ui, n| {
                            ui.add(
                                egui::Slider::new(n, range.clone())
                                    .logarithmic(true)
                                    .show_value(false)
                                    .trailing_fill(true),
                            )
                        });
                        let typed = field.draft(ui, "box", bind.cooldown_ms, |ui, n| {
                            ui.add(
                                egui::DragValue::new(n)
                                    .range(range.clone())
                                    .suffix(unit.clone()),
                            )
                        });
                        if let Some(ms) = dragged.or(typed) {
                            bind.cooldown_ms = ms;
                        }
                    });
                    ui.weak(self.text.get("shortcut-cooldown-description"));

                    // On release action (UI-004).
                    ui.horizontal_wrapped(|ui| {
                        let label = ui.label(self.text.get("shortcut-release")).id;
                        let key = format!("keybinds.release.{chord}");
                        let field = Field {
                            opt,
                            key: &key,
                            label,
                            text: &self.text,
                            known,
                            monitor: None,
                            finish: self.finish,
                            unfinished: &self.unfinished,
                        };
                        if let Some(current_release) = &bind.release {
                            if let Some(updated) = field.action(ui, current_release) {
                                bind.release = Some(updated);
                            }
                            if bind.action.is_some()
                                && ui.small_button(self.text.get("reset")).clicked()
                            {
                                bind.release = None;
                            }
                        } else {
                            ui.weak(self.text.get("not-set"));
                            if ui.small_button(self.text.get("set")).clicked() {
                                bind.release = Some("submap reset".into());
                            }
                        }
                    });
                    ui.weak(self.text.get("shortcut-release-description"));
                });
            }
        });

        if remove {
            keybinds::remove(&mut self.loaded.owned, chord);
            self.keybinds.expanded.remove(chord);
            self.keybinds.pending_chords.remove(chord);
            if self
                .keybinds
                .recording
                .as_ref()
                .is_some_and(|r| r.target == target)
            {
                self.keybinds.recording = None;
            }
            return;
        }

        if bind != original_bind {
            keybinds::set(&mut self.loaded.owned, chord, &bind, defaults);
        }

        if let Some(new_chord) = new_full_chord
            && keybinds::rename(&mut self.loaded.owned, chord, &new_chord, mod_key)
        {
            if self.keybinds.expanded.remove(chord) {
                self.keybinds.expanded.insert(new_chord.clone());
            }
            if let Some(rec) = self.keybinds.recording.as_mut()
                && rec.target == target
            {
                rec.target = RecordTarget::Existing(new_chord);
            }
        }
    }

    fn option_summary(
        &self,
        in_submap: Option<&str>,
        bind: &Bind,
        defaults: &Defaults,
    ) -> Vec<String> {
        let mut items = Vec::new();
        if let Some(name) = in_submap {
            items.push(self.text.with("shortcut-summary-submap", &[("name", name)]));
        }
        if bind.repeat != defaults.repeat && !bind.repeat {
            items.push(self.text.get("shortcut-summary-no-repeat"));
        }
        if bind.allow_when_locked != defaults.allow_when_locked && bind.allow_when_locked {
            items.push(self.text.get("shortcut-summary-locked"));
        }
        if bind.allow_when_inhibited != defaults.allow_when_inhibited && bind.allow_when_inhibited {
            items.push(self.text.get("shortcut-summary-inhibited"));
        }
        if bind.cooldown_ms != defaults.cooldown_ms {
            items.push(self.text.with(
                "shortcut-summary-cooldown",
                &[("ms", &bind.cooldown_ms.to_string())],
            ));
        }
        if bind.release.is_some() {
            items.push(self.text.get("shortcut-summary-release"));
        }
        if !bind.submap.is_empty() {
            let name = if bind.submap == "reset" {
                self.text.get("submap-reset")
            } else {
                bind.submap.clone()
            };
            items.push(
                self.text
                    .with("shortcut-summary-switch", &[("name", &name)]),
            );
        }
        items
    }

    /// Draws the recorder UI when active for `target`, and returns a captured chord string if one
    /// was recorded on this frame.
    fn recorder_ui(&mut self, ui: &mut egui::Ui, target: &RecordTarget) -> Option<String> {
        let is_active = self
            .keybinds
            .recording
            .as_ref()
            .is_some_and(|r| &r.target == target);
        if !is_active {
            return None;
        }

        let mut captured = None;
        let mut cancelled = false;

        egui::Frame::group(ui.style()).show(ui, |ui| {
            let Some(rec) = self.keybinds.recording.as_mut() else {
                return;
            };

            ui.horizontal_wrapped(|ui| {
                ui.label(self.text.get("shortcut-record-modifiers"));
                for (modifier, id) in [
                    (Modifier::Mod, "shortcut-mod"),
                    (Modifier::Super, "shortcut-super"),
                    (Modifier::Ctrl, "shortcut-ctrl"),
                    (Modifier::Alt, "shortcut-alt"),
                    (Modifier::Shift, "shortcut-shift"),
                ] {
                    let mut on = rec.modifiers.contains(&modifier);
                    if ui.checkbox(&mut on, self.text.get(id)).changed() {
                        if on {
                            rec.modifiers.insert(modifier);
                        } else {
                            rec.modifiers.remove(&modifier);
                        }
                    }
                }
            });

            let prompt = self.text.get("shortcut-record-prompt");
            let capture = ui.add(egui::Button::new(prompt));
            let cancel = ui.small_button(self.text.get("cancel"));
            if cancel.clicked() {
                cancelled = true;
            }

            if rec.just_started {
                rec.just_started = false;
            } else if !cancelled {
                let super_held = ui.input(|i| {
                    i.key_down(egui::Key::SuperLeft) || i.key_down(egui::Key::SuperRight)
                });
                let current_modifiers = ui.input(|i| i.modifiers);
                let pointer_in_capture = ui.input(|i| {
                    i.pointer
                        .hover_pos()
                        .is_some_and(|p| capture.rect.contains(p))
                });
                let events = ui.input(|i| i.events.clone());
                let mut consumed_key: Option<(egui::Modifiers, egui::Key)> = None;
                let mut consumed_index: Option<usize> = None;
                for (index, event) in events.into_iter().enumerate() {
                    match event {
                        egui::Event::Key {
                            key,
                            pressed: true,
                            modifiers,
                            ..
                        } => {
                            if is_modifier_key(key) {
                                continue;
                            }
                            let mods = collect_modifiers(&rec.modifiers, modifiers, super_held);
                            if key == egui::Key::Escape && mods.is_empty() {
                                cancelled = true;
                                consumed_key = Some((modifiers, key));
                                break;
                            }
                            if let Some(name) = key_name(key) {
                                captured = Some(keybinds::format_chord(&mods, name));
                                consumed_key = Some((modifiers, key));
                                break;
                            }
                        }
                        egui::Event::Copy
                        | egui::Event::Cut
                        | egui::Event::Paste(_)
                        | egui::Event::PasteImage(_) => {
                            let key = match event {
                                egui::Event::Copy => "C",
                                egui::Event::Cut => "X",
                                egui::Event::Paste(_) | egui::Event::PasteImage(_) => "V",
                                _ => unreachable!(),
                            };
                            let mut mods =
                                collect_modifiers(&rec.modifiers, current_modifiers, super_held);
                            if !mods.contains(&Modifier::Ctrl) {
                                mods.push(Modifier::Ctrl);
                            }
                            captured = Some(keybinds::format_chord(&mods, key));
                            consumed_index = Some(index);
                            break;
                        }
                        egui::Event::PointerButton {
                            pos,
                            button,
                            pressed: true,
                            modifiers,
                        } if capture.rect.contains(pos) => {
                            let mods = collect_modifiers(&rec.modifiers, modifiers, super_held);
                            captured =
                                Some(keybinds::format_chord(&mods, mouse_button_name(button)));
                            break;
                        }
                        egui::Event::MouseWheel {
                            delta, modifiers, ..
                        } if (capture.hovered() || pointer_in_capture)
                            && delta != egui::Vec2::ZERO =>
                        {
                            let mods = collect_modifiers(&rec.modifiers, modifiers, super_held);
                            captured = Some(keybinds::format_chord(&mods, wheel_name(delta)));
                            break;
                        }
                        _ => {}
                    }
                }
                if let Some((modifiers, key)) = consumed_key {
                    ui.input_mut(|i| {
                        i.consume_key(modifiers, key);
                    });
                } else if let Some(index) = consumed_index {
                    ui.input_mut(|i| {
                        if index < i.events.len() {
                            i.events.remove(index);
                        }
                    });
                }
            }
        });

        if captured.is_some() || cancelled {
            self.keybinds.recording = None;
        }
        captured
    }
}

fn matches_filter(chord: &str, value: &Value, defaults: &Defaults, words: &[&str]) -> bool {
    if words.is_empty() {
        return true;
    }
    let bind = Bind::from_value(value, defaults);
    let action_text = bind.action.as_deref().unwrap_or_default();
    let release_text = bind.release.as_deref().unwrap_or_default();
    let haystack = format!("{chord} {action_text} {release_text} {}", bind.submap).to_lowercase();
    words.iter().all(|word| haystack.contains(word))
}

fn submap_picker(
    field: &Field,
    ui: &mut egui::Ui,
    current: &str,
    text: &crate::text::Text,
    allow_reset: bool,
) -> Option<String> {
    let mut values = Vec::new();
    let empty_label = if allow_reset {
        text.get("none")
    } else {
        text.get("shortcut-submap-main")
    };
    values.push((String::new(), empty_label));
    if allow_reset {
        values.push(("reset".into(), text.get("submap-reset")));
    }
    for name in &field.known.submaps {
        values.push((name.clone(), name.clone()));
    }
    field.suggest_from(ui, current, values)
}

fn collect_modifiers(
    toggled: &BTreeSet<Modifier>,
    event_mods: egui::Modifiers,
    super_held: bool,
) -> Vec<Modifier> {
    let mut mods: BTreeSet<Modifier> = toggled.clone();
    if event_mods.ctrl {
        mods.insert(Modifier::Ctrl);
    }
    if event_mods.alt {
        mods.insert(Modifier::Alt);
    }
    if event_mods.shift {
        mods.insert(Modifier::Shift);
    }
    if event_mods.mac_cmd || super_held {
        mods.insert(Modifier::Super);
    }
    mods.into_iter().collect()
}

fn is_modifier_key(key: egui::Key) -> bool {
    matches!(
        key,
        egui::Key::ShiftLeft
            | egui::Key::ShiftRight
            | egui::Key::ControlLeft
            | egui::Key::ControlRight
            | egui::Key::AltLeft
            | egui::Key::AltRight
            | egui::Key::SuperLeft
            | egui::Key::SuperRight
    )
}

fn mouse_button_name(button: egui::PointerButton) -> &'static str {
    match button {
        egui::PointerButton::Primary => "MouseLeft",
        egui::PointerButton::Secondary => "MouseRight",
        egui::PointerButton::Middle => "MouseMiddle",
        egui::PointerButton::Extra1 => "MouseBack",
        egui::PointerButton::Extra2 => "MouseForward",
    }
}

fn wheel_name(delta: egui::Vec2) -> &'static str {
    if delta.y.abs() >= delta.x.abs() {
        if delta.y > 0.0 {
            "WheelUp"
        } else {
            "WheelDown"
        }
    } else if delta.x > 0.0 {
        "WheelLeft"
    } else {
        "WheelRight"
    }
}

/// Maps an `egui::Key` to the XKB keysym name accepted by Umbriel.
fn key_name(key: egui::Key) -> Option<&'static str> {
    use egui::Key;
    Some(match key {
        Key::ArrowDown => "Down",
        Key::ArrowLeft => "Left",
        Key::ArrowRight => "Right",
        Key::ArrowUp => "Up",
        Key::Escape => "Escape",
        Key::Tab => "Tab",
        Key::Backspace => "BackSpace",
        Key::Enter => "Return",
        Key::Space => "Space",
        Key::Insert => "Insert",
        Key::Delete => "Delete",
        Key::Home => "Home",
        Key::End => "End",
        Key::PageUp => "Page_Up",
        Key::PageDown => "Page_Down",
        Key::Colon => "Colon",
        Key::Comma => "Comma",
        Key::Backslash => "Backslash",
        Key::Slash => "Slash",
        Key::Pipe => "Bar",
        Key::Questionmark => "Question",
        Key::Exclamationmark => "Exclam",
        Key::OpenBracket => "BracketLeft",
        Key::CloseBracket => "BracketRight",
        Key::OpenCurlyBracket => "BraceLeft",
        Key::CloseCurlyBracket => "BraceRight",
        Key::Backtick => "Grave",
        Key::Minus => "Minus",
        Key::Period => "Period",
        Key::Plus => "Plus",
        Key::Equals => "Equal",
        Key::Semicolon => "Semicolon",
        Key::Quote => "Apostrophe",
        Key::Num0 => "0",
        Key::Num1 => "1",
        Key::Num2 => "2",
        Key::Num3 => "3",
        Key::Num4 => "4",
        Key::Num5 => "5",
        Key::Num6 => "6",
        Key::Num7 => "7",
        Key::Num8 => "8",
        Key::Num9 => "9",
        Key::A => "A",
        Key::B => "B",
        Key::C => "C",
        Key::D => "D",
        Key::E => "E",
        Key::F => "F",
        Key::G => "G",
        Key::H => "H",
        Key::I => "I",
        Key::J => "J",
        Key::K => "K",
        Key::L => "L",
        Key::M => "M",
        Key::N => "N",
        Key::O => "O",
        Key::P => "P",
        Key::Q => "Q",
        Key::R => "R",
        Key::S => "S",
        Key::T => "T",
        Key::U => "U",
        Key::V => "V",
        Key::W => "W",
        Key::X => "X",
        Key::Y => "Y",
        Key::Z => "Z",
        Key::F1 => "F1",
        Key::F2 => "F2",
        Key::F3 => "F3",
        Key::F4 => "F4",
        Key::F5 => "F5",
        Key::F6 => "F6",
        Key::F7 => "F7",
        Key::F8 => "F8",
        Key::F9 => "F9",
        Key::F10 => "F10",
        Key::F11 => "F11",
        Key::F12 => "F12",
        Key::F13 => "F13",
        Key::F14 => "F14",
        Key::F15 => "F15",
        Key::F16 => "F16",
        Key::F17 => "F17",
        Key::F18 => "F18",
        Key::F19 => "F19",
        Key::F20 => "F20",
        Key::F21 => "F21",
        Key::F22 => "F22",
        Key::F23 => "F23",
        Key::F24 => "F24",
        Key::F25 => "F25",
        Key::F26 => "F26",
        Key::F27 => "F27",
        Key::F28 => "F28",
        Key::F29 => "F29",
        Key::F30 => "F30",
        Key::F31 => "F31",
        Key::F32 => "F32",
        Key::F33 => "F33",
        Key::F34 => "F34",
        Key::F35 => "F35",
        Key::BrowserBack => "XF86Back",
        Key::BrowserForward => "XF86Forward",
        Key::BrowserRefresh => "XF86Reload",
        Key::BrowserSearch => "XF86Search",
        Key::BrowserHome => "XF86HomePage",
        Key::BrowserFavorites => "XF86Favorites",
        Key::BrowserStop => "XF86Stop",
        Key::MediaPlayPause => "XF86AudioPlay",
        Key::MediaTrackNext => "XF86AudioNext",
        Key::MediaTrackPrevious => "XF86AudioPrev",
        Key::MediaStop => "XF86AudioStop",
        Key::AudioVolumeMute => "XF86AudioMute",
        Key::AudioVolumeDown => "XF86AudioLowerVolume",
        Key::AudioVolumeUp => "XF86AudioRaiseVolume",
        Key::LaunchMail => "XF86Mail",
        Key::LaunchApp1 => "XF86Launch1",
        Key::LaunchApp2 => "XF86Launch2",
        Key::CapsLock => "Caps_Lock",
        Key::NumLock => "Num_Lock",
        Key::ScrollLock => "Scroll_Lock",
        Key::PrintScreen => "Print",
        Key::Pause => "Pause",
        Key::Menu => "Menu",
        Key::Eject => "XF86Eject",
        Key::Help => "Help",
        Key::Power => "XF86PowerOff",
        Key::Sleep => "XF86Sleep",
        Key::Clear => "Clear",
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use std::fs;

    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use umbriel_config_core::store::Store;

    use super::*;
    use crate::app::tests::{managed, settle};

    type Window = Harness<'static, App>;

    fn open_keybinds(config: &str) -> (tempfile::TempDir, Store, Window) {
        let (temp, store, mut ui) = managed(config);
        ui.state_mut().section = "keybinds".into();
        ui.run();
        (temp, store, ui)
    }

    fn binds(ui: &Window) -> &umbriel_config_core::Table {
        ui.state()
            .loaded
            .owned
            .get("keybinds")
            .and_then(Value::as_table)
            .expect("keybinds table")
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_pressing_keys_records_shortcut_and_can_be_typed() {
        let (_temp, store, mut ui) = open_keybinds("[keybinds]\n\"Mod+Q\" = \"window-close\"\n");

        // Record a new shortcut using Mod toggle + pressing K.
        ui.get_by_label("Add shortcut").click();
        ui.run();
        ui.get_by_label("Record new shortcut").click();
        ui.run();
        ui.get_by_label("Mod").click();
        ui.run();
        ui.key_press(egui::Key::K);
        ui.run();
        ui.get_by_label("Add").click();
        ui.run();
        assert_eq!(binds(&ui).get("Mod+K"), Some(&Value::from("overview-open")));

        // Record on an existing shortcut using held Ctrl+Shift+R.
        ui.get_by_label("Record shortcut for Mod+K").click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::R);
        ui.run();
        assert!(binds(&ui).get("Mod+K").is_none());
        assert_eq!(
            binds(&ui).get("Ctrl+Shift+R"),
            Some(&Value::from("overview-open"))
        );

        // Bare Escape cancels recording without changing the chord.
        ui.get_by_label("Record shortcut for Ctrl+Shift+R").click();
        ui.run();
        ui.key_press(egui::Key::Escape);
        ui.run();
        assert!(binds(&ui).get("Ctrl+Shift+R").is_some());

        // Typing directly into the chord text field updates the shortcut and saves cleanly.
        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.value().as_deref() == Some("Ctrl+Shift+R"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("Mod+Return".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();
        assert_eq!(
            binds(&ui).get("Mod+Return"),
            Some(&Value::from("overview-open"))
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        let saved = store.load().unwrap().owned;
        assert_eq!(saved["keybinds"]["Mod+Return"], "overview-open".into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_duplicate_shortcut_is_pointed_out_before_saving() {
        let (_temp, _store, mut ui) = open_keybinds(
            "[keybinds]\n\"Mod+Q\" = \"window-close\"\n\"Mod+F\" = \"window-toggle-fullscreen\"\n",
        );

        // Adding a case-insensitive duplicate points out the conflict before saving.
        ui.get_by_label("Add shortcut").click();
        ui.run();
        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Shortcut"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.event(egui::Event::Text("mod+q".into()));
        ui.run();
        ui.get_by_label("Already used by Mod+Q.");
        ui.get_by_label("Cancel").click();
        ui.run();

        // Renaming Mod+F to Mod+Q points out the conflict without overwriting Mod+Q.
        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.value().as_deref() == Some("Mod+F"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("Mod+Q".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();
        ui.get_by_label("Already used by Mod+Q.");
        assert_eq!(binds(&ui).get("Mod+Q"), Some(&Value::from("window-close")));
        assert_eq!(
            binds(&ui).get("Mod+F"),
            Some(&Value::from("window-toggle-fullscreen"))
        );

        // Pre-existing canonical conflict in TOML is pointed out immediately before saving.
        let (_temp2, _store2, ui2) = open_keybinds(
            "[keybinds]\n\"Shift+Mod+Return\" = \"window-close\"\n\"Mod+Shift+Return\" = \"window-focus-left\"\n",
        );
        ui2.get_by_label("Already used by Mod+Shift+Return.");
        ui2.get_by_label("Already used by Shift+Mod+Return.");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_options_repeat_locked_cooldown_release_and_submaps_can_be_set() {
        let (_temp, store, mut ui) = open_keybinds(
            "[keybinds]\n\"Mod+H\" = \"window-focus-left\"\n\"submap[resize],Escape\" = \"submap reset\"\n",
        );

        // Expand options on Mod+H (first row alphabetically before submap[resize],Escape).
        let toggles: Vec<_> = ui.get_all_by_label("More options").collect();
        toggles[0].click();
        drop(toggles);
        ui.run();

        ui.get_by_label("Repeat while held").click();
        ui.run();
        ui.get_by_label("Allow while locked").click();
        ui.run();
        ui.get_by_label("Allow while inhibited").click();
        ui.run();

        // Set cooldown to 250 ms.
        ui.get_by_role(Role::SpinButton).click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("250".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();

        // Set on-release action.
        ui.get_by_label("Set").click();
        ui.run();

        // Set "Switch to set" to "resize".
        ui.get_by_label("Switch to set").click();
        ui.run();
        ui.get_by_label("resize").click();
        ui.run();

        // Move into submap "resize" via "In shortcut set".
        ui.get_by_label("In shortcut set").click();
        ui.run();
        ui.get_by_label("resize").click();
        ui.run();

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");

        let saved = store.load().unwrap().owned;
        let entry = saved["keybinds"]["submap[resize],Mod+H"]
            .as_table()
            .expect("table entry");
        assert_eq!(entry["action"], "window-focus-left".into());
        assert_eq!(entry["release"], "submap reset".into());
        assert_eq!(entry["repeat"], false.into());
        assert_eq!(entry["allow_when_locked"], true.into());
        assert_eq!(entry["allow_when_inhibited"], true.into());
        assert_eq!(entry["cooldown_ms"], 250.into());
        assert_eq!(entry["submap"], "resize".into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_mouse_buttons_and_wheel_can_be_recorded_and_saved() {
        let (_temp, store, mut ui) = open_keybinds(
            "[keybinds]\n\"Mod+A\" = \"window-close\"\n\"Mod+B\" = \"window-focus-left\"\n",
        );

        // Record Mod+MouseRight on Mod+A.
        ui.get_by_label("Record shortcut for Mod+A").click();
        ui.run();
        ui.get_by_label("Mod").click();
        ui.run();
        let center = ui
            .get_by_label("Press keys, click a mouse button, or scroll here (Esc to cancel)")
            .rect()
            .center();
        ui.event(egui::Event::PointerButton {
            pos: center,
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();
        assert_eq!(
            binds(&ui).get("Mod+MouseRight"),
            Some(&Value::from("window-close"))
        );

        // Record Ctrl+WheelUp on Mod+B.
        ui.get_by_label("Record shortcut for Mod+B").click();
        ui.run();
        let center = ui
            .get_by_label("Press keys, click a mouse button, or scroll here (Esc to cancel)")
            .rect()
            .center();
        ui.event(egui::Event::PointerMoved(center));
        ui.run();
        ui.event(egui::Event::MouseWheel {
            unit: egui::MouseWheelUnit::Line,
            delta: egui::vec2(0.0, 1.0),
            phase: egui::TouchPhase::Move,
            source: egui::MouseWheelSource::Wheel,
            modifiers: egui::Modifiers::CTRL,
        });
        ui.run();
        assert_eq!(
            binds(&ui).get("Ctrl+WheelUp"),
            Some(&Value::from("window-focus-left"))
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        let saved = store.load().unwrap().owned;
        assert_eq!(saved["keybinds"]["Mod+MouseRight"], "window-close".into());
        assert_eq!(
            saved["keybinds"]["Ctrl+WheelUp"],
            "window-focus-left".into()
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_removing_last_shortcut_keeps_empty_keybinds_table() {
        let (_temp, store, mut ui) = open_keybinds("[keybinds]\n\"Mod+Q\" = \"window-close\"\n");

        ui.get_by_label("Remove Mod+Q").click();
        ui.run();
        ui.get_by_label("No shortcuts configured.");

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");

        let file = fs::read_to_string(store.config_dir.join("sections/keybinds.toml")).unwrap();
        assert!(
            file.contains("[keybinds]"),
            "sections/keybinds.toml must keep [keybinds] table: {file}"
        );
        let saved = store.load().unwrap().owned;
        assert_eq!(
            saved.get("keybinds"),
            Some(&Value::Table(umbriel_config_core::Table::new()))
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_every_control_has_a_name() {
        let (_temp, _store, mut ui) = open_keybinds(
            "[keybinds]\n\"Mod+Q\" = { action = \"window-close\", repeat = false }\n",
        );
        ui.get_by_label("More options").click();
        ui.run();
        for node in ui.root().children_recursive() {
            let node = node.accesskit_node();
            let interactive = matches!(
                node.role(),
                Role::Button
                    | Role::CheckBox
                    | Role::ComboBox
                    | Role::Slider
                    | Role::SpinButton
                    | Role::TextInput
            );
            if interactive {
                let named = node.label().is_some_and(|l| !l.trim().is_empty())
                    || node.placeholder().is_some_and(|p| !p.trim().is_empty())
                    || node.labelled_by().next().is_some();
                assert!(named, "control without accessible name: {node:?}");
            }
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_shifted_keys_win_alias_and_external_conflicts_are_pointed_out() {
        // 1. Shifted keys: with Mod+Shift+1 present, recording Shift+1 (reported as
        // Key::Exclamationmark on US layout) on another row points out the conflict.
        let (_temp, _store, mut ui) = open_keybinds(
            "[keybinds]\n\"Mod+Shift+1\" = \"window-close\"\n\"Mod+F\" = \"window-toggle-fullscreen\"\n\"Super+A\" = \"overview-open\"\n",
        );

        ui.get_by_label("Record shortcut for Mod+F").click();
        ui.run();
        ui.get_by_label("Mod").click();
        ui.run();
        ui.event(egui::Event::Key {
            key: egui::Key::Exclamationmark,
            physical_key: Some(egui::Key::Num1),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        });
        ui.run();
        ui.get_by_label("Already used by Mod+Shift+1.");
        assert!(binds(&ui).get("Mod+Shift+Exclam").is_none());
        assert_eq!(
            binds(&ui).get("Mod+F"),
            Some(&Value::from("window-toggle-fullscreen"))
        );

        // Recording an unused shifted symbol records the produced symbol, even when physical_key
        // is a different key on a non-US layout (e.g. French M or German Minus for '?').
        ui.get_by_label("Record shortcut for Mod+F").click();
        ui.run();
        ui.get_by_label("Mod").click();
        ui.run();
        ui.event(egui::Event::Key {
            key: egui::Key::Questionmark,
            physical_key: Some(egui::Key::M),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        });
        ui.run();
        assert_eq!(
            binds(&ui).get("Mod+Shift+Question"),
            Some(&Value::from("window-toggle-fullscreen"))
        );
        assert!(binds(&ui).get("Mod+Shift+M").is_none());

        ui.get_by_label("Record shortcut for Mod+Shift+Question")
            .click();
        ui.run();
        ui.get_by_label("Mod").click();
        ui.run();
        ui.event(egui::Event::Key {
            key: egui::Key::Questionmark,
            physical_key: Some(egui::Key::Minus),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::SHIFT,
        });
        ui.run();
        assert_eq!(
            binds(&ui).get("Mod+Shift+Question"),
            Some(&Value::from("window-toggle-fullscreen"))
        );
        assert!(binds(&ui).get("Mod+Shift+Minus").is_none());

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");

        // 2. Win modifier alias: typing Win+A when Super+A exists points out the conflict.
        ui.get_by_label("Add shortcut").click();
        ui.run();
        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Shortcut"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.event(egui::Event::Text("Win+A".into()));
        ui.run();
        ui.get_by_label("Already used by Super+A.");
        ui.get_by_label("Cancel").click();
        ui.run();

        // 3. External include: recording a chord defined in an external file points out the conflict.
        let ext_dir = tempfile::tempdir().unwrap();
        let ext_file = ext_dir.path().join("external.toml");
        fs::write(&ext_file, "[keybinds]\n\"Mod+Q\" = \"window-close\"\n").unwrap();
        let config = format!(
            "[include.optional]\nfiles = [\"{}\"]\n\n[keybinds]\n\"Mod+F\" = \"window-toggle-fullscreen\"\n",
            ext_file.display()
        );
        let (_temp2, _store2, mut ui2) = open_keybinds(&config);
        assert!(binds(&ui2).get("Mod+Q").is_none());
        assert!(
            ui2.state()
                .loaded
                .effective
                .get("keybinds")
                .and_then(Value::as_table)
                .and_then(|t| t.get("Mod+Q"))
                .is_some()
        );

        ui2.get_by_label("Record shortcut for Mod+F").click();
        ui2.run();
        ui2.get_by_label("Mod").click();
        ui2.run();
        ui2.key_press(egui::Key::Q);
        ui2.run();
        ui2.get_by_label("Already used by Mod+Q.");
        assert_eq!(
            binds(&ui2).get("Mod+F"),
            Some(&Value::from("window-toggle-fullscreen"))
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_mod_key_and_keysym_alias_conflicts_are_pointed_out() {
        // 1. Default mod_key (Super): recording Super+Q when Mod+Q exists points out the conflict.
        let (_temp, _store, mut ui) = open_keybinds(
            "[keybinds]\n\"Mod+Q\" = \"window-close\"\n\"Mod+F\" = \"window-toggle-fullscreen\"\n\"Mod+Prior\" = \"workspace-previous\"\n",
        );

        ui.get_by_label("Record shortcut for Mod+F").click();
        ui.run();
        ui.get_by_label("Super").click();
        ui.run();
        ui.key_press(egui::Key::Q);
        ui.run();
        ui.get_by_label("Already used by Mod+Q.");
        assert!(binds(&ui).get("Super+Q").is_none());
        assert_eq!(
            binds(&ui).get("Mod+F"),
            Some(&Value::from("window-toggle-fullscreen"))
        );
        ui.get_by_label("Cancel").click();
        ui.run();

        // 2. XKB keysym alias: Mod+Page_Up conflicts with Mod+Prior.
        ui.get_by_label("Add shortcut").click();
        ui.run();
        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Shortcut"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.event(egui::Event::Text("Mod+Page_Up".into()));
        ui.run();
        ui.get_by_label("Already used by Mod+Prior.");
        ui.get_by_label("Cancel").click();
        ui.run();

        // 3. Changed general.mod_key = "Alt": Mod+Q conflicts with Alt+Q, not Super+Q.
        let (_temp2, _store2, mut ui2) = open_keybinds(
            "[general]\nmod_key = \"Alt\"\n\n[keybinds]\n\"Mod+Q\" = \"window-close\"\n\"Mod+F\" = \"window-toggle-fullscreen\"\n",
        );

        ui2.get_by_label("Record shortcut for Mod+F").click();
        ui2.run();
        ui2.key_press_modifiers(egui::Modifiers::ALT, egui::Key::Q);
        ui2.run();
        ui2.get_by_label("Already used by Mod+Q.");
        assert!(binds(&ui2).get("Alt+Q").is_none());
        assert_eq!(
            binds(&ui2).get("Mod+F"),
            Some(&Value::from("window-toggle-fullscreen"))
        );

        // Super+Q is distinct when mod_key = "Alt".
        ui2.get_by_label("Record shortcut for Mod+F").click();
        ui2.run();
        ui2.get_by_label("Super").click();
        ui2.run();
        ui2.key_press(egui::Key::Q);
        ui2.run();
        assert_eq!(
            binds(&ui2).get("Super+Q"),
            Some(&Value::from("window-toggle-fullscreen"))
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_clipboard_shortcuts_ctrl_c_x_v_can_be_recorded() {
        use eframe::App as _;

        let (_temp, _store, mut ui) = open_keybinds(
            "[keybinds]\n\"Mod+A\" = \"window-close\"\n\"Mod+B\" = \"window-focus-left\"\n\"Mod+D\" = \"window-focus-right\"\n",
        );

        let key_event = |key: egui::Key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
        };

        // Outside recording, raw_input_hook translates Ctrl+C/X/V for text fields.
        let ctx = ui.ctx.clone();
        let mut raw = egui::RawInput {
            events: vec![
                key_event(egui::Key::C),
                key_event(egui::Key::X),
                key_event(egui::Key::V),
            ],
            ..Default::default()
        };
        ui.state_mut().raw_input_hook(&ctx, &mut raw);
        assert_eq!(raw.events, vec![egui::Event::Copy, egui::Event::Cut]);

        // While recording, raw_input_hook leaves Ctrl+C/X/V as raw Key events so Ctrl+V is
        // recorded even when the clipboard is empty.
        ui.get_by_label("Record shortcut for Mod+A").click();
        ui.run();
        let mut raw = egui::RawInput {
            events: vec![key_event(egui::Key::C)],
            ..Default::default()
        };
        ui.state_mut().raw_input_hook(&ctx, &mut raw);
        assert_eq!(raw.events, vec![key_event(egui::Key::C)]);
        for event in raw.events {
            ui.event(event);
        }
        ui.run();
        assert_eq!(binds(&ui).get("Ctrl+C"), Some(&Value::from("window-close")));

        ui.get_by_label("Record shortcut for Mod+B").click();
        ui.run();
        let mut raw = egui::RawInput {
            events: vec![key_event(egui::Key::X)],
            ..Default::default()
        };
        ui.state_mut().raw_input_hook(&ctx, &mut raw);
        for event in raw.events {
            ui.event(event);
        }
        ui.run();
        assert_eq!(
            binds(&ui).get("Ctrl+X"),
            Some(&Value::from("window-focus-left"))
        );

        ui.get_by_label("Record shortcut for Mod+D").click();
        ui.run();
        let mut raw = egui::RawInput {
            events: vec![key_event(egui::Key::V)],
            ..Default::default()
        };
        ui.state_mut().raw_input_hook(&ctx, &mut raw);
        assert_eq!(raw.events, vec![key_event(egui::Key::V)]);
        for event in raw.events {
            ui.event(event);
        }
        ui.run();
        assert_eq!(
            binds(&ui).get("Ctrl+V"),
            Some(&Value::from("window-focus-right"))
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_options_show_plain_descriptions() {
        let (_temp, _store, mut ui) = open_keybinds("[keybinds]\n\"Mod+Q\" = \"window-close\"\n");
        ui.get_by_label("More options").click();
        ui.run();
        ui.get_by_label("Only use this shortcut while the chosen shortcut set is active.");
        ui.get_by_label("Switch to another shortcut set after this shortcut runs.");
        ui.get_by_label("Run the action again while you keep holding the key.");
        ui.get_by_label("Still run this shortcut when the screen is locked.");
        ui.get_by_label(
            "Still run this shortcut when an app asks to capture all keyboard shortcuts.",
        );
        ui.get_by_label("Wait this long before the shortcut can run again. 0 turns it off.");
        ui.get_by_label("Action to run when you let go of the key.");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_editor_works_when_opened_from_search() {
        let (_temp, _store, mut ui) = managed("[keybinds]\n\"Mod+Q\" = \"window-close\"\n");
        assert_eq!(ui.state().section, "appearance");

        ui.state_mut().search = "keyboard shortcuts".into();
        ui.run();

        // Adding and recording a new shortcut works while opened from search.
        ui.get_by_label("Add shortcut").click();
        ui.run();
        ui.get_by_label("Record new shortcut").click();
        ui.run();
        assert!(ui.state().keybinds.is_recording());
        ui.get_by_label("Mod").click();
        ui.run();
        ui.key_press(egui::Key::K);
        ui.run();
        ui.get_by_label("Add").click();
        ui.run();
        assert_eq!(binds(&ui).get("Mod+K"), Some(&Value::from("overview-open")));

        // Recording on an existing row works from search.
        ui.get_by_label("Record shortcut for Mod+K").click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::R);
        ui.run();
        assert_eq!(
            binds(&ui).get("Ctrl+R"),
            Some(&Value::from("overview-open"))
        );

        // Typing a duplicate chord shows the conflict warning without losing pending state.
        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.value().as_deref() == Some("Ctrl+R"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("Mod+Q".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();
        ui.get_by_label("Already used by Mod+Q.");
        assert_eq!(binds(&ui).get("Mod+Q"), Some(&Value::from("window-close")));

        // Starting recording and then clearing search resets the recorder state.
        ui.get_by_label("Record shortcut for Ctrl+R").click();
        ui.run();
        assert!(ui.state().keybinds.is_recording());
        ui.state_mut().search.clear();
        ui.run();
        assert!(!ui.state().keybinds.is_recording());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_recorded_keys_do_not_trigger_egui_quit_or_zoom() {
        let (_temp, _store, mut ui) = open_keybinds("[keybinds]\n\"Mod+A\" = \"window-close\"\n");
        let ctrl_cmd = egui::Modifiers::CTRL | egui::Modifiers::COMMAND;

        // Recording Ctrl+Q in the new-shortcut form must not send ViewportCommand::Close.
        ui.get_by_label("Add shortcut").click();
        ui.run();
        ui.get_by_label("Record new shortcut").click();
        ui.run();
        ui.event(egui::Event::Key {
            key: egui::Key::Q,
            physical_key: Some(egui::Key::Q),
            pressed: true,
            repeat: false,
            modifiers: ctrl_cmd,
        });
        ui.step();
        let closed = ui.output().viewport_output.values().any(|out| {
            out.commands
                .iter()
                .any(|cmd| matches!(cmd, egui::ViewportCommand::Close))
        });
        assert!(!closed, "recording Ctrl+Q must not close the window");
        ui.run();
        ui.get_by_label("Add").click();
        ui.run();
        assert_eq!(
            binds(&ui).get("Ctrl+Q"),
            Some(&Value::from("overview-open"))
        );

        // Recording Ctrl+Minus, Ctrl+Plus, Ctrl+Equals and Ctrl+0 must not change zoom.
        assert_eq!(ui.ctx.zoom_factor(), 1.0);
        let mut current = "Mod+A";
        for (key, expected) in [
            (egui::Key::Minus, "Ctrl+Minus"),
            (egui::Key::Plus, "Ctrl+Plus"),
            (egui::Key::Equals, "Ctrl+Equal"),
            (egui::Key::Num0, "Ctrl+0"),
        ] {
            ui.get_by_label(&format!("Record shortcut for {current}"))
                .click();
            ui.run();
            ui.event(egui::Event::Key {
                key,
                physical_key: Some(key),
                pressed: true,
                repeat: false,
                modifiers: ctrl_cmd,
            });
            ui.run();
            assert_eq!(binds(&ui).get(expected), Some(&Value::from("window-close")));
            assert_eq!(
                ui.ctx.zoom_factor(),
                1.0,
                "recording {expected} must not change zoom factor"
            );
            current = expected;
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_pending_shortcut_applies_when_conflict_is_resolved() {
        // 1. Removing the conflicting row applies the pending recorded chord and saves it.
        let (_temp, store, mut ui) = open_keybinds(
            "[keybinds]\n\"Mod+Q\" = \"window-close\"\n\"Mod+F\" = \"window-toggle-fullscreen\"\n",
        );

        ui.get_by_label("Record shortcut for Mod+F").click();
        ui.run();
        ui.get_by_label("Mod").click();
        ui.run();
        ui.key_press(egui::Key::Q);
        ui.run();
        ui.get_by_label("Already used by Mod+Q.");
        assert_eq!(
            binds(&ui).get("Mod+F"),
            Some(&Value::from("window-toggle-fullscreen"))
        );

        ui.get_by_label("Remove Mod+Q").click();
        ui.run();
        assert!(ui.query_by_label("Already used by Mod+Q.").is_none());
        let displayed: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Shortcut"))
            .filter_map(|n| n.value())
            .collect();
        assert_eq!(displayed, vec!["Mod+Q"]);
        assert!(binds(&ui).get("Mod+F").is_none());
        assert_eq!(
            binds(&ui).get("Mod+Q"),
            Some(&Value::from("window-toggle-fullscreen"))
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        let saved = store.load().unwrap().owned;
        let saved_binds = saved["keybinds"].as_table().expect("keybinds table");
        assert_eq!(saved_binds.len(), 1);
        assert_eq!(
            saved_binds.get("Mod+Q"),
            Some(&Value::from("window-toggle-fullscreen"))
        );
        assert!(saved_binds.get("Mod+F").is_none());

        // 2. Renaming the conflicting row to another shortcut applies the pending typed chord.
        let (_temp2, store2, mut ui2) = open_keybinds(
            "[keybinds]\n\"Mod+Q\" = \"window-close\"\n\"Mod+F\" = \"window-toggle-fullscreen\"\n",
        );

        let inputs: Vec<_> = ui2
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.value().as_deref() == Some("Mod+F"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui2.run();
        ui2.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui2.event(egui::Event::Text("Mod+Q".into()));
        ui2.run();
        ui2.key_press(egui::Key::Enter);
        ui2.run();
        ui2.get_by_label("Already used by Mod+Q.");

        ui2.get_by_label("Record shortcut for Mod+Q").click();
        ui2.run();
        ui2.get_by_label("Mod").click();
        ui2.run();
        ui2.key_press(egui::Key::W);
        ui2.run();
        assert!(ui2.query_by_label("Already used by Mod+Q.").is_none());
        let mut displayed2: Vec<_> = ui2
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Shortcut"))
            .filter_map(|n| n.value())
            .collect();
        displayed2.sort();
        assert_eq!(displayed2, vec!["Mod+Q", "Mod+W"]);

        ui2.get_by_label("Save").click();
        settle(&mut ui2);
        ui2.get_by_label("Saved.");
        let saved2 = store2.load().unwrap().owned;
        let saved_binds2 = saved2["keybinds"].as_table().expect("keybinds table");
        assert_eq!(saved_binds2.len(), 2);
        assert_eq!(
            saved_binds2.get("Mod+Q"),
            Some(&Value::from("window-toggle-fullscreen"))
        );
        assert_eq!(
            saved_binds2.get("Mod+W"),
            Some(&Value::from("window-close"))
        );
        assert!(saved_binds2.get("Mod+F").is_none());

        // 3. When two rows wait on the same shortcut, removing it applies only one and keeps the
        // other's conflict warning instead of overwriting.
        let (_temp3, store3, mut ui3) = open_keybinds(
            "[keybinds]\n\"Mod+A\" = \"window-focus-left\"\n\"Mod+B\" = \"window-focus-right\"\n\"Mod+Q\" = \"window-close\"\n",
        );

        for row in ["Mod+A", "Mod+B"] {
            ui3.get_by_label(&format!("Record shortcut for {row}"))
                .click();
            ui3.run();
            ui3.get_by_label("Mod").click();
            ui3.run();
            ui3.key_press(egui::Key::Q);
            ui3.run();
        }
        ui3.get_by_label("Remove Mod+Q").click();
        ui3.run();
        ui3.get_by_label("Already used by Mod+Q.");
        assert_eq!(
            binds(&ui3).get("Mod+Q"),
            Some(&Value::from("window-focus-left"))
        );
        assert_eq!(
            binds(&ui3).get("Mod+B"),
            Some(&Value::from("window-focus-right"))
        );
        assert!(binds(&ui3).get("Mod+A").is_none());

        ui3.get_by_label("Save").click();
        settle(&mut ui3);
        ui3.get_by_label("Saved.");
        let saved3 = store3.load().unwrap().owned;
        let saved_binds3 = saved3["keybinds"].as_table().expect("keybinds table");
        assert_eq!(saved_binds3.len(), 2);
        assert_eq!(
            saved_binds3.get("Mod+Q"),
            Some(&Value::from("window-focus-left"))
        );
        assert_eq!(
            saved_binds3.get("Mod+B"),
            Some(&Value::from("window-focus-right"))
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn key02_recording_tracks_row_renames_and_clears_when_filtered_out() {
        use eframe::App as _;

        // 1. Typing a new chord without pressing Enter, then clicking "Record" on the same row,
        // keeps the recorder active on the renamed row and records the next key press.
        let (_temp, _store, mut ui) = open_keybinds("[keybinds]\n\"Mod+F\" = \"window-close\"\n");

        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.value().as_deref() == Some("Mod+F"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("Mod+G".into()));
        ui.run();

        ui.get_by_label("Record shortcut for Mod+F").click();
        ui.run();
        assert_eq!(binds(&ui).get("Mod+G"), Some(&Value::from("window-close")));
        assert!(binds(&ui).get("Mod+F").is_none());
        assert!(ui.state().keybinds.is_recording());
        ui.get_by_label("Press keys, click a mouse button, or scroll here (Esc to cancel)");

        ui.key_press(egui::Key::K);
        ui.run();
        assert_eq!(binds(&ui).get("K"), Some(&Value::from("window-close")));
        assert!(binds(&ui).get("Mod+G").is_none());
        assert!(!ui.state().keybinds.is_recording());

        // 2. Changing "In shortcut set" while recording migrates the recorder to the renamed row.
        let (_temp2, _store2, mut ui2) = open_keybinds(
            "[keybinds]\n\"Mod+F\" = \"window-close\"\n\"submap[resize],Mod+H\" = \"window-focus-left\"\n",
        );

        let toggles: Vec<_> = ui2.get_all_by_label("More options").collect();
        toggles[0].click();
        drop(toggles);
        ui2.run();
        ui2.get_by_label("Record shortcut for Mod+F").click();
        ui2.run();
        assert!(ui2.state().keybinds.is_recording());

        ui2.get_by_label("In shortcut set").click();
        ui2.run();
        ui2.get_by_label("resize").click();
        ui2.run();
        assert_eq!(
            binds(&ui2).get("submap[resize],Mod+F"),
            Some(&Value::from("window-close"))
        );
        assert!(ui2.state().keybinds.is_recording());
        ui2.get_by_label("Press keys, click a mouse button, or scroll here (Esc to cancel)");

        ui2.key_press(egui::Key::K);
        ui2.run();
        assert_eq!(
            binds(&ui2).get("submap[resize],K"),
            Some(&Value::from("window-close"))
        );
        assert!(binds(&ui2).get("submap[resize],Mod+F").is_none());
        assert!(!ui2.state().keybinds.is_recording());

        // 3. Filtering out the row being recorded clears recording so clipboard shortcuts keep
        // working, both when other rows remain visible and when no rows match.
        let (_temp3, _store3, mut ui3) = open_keybinds(
            "[keybinds]\n\"Mod+F\" = \"window-close\"\n\"Mod+Q\" = \"window-focus-left\"\n",
        );
        let key_event = |key: egui::Key| egui::Event::Key {
            key,
            physical_key: Some(key),
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::CTRL | egui::Modifiers::COMMAND,
        };
        let ctx = ui3.ctx.clone();

        ui3.get_by_label("Record shortcut for Mod+F").click();
        ui3.run();
        assert!(ui3.state().keybinds.is_recording());

        ui3.state_mut().keybinds.filter = "Mod+Q".into();
        ui3.run();
        assert!(
            ui3.query_by_label("Press keys, click a mouse button, or scroll here (Esc to cancel)")
                .is_none()
        );
        assert!(!ui3.state().keybinds.is_recording());
        let mut raw = egui::RawInput {
            events: vec![key_event(egui::Key::C), key_event(egui::Key::X)],
            ..Default::default()
        };
        ui3.state_mut().raw_input_hook(&ctx, &mut raw);
        assert_eq!(raw.events, vec![egui::Event::Copy, egui::Event::Cut]);

        // Also check when filtering hides every row.
        ui3.get_by_label("Record shortcut for Mod+Q").click();
        ui3.run();
        assert!(ui3.state().keybinds.is_recording());

        ui3.state_mut().keybinds.filter = "no-such-shortcut".into();
        ui3.run();
        assert!(!ui3.state().keybinds.is_recording());
        let mut raw = egui::RawInput {
            events: vec![key_event(egui::Key::C)],
            ..Default::default()
        };
        ui3.state_mut().raw_input_hook(&ctx, &mut raw);
        assert_eq!(raw.events, vec![egui::Event::Copy]);

        // Clearing the filter does not silently re-enable the cleared recording.
        ui3.state_mut().keybinds.filter.clear();
        ui3.run();
        assert!(!ui3.state().keybinds.is_recording());
    }
}
