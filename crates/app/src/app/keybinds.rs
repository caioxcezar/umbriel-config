//! Keyboard and pointer shortcuts editor (UI-003).

use std::collections::{BTreeMap, BTreeSet};

use eframe::egui::collapsing_header::paint_default_icon;
use eframe::egui::text::LayoutJob;
use eframe::egui::{self, FontSelection, RichText, Sense, TextStyle, vec2};
use umbriel_config_core::Value;
use umbriel_config_core::keybinds::{self, Bind, Defaults, Modifier};
use umbriel_config_core::schema::Opt;

use crate::control::action::{Summary, forget_pending_of, move_pending, summary};
use crate::control::{Field, Known, number_box};

use super::recorder::{self, Outcome, Recording};
use super::{App, leave_field};

const NEW_ACTION: &str = "keybinds.new.action";
const PADDING: f32 = 6.0;
const ARROW: f32 = 10.0;

/// How wide the keys in the list are at least, and at most as a share of the row.
const KEYS: (f32, f32) = (120.0, 0.4);

/// The shortcut whose editor is shown.
#[derive(Clone)]
struct Open {
    chord: String,
    /// It stays in this group while it is open, or else choosing an action would move it away.
    group: Option<String>,
}

/// A shortcut in the list.
struct Listed {
    chord: String,
    value: Value,
    action: Summary,
    /// Its options that are not the default.
    options: String,
    /// Umbriel's name of the group. `None` for actions this app cannot read.
    group: Option<String>,
}

#[derive(Default)]
pub(crate) struct State {
    filter: String,
    open: Option<Open>,
    /// What to show instead of `open` as soon as no edit is unfinished.
    next: Option<Option<Open>>,
    /// Shortcuts whose further options are shown.
    expanded: BTreeSet<String>,
    adding: Option<NewShortcut>,
    recording: Option<Recording<RecordTarget>>,
    /// Conflicting or invalid chord edits kept out of `loaded.owned` so nothing is overwritten.
    pending_chords: BTreeMap<String, String>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        self.adding = None;
        self.recording = None;
        self.pending_chords.clear();
    }

    /// Closes the editor too, because undone keys may belong to another shortcut now.
    pub(crate) fn discard(&mut self) {
        self.reset();
        self.open = None;
        self.next = None;
        self.expanded.clear();
    }

    /// Forgets shortcuts that no longer exist, or else a new one with the same keys would be
    /// taken for them.
    fn forget_missing(&mut self, exists: impl Fn(&str) -> bool) {
        self.open.take_if(|open| !exists(&open.chord));
        self.next
            .take_if(|next| next.as_ref().is_some_and(|open| !exists(&open.chord)));
        self.expanded.retain(|chord| exists(chord));
        self.pending_chords.retain(|chord, _| exists(chord));
    }

    pub(crate) fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    fn is_open(&self, chord: &str) -> bool {
        self.open.as_ref().is_some_and(|open| open.chord == chord)
    }

    /// Follows a shortcut to its new keys.
    fn renamed(&mut self, ctx: &egui::Context, old: &str, new: &str) {
        for (old, new) in action_keys(old).iter().zip(&action_keys(new)) {
            move_pending(ctx, old, new);
        }
        if self.expanded.remove(old) {
            self.expanded.insert(new.to_owned());
        }
        let next = self.next.iter_mut().flatten();
        for open in self.open.iter_mut().chain(next) {
            if open.chord == old {
                open.chord = new.to_owned();
            }
        }
        if let Some(rec) = self.recording.as_mut()
            && rec.target == RecordTarget::Existing(old.to_owned())
        {
            rec.target = RecordTarget::Existing(new.to_owned());
        }
    }
}

/// The names of a shortcut's action pickers, on press and on release.
fn action_keys(chord: &str) -> [String; 2] {
    [
        format!("keybinds.action.{chord}"),
        format!("keybinds.release.{chord}"),
    ]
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

impl App {
    pub(super) fn keybinds(&mut self, ui: &mut egui::Ui, opt: &Opt, known: &Known) {
        if self.finish {
            self.keybinds.reset();
        }
        let table = self.loaded.owned.get("keybinds").and_then(Value::as_table);
        self.keybinds
            .forget_missing(|chord| table.is_some_and(|table| table.contains_key(chord)));
        let editable = self.editable();
        let defaults = Defaults::from_schema(&self.schema);
        let external_chords = self.external_chords();
        let mod_key = keybinds::mod_key(&self.loaded.owned, &self.saved, &self.loaded.effective);
        if editable && self.resolve_pending_chords(ui.ctx(), &external_chords, mod_key) {
            ui.ctx().request_repaint();
        }

        ui.label(self.text.get("shortcuts-help"));
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(editable && self.keybinds.adding.is_none(), |ui| {
                if ui.button(self.text.get("shortcuts-add")).clicked() {
                    // The last form may have been left with an unfinished choice.
                    forget_pending_of(ui.ctx(), NEW_ACTION);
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

        let listed = self.listed(entries, &defaults, known, &words);
        let mut editor_shown = false;
        if listed.is_empty() {
            if owned_empty {
                ui.weak(self.text.get("shortcuts-empty"));
            } else {
                ui.weak(self.text.get("nothing-found"));
            }
        } else {
            let keys_width = keys_width(ui, &listed);
            let grouped = listed.iter().any(|entry| entry.group.is_some());
            let mut group = None;
            for entry in &listed {
                if grouped && group != Some(&entry.group) {
                    group = Some(&entry.group);
                    let name = self.group_name(entry);
                    ui.add_space(8.0);
                    ui.label(RichText::new(name).strong());
                }
                self.shortcut_line(
                    ui,
                    entry,
                    keys_width,
                    editable,
                    &all_chords,
                    &existing_conflicts,
                    mod_key,
                );
                if self.keybinds.is_open(&entry.chord) {
                    editor_shown = true;
                    ui.indent(("keybinds.editor", &entry.chord), |ui| {
                        self.shortcut_editor(
                            ui,
                            opt,
                            known,
                            &defaults,
                            editable,
                            &entry.chord,
                            &entry.value,
                            &all_chords,
                            &existing_conflicts,
                            mod_key,
                        );
                    });
                    ui.add_space(8.0);
                }
            }

            if editable && self.resolve_pending_chords(ui.ctx(), &external_chords, mod_key) {
                ui.ctx().request_repaint();
            }
        }

        if !self.unfinished.get()
            && let Some(next) = self.keybinds.next.take()
        {
            self.keybinds.open = next;
            ui.ctx().request_repaint();
        }
        self.prune_hidden_recording(editable, editor_shown);
    }

    /// The shortcuts that match the filter, sorted by group in the order of the action picker.
    fn listed(
        &self,
        entries: Vec<(String, Value)>,
        defaults: &Defaults,
        known: &Known,
        words: &[&str],
    ) -> Vec<Listed> {
        let entries = entries.into_iter().map(|(chord, value)| {
            let bind = Bind::from_value(&value, defaults);
            let action = bind.action.as_ref().or(bind.release.as_ref());
            let action = summary(&self.text, known, action.map_or("", String::as_str));
            let in_submap = keybinds::split_submap(&chord).0;
            let options = self.option_summary(in_submap, &bind, defaults);
            let options = self.text.list(&options);
            let open = self.keybinds.open.as_ref().filter(|o| o.chord == chord);
            let group = open.map_or_else(|| action.group.clone(), |open| open.group.clone());
            Listed {
                chord,
                value,
                action,
                options,
                group,
            }
        });
        let mut listed: Vec<_> = entries
            .filter(|entry| self.matches_filter(entry, defaults, words))
            .collect();
        let order = known.action_groups();
        listed.sort_by_key(|entry| {
            let place = |group| order.iter().position(|known| *known == group);
            entry.group.as_deref().and_then(place).unwrap_or(usize::MAX)
        });
        listed
    }

    fn group_name(&self, entry: &Listed) -> String {
        entry.group.as_ref().map_or_else(
            || self.text.get("shortcuts-group-other"),
            |group| self.text.action_group(group),
        )
    }

    /// Finds the words people see as well as those in the configuration.
    fn matches_filter(&self, entry: &Listed, defaults: &Defaults, words: &[&str]) -> bool {
        if words.is_empty() {
            return true;
        }
        let bind = Bind::from_value(&entry.value, defaults);
        let haystack = [
            entry.chord.as_str(),
            bind.action.as_deref().unwrap_or_default(),
            bind.release.as_deref().unwrap_or_default(),
            &bind.submap,
            &entry.action.name,
            &entry.action.details,
            &entry.options,
            &self.group_name(entry),
        ]
        .join(" ")
        .to_lowercase();
        words.iter().all(|word| haystack.contains(word))
    }

    /// Clears any active recording whose target is no longer editable or visible (for example,
    /// because the row was filtered out), so clipboard shortcuts are not left disabled with no
    /// recorder on screen.
    fn prune_hidden_recording(&mut self, editable: bool, editor_shown: bool) {
        let Some(rec) = self.keybinds.recording.as_ref() else {
            return;
        };
        let visible = editable
            && match &rec.target {
                RecordTarget::New => self.keybinds.adding.is_some(),
                RecordTarget::Existing(chord) => editor_shown && self.keybinds.is_open(chord),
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
    fn resolve_pending_chords(
        &mut self,
        ctx: &egui::Context,
        external_chords: &[String],
        mod_key: Modifier,
    ) -> bool {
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
                    self.keybinds.renamed(ctx, &chord, candidate);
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
                        self.keybinds.recording = Some(Recording::start(RecordTarget::New));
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
                    full_name: None,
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
                        key: NEW_ACTION,
                        label: action_label,
                        text: &self.text,
                        known,
                        monitor: None,
                        finish: self.finish,
                        unfinished: &self.unfinished,
                        full_name: None,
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
            self.ensure_action_effect_included(&action);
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

    /// The keys of a shortcut and what they do, on one line that opens and closes its editor.
    #[allow(clippy::too_many_arguments)]
    fn shortcut_line(
        &mut self,
        ui: &mut egui::Ui,
        entry: &Listed,
        keys_width: f32,
        editable: bool,
        all_chords: &[String],
        existing_conflicts: &BTreeMap<String, Vec<String>>,
        mod_key: Modifier,
    ) {
        let chord = &entry.chord;
        let keys = keybinds::split_submap(chord).1;
        let action = &entry.action;
        let variables = [("chord", chord.as_str()), ("action", &action.name)];
        let spoken = self.text.with("shortcut-row-name", &variables);
        let open = self.keybinds.is_open(chord);

        let button = ui
            .push_id(("keybinds.line", chord), |ui| {
                line(ui, keys, action, &entry.options, &spoken, keys_width, open)
            })
            .inner;
        if button.clicked() {
            leave_field(&button);
            self.keybinds.next = Some((!open).then(|| Open {
                chord: chord.clone(),
                group: entry.group.clone(),
            }));
            ui.ctx().request_repaint();
        }
        let warn = self.keybinds.pending_chords.contains_key(chord)
            || existing_conflicts.contains_key(chord);
        if warn && !open {
            ui.add_enabled_ui(editable, |ui| {
                self.chord_warning(ui, chord, all_chords, existing_conflicts, mod_key);
            });
        }
    }

    /// Says when an edit of the keys is not used yet, or when other shortcuts have the same keys.
    fn chord_warning(
        &mut self,
        ui: &mut egui::Ui,
        chord: &str,
        all_chords: &[String],
        existing_conflicts: &BTreeMap<String, Vec<String>>,
        mod_key: Modifier,
    ) {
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
    }

    #[allow(clippy::too_many_arguments)]
    fn shortcut_editor(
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
        let [action_key, release_key] = action_keys(chord);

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
                    full_name: None,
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
                        self.keybinds.recording = Some(Recording::start(target.clone()));
                    }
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
            self.chord_warning(ui, chord, all_chords, existing_conflicts, mod_key);

            // Press action picker (UI-004). Its name is above it, so that it always fits.
            let action_label = ui.label(self.text.get("shortcut-action")).id;
            ui.horizontal_top(|ui| {
                let field = Field {
                    opt,
                    key: &action_key,
                    label: action_label,
                    text: &self.text,
                    known,
                    monitor: None,
                    finish: self.finish,
                    unfinished: &self.unfinished,
                    full_name: None,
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
            });

            ui.horizontal_wrapped(|ui| {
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

            if self.keybinds.expanded.contains(chord) {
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
                            full_name: None,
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
                            full_name: None,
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
                            full_name: None,
                        };
                        let range = defaults.cooldown_min..=defaults.cooldown_max;
                        let unit = self.text.get("shortcut-cooldown-unit");
                        let dragged = field.draft(ui, "bar", bind.cooldown_ms, |ui, n| {
                            ui.add(
                                egui::Slider::new(n, range.clone())
                                    .logarithmic(true)
                                    .clamping(egui::SliderClamping::Edits)
                                    .show_value(false)
                                    .trailing_fill(true),
                            )
                        });
                        let typed = field.draft(ui, "box", bind.cooldown_ms, |ui, n| {
                            let range = *range.start() as f64..=*range.end() as f64;
                            number_box(ui, n, range, |number| number.suffix(unit))
                        });
                        if let Some(ms) = dragged.or(typed) {
                            bind.cooldown_ms = ms;
                        }
                    });
                    ui.weak(self.text.get("shortcut-cooldown-description"));

                    // On release action (UI-004).
                    ui.horizontal_wrapped(|ui| {
                        let label = ui.label(self.text.get("shortcut-release")).id;
                        let field = Field {
                            opt,
                            key: &release_key,
                            label,
                            text: &self.text,
                            known,
                            monitor: None,
                            finish: self.finish,
                            unfinished: &self.unfinished,
                            full_name: None,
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
            for key in [&action_key, &release_key] {
                forget_pending_of(ui.ctx(), key);
            }
            // Now, because another shortcut that waits for these keys gets them in this frame.
            self.keybinds.open = None;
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
            if bind.action != original_bind.action
                && let Some(action) = &bind.action
            {
                self.ensure_action_effect_included(action);
            }
            if bind.release != original_bind.release
                && let Some(release) = &bind.release
            {
                self.ensure_action_effect_included(release);
            }
            keybinds::set(&mut self.loaded.owned, chord, &bind, defaults);
        }

        if let Some(new_chord) = new_full_chord
            && keybinds::rename(&mut self.loaded.owned, chord, &new_chord, mod_key)
        {
            self.keybinds.renamed(ui.ctx(), chord, &new_chord);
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
        let rec = self
            .keybinds
            .recording
            .as_mut()
            .filter(|r| &r.target == target)?;

        match recorder::show(ui, &self.text, rec, true) {
            Outcome::Captured(chord) => {
                self.keybinds.recording = None;
                Some(chord)
            }
            Outcome::Cancelled => {
                self.keybinds.recording = None;
                None
            }
            Outcome::Active => None,
        }
    }
}

/// The same for all rows, so that the actions stand below each other.
fn keys_width(ui: &egui::Ui, listed: &[Listed]) -> f32 {
    let font = TextStyle::Monospace.resolve(ui.style());
    let widths = listed.iter().map(|entry| {
        let keys = keybinds::split_submap(&entry.chord).1.to_owned();
        let color = egui::Color32::PLACEHOLDER;
        let galley = ui.painter().layout_no_wrap(keys, font.clone(), color);
        galley.size().x
    });
    let most = (ui.available_width() * KEYS.1).max(KEYS.0);
    widths.fold(KEYS.0, f32::max).min(most)
}

fn line(
    ui: &mut egui::Ui,
    keys: &str,
    action: &Summary,
    options: &str,
    spoken: &str,
    keys_width: f32,
    open: bool,
) -> egui::Response {
    let width = ui.available_width();
    let indent = PADDING + ARROW + PADDING;
    let action_at = indent + keys_width + 2.0 * PADDING;
    let lay_out = |parts: Vec<RichText>, width: f32, rows: usize| {
        let mut job = LayoutJob::default();
        for part in parts {
            let align = egui::Align::Center;
            part.append_to(&mut job, ui.style(), FontSelection::Default, align);
        }
        job.wrap.max_width = width.max(40.0);
        job.wrap.max_rows = rows;
        ui.painter().layout_job(job)
    };
    let room = width - action_at - PADDING;
    let color = ui.visuals().text_color();
    let weak = ui.visuals().weak_text_color();
    let keys = RichText::new(keys)
        .monospace()
        .color(ui.visuals().strong_text_color());
    let keys = lay_out(vec![keys], keys_width, usize::MAX);
    let mut what = vec![RichText::new(&action.name).color(color)];
    if !action.details.is_empty() {
        what.push(RichText::new(format!("   {}", action.details)).color(weak));
    }
    // A command can be very long. The editor shows all of it.
    let what = lay_out(what, room, 2);
    let options = (!options.is_empty()).then(|| {
        let options = RichText::new(options).small().color(weak);
        lay_out(vec![options], room, usize::MAX)
    });

    let below = options.as_ref().map_or(0.0, |options| options.size().y);
    let height = keys.size().y.max(what.size().y + below) + 2.0 * PADDING;
    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), spoken)
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        let shown = [
            Some(action.details.as_str()),
            options.as_ref().map(|options| options.text()),
        ];
        let shown: Vec<_> = shown
            .into_iter()
            .flatten()
            .filter(|t| !t.is_empty())
            .collect();
        if !shown.is_empty() {
            node.set_description(shown.join("\n"));
        }
        node.set_expanded(open);
    });

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        if open || response.hovered() || response.has_focus() {
            ui.painter()
                .rect_filled(rect, visuals.corner_radius, visuals.weak_bg_fill);
        }
        if response.has_focus() {
            let stroke = ui.visuals().selection.stroke;
            let inside = egui::StrokeKind::Inside;
            ui.painter()
                .rect_stroke(rect, visuals.corner_radius, stroke, inside);
        }
        let middle = rect.min + vec2(PADDING + ARROW / 2.0, PADDING + what.rows[0].height() / 2.0);
        let arrow = egui::Rect::from_center_size(middle, egui::Vec2::splat(ARROW));
        let arrow = response.clone().with_new_rect(arrow);
        paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &arrow);
        ui.painter()
            .galley(rect.min + vec2(indent, PADDING), keys, color);
        let at = rect.min + vec2(action_at, PADDING);
        let options_at = at + vec2(0.0, what.size().y);
        ui.painter().galley(at, what, color);
        if let Some(options) = options {
            ui.painter().galley(options_at, options, weak);
        }
    }
    response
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

    /// Shows the editor of a shortcut.
    fn open_row(ui: &mut Window, chord: &str) {
        if ui.state().keybinds.is_open(chord) {
            return;
        }
        ui.get_by_label_contains(&format!("{chord}: ")).click();
        ui.run();
        assert!(ui.state().keybinds.is_open(chord), "{chord}");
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
        open_row(&mut ui, "Mod+K");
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
        open_row(&mut ui, "Ctrl+Shift+R");
        ui.get_by_label("Record shortcut for Ctrl+Shift+R").click();
        ui.run();
        ui.key_press(egui::Key::Escape);
        ui.run();
        assert!(binds(&ui).get("Ctrl+Shift+R").is_some());

        // Typing directly into the chord text field updates the shortcut and saves cleanly.
        open_row(&mut ui, "Ctrl+Shift+R");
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
        open_row(&mut ui, "Mod+F");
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
        open_row(&mut ui, "Mod+H");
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
        open_row(&mut ui, "Mod+A");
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
        open_row(&mut ui, "Mod+B");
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

        open_row(&mut ui, "Mod+Q");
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
        open_row(&mut ui, "Mod+Q");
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

        open_row(&mut ui, "Mod+F");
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
        open_row(&mut ui, "Mod+F");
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

        open_row(&mut ui, "Mod+Shift+Question");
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

        open_row(&mut ui2, "Mod+F");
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

        open_row(&mut ui, "Mod+F");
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

        open_row(&mut ui2, "Mod+F");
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
        open_row(&mut ui2, "Mod+F");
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
        open_row(&mut ui, "Mod+A");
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

        open_row(&mut ui, "Mod+B");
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

        open_row(&mut ui, "Mod+D");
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
        open_row(&mut ui, "Mod+Q");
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
        open_row(&mut ui, "Mod+K");
        ui.get_by_label("Record shortcut for Mod+K").click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::CTRL, egui::Key::R);
        ui.run();
        assert_eq!(
            binds(&ui).get("Ctrl+R"),
            Some(&Value::from("overview-open"))
        );

        // Typing a duplicate chord shows the conflict warning without losing pending state.
        open_row(&mut ui, "Ctrl+R");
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
        open_row(&mut ui, "Ctrl+R");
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
            open_row(&mut ui, current);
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

        open_row(&mut ui, "Mod+F");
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

        open_row(&mut ui, "Mod+Q");
        ui.get_by_label("Remove Mod+Q").click();
        ui.run();
        assert!(ui.query_by_label("Already used by Mod+Q.").is_none());
        // "Remove" closed the editor. It does not go on with the shortcut that got the keys.
        assert!(ui.query_by_label("Remove Mod+Q").is_none());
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

        open_row(&mut ui2, "Mod+F");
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

        open_row(&mut ui2, "Mod+Q");
        ui2.get_by_label("Record shortcut for Mod+Q").click();
        ui2.run();
        ui2.get_by_label("Mod").click();
        ui2.run();
        ui2.key_press(egui::Key::W);
        ui2.run();
        assert!(ui2.query_by_label("Already used by Mod+Q.").is_none());
        let displayed2: Vec<_> = ui2
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Shortcut"))
            .filter_map(|n| n.value())
            .collect();
        assert_eq!(displayed2, vec!["Mod+W"]);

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
            open_row(&mut ui3, row);
            ui3.get_by_label(&format!("Record shortcut for {row}"))
                .click();
            ui3.run();
            ui3.get_by_label("Mod").click();
            ui3.run();
            ui3.key_press(egui::Key::Q);
            ui3.run();
        }
        open_row(&mut ui3, "Mod+Q");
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

        open_row(&mut ui, "Mod+F");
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

        open_row(&mut ui, "Mod+F");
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

        open_row(&mut ui2, "Mod+F");
        let toggles: Vec<_> = ui2.get_all_by_label("More options").collect();
        toggles[0].click();
        drop(toggles);
        ui2.run();
        open_row(&mut ui2, "Mod+F");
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

        open_row(&mut ui3, "Mod+F");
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
        open_row(&mut ui3, "Mod+Q");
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

    const MANY: &str = "[keybinds]\n\
        \"Mod+Return\" = { action = \"spawn kitty --title Notes\", repeat = false }\n\
        \"Mod+Left\" = \"window-focus-left\"\n\
        \"Mod+Q\" = \"window-close\"\n\
        \"Mod+Right\" = \"window-focus-right\"\n\
        \"Mod+Z\" = \"from-the-future 1\"\n";

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_list_shows_one_line_per_shortcut_in_groups() {
        let (_temp, _store, ui) = open_keybinds(MANY);
        // Only the search fields: no editor is open.
        assert_eq!(ui.query_all_by_role(Role::TextInput).count(), 2);
        assert_eq!(ui.query_all_by_role(Role::ComboBox).count(), 0);
        assert!(ui.query_by_label("Remove Mod+Q").is_none());

        let program = ui.get_by_label("Mod+Return: Run a program");
        let description = program.accesskit_node().description().unwrap();
        assert_eq!(description, "kitty --title Notes\nNo repeat");

        let top = |label: &str| ui.get_by_label(label).rect().top();
        let order = [
            "Apps",
            "Mod+Return: Run a program",
            "Focus",
            "Mod+Left: Focus the window on the left",
            "Mod+Right: Focus the window on the right",
            "Mod+Q: Close a window",
            "Other",
            "Mod+Z: Written as text",
        ];
        assert!(order.map(top).is_sorted(), "{:?}", order.map(top));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_one_editor_is_open_at_a_time_and_keeps_edits() {
        let (_temp, _store, mut ui) = open_keybinds(MANY);
        open_row(&mut ui, "Mod+Left");
        ui.get_by_label("Remove Mod+Left");

        // An edit that was not finished is used when another shortcut is opened.
        ui.get_by_role_and_label(Role::TextInput, "Shortcut")
            .click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("Mod+H".into()));
        ui.run();
        ui.get_by_label("Mod+Q: Close a window").click_accesskit();
        ui.run();
        assert!(binds(&ui).get("Mod+H").is_some());
        assert!(binds(&ui).get("Mod+Left").is_none());
        assert!(ui.query_by_label("Remove Mod+H").is_none());
        ui.get_by_label("Remove Mod+Q");

        // The same line closes it.
        ui.get_by_label("Mod+Q: Close a window").click();
        ui.run();
        assert!(ui.query_by_label("Remove Mod+Q").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_open_shortcut_stays_in_place_when_its_action_changes() {
        let (_temp, _store, mut ui) = open_keybinds(MANY);
        open_row(&mut ui, "Mod+Return");
        let owned = &mut ui.state_mut().loaded.owned;
        keybinds::set(
            owned,
            "Mod+Return",
            &Bind::new("window-focus-up", &Defaults::default()),
            &Defaults::default(),
        );
        ui.run();
        let row = "Mod+Return: Focus the window above";
        let top = |ui: &Window, label: &str| ui.get_by_label(label).rect().top();
        assert!(top(&ui, row) < top(&ui, "Focus"));
        ui.get_by_label(row).click();
        ui.run();
        assert!(top(&ui, row) > top(&ui, "Focus"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_filter_finds_the_words_on_screen() {
        let (_temp, _store, mut ui) = open_keybinds(MANY);
        let filters = [
            ("on the left", 1),
            ("focus", 2),
            ("KITTY", 1),
            ("mod+", 5),
            ("no repeat", 1),
            ("other", 1),
        ];
        for (filter, count) in filters {
            ui.state_mut().keybinds.filter = filter.into();
            ui.run();
            let rows = ui.query_all_by_label_contains("Mod+").count();
            assert_eq!(rows, count, "{filter}");
        }

        // All that a line says about its options is found.
        let (_temp, _store, mut ui) = open_keybinds(
            "[keybinds]\n\
             \"Mod+A\" = { action = \"window-close\", allow_when_locked = true }\n\
             \"Mod+B\" = { action = \"window-close\", allow_when_inhibited = true }\n\
             \"Mod+C\" = { action = \"window-close\", cooldown_ms = 250 }\n\
             \"Mod+D\" = { action = \"window-close\", release = \"overview-open\" }\n\
             \"Mod+E\" = { action = \"window-close\", submap = \"move\" }\n\
             \"Mod+F\" = \"window-close\"\n\
             \"submap[resize],Mod+G\" = { action = \"window-close\", submap = \"reset\" }\n",
        );
        for (filter, chord) in [
            ("While locked", "Mod+A"),
            ("While inhibited", "Mod+B"),
            ("Cooldown 250 ms", "Mod+C"),
            ("On release", "Mod+D"),
            ("Switches to: move", "Mod+E"),
            ("Set: resize", "submap[resize],Mod+G"),
            ("Back to the previous set", "submap[resize],Mod+G"),
        ] {
            ui.state_mut().keybinds.filter = filter.into();
            ui.run();
            let row = ui.get_by_label_contains("Mod+");
            let node = row.accesskit_node();
            assert_eq!(node.label().unwrap(), format!("{chord}: Close a window"));
            assert!(node.description().unwrap().contains(filter), "{filter}");
        }
    }

    const INCOMPLETE: &str = "Not used yet, because something is missing.";

    /// Picks "Run a program" in the last action picker, without writing a command.
    fn pick_program(ui: &mut Window, now: &str) {
        ui.get_all_by_role(Role::ComboBox)
            .rfind(|menu| menu.value().as_deref() == Some(now))
            .expect("an action picker")
            .click();
        ui.run();
        ui.event(egui::Event::Text("Run a program".into()));
        ui.run();
        ui.get_by_label_contains("Run a program\n").click();
        ui.run();
        ui.get_by_label(INCOMPLETE);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_unfinished_choice_of_a_closed_shortcut_is_forgotten_with_the_section() {
        let config = "[keybinds]\n\
            \"Mod+Q\" = { action = \"window-close\", release = \"overview-open\" }\n\
            \"Mod+Left\" = \"window-focus-left\"\n";
        for now in ["Close a window", "Open the overview"] {
            for hide in ["Mod+Q: Close a window", "Mod+Left: ", "filter"] {
                let (_temp, _store, mut ui) = open_keybinds(config);
                ui.state_mut().keybinds.expanded.insert("Mod+Q".into());
                open_row(&mut ui, "Mod+Q");
                pick_program(&mut ui, now);
                if hide == "filter" {
                    ui.state_mut().keybinds.filter = "left".into();
                } else {
                    ui.get_by_label_contains(hide).click_accesskit();
                }
                ui.run();
                assert!(ui.query_by_label(INCOMPLETE).is_none(), "{now}, {hide}");

                // Only closing the editor keeps it.
                ui.state_mut().keybinds.filter.clear();
                ui.run();
                open_row(&mut ui, "Mod+Q");
                ui.get_by_label(INCOMPLETE);
                if hide == "filter" {
                    ui.state_mut().keybinds.filter = "left".into();
                } else {
                    ui.get_by_label_contains(hide).click_accesskit();
                }
                ui.run();

                for section in ["Environment", "Keyboard shortcuts"] {
                    ui.get_by_label(section).click_accesskit();
                    settle(&mut ui);
                }
                ui.state_mut().keybinds.filter.clear();
                ui.run();
                open_row(&mut ui, "Mod+Q");
                assert!(ui.query_by_label(INCOMPLETE).is_none(), "{now}, {hide}");
                assert!(!ui.state().dirty());
            }
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_new_shortcut_starts_without_the_last_unfinished_choice() {
        let (_temp, _store, mut ui) = open_keybinds("[keybinds]\n\"Mod+Q\" = \"window-close\"\n");
        for leave in ["Cancel", "section", "search"] {
            ui.get_by_label("Add shortcut").click();
            ui.run();
            pick_program(&mut ui, "Open the overview");
            match leave {
                // The picker has a "Cancel" of its own above the one of the form.
                "Cancel" => {
                    ui.get_all_by_label("Cancel").last().unwrap().click();
                    settle(&mut ui);
                }
                "section" => {
                    for section in ["Environment", "Keyboard shortcuts"] {
                        ui.get_by_label(section).click_accesskit();
                        settle(&mut ui);
                    }
                }
                _ => {
                    ui.state_mut().search = "layout.gap".into();
                    ui.run();
                    ui.state_mut().search.clear();
                    ui.run();
                }
            }
            assert!(ui.state().keybinds.adding.is_none(), "{leave}");
            ui.get_by_label("Add shortcut").click();
            ui.run();
            assert!(ui.query_by_label(INCOMPLETE).is_none(), "{leave}");
            ui.get_all_by_label("Cancel").last().unwrap().click();
            ui.run();
        }
    }

    /// Adds a shortcut with the form's own action, "Open the overview".
    fn add_shortcut(ui: &mut Window, chord: &str) {
        ui.get_by_label("Add shortcut").click();
        ui.run();
        // The form stands above the editor.
        ui.get_all_by(|node| {
            node.role() == Role::TextInput && node.label().as_deref() == Some("Shortcut")
        })
        .next()
        .unwrap()
        .click();
        ui.run();
        ui.event(egui::Event::Text(chord.into()));
        ui.run();
        ui.get_by_label("Add").click();
        ui.run();
        assert!(binds(ui).get(chord).is_some(), "{chord}");
    }

    /// Types other keys for the open shortcut.
    fn retype(ui: &mut Window, chord: &str) {
        ui.get_by_role_and_label(Role::TextInput, "Shortcut")
            .click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text(chord.into()));
        ui.key_press(egui::Key::Enter);
        ui.run();
        assert!(binds(ui).get(chord).is_some(), "{chord}");
    }

    const TWO: &str = "[keybinds]\n\
        \"Mod+F\" = \"window-toggle-fullscreen\"\n\
        \"Mod+Q\" = \"window-close\"\n";

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_new_shortcut_does_not_take_the_place_of_one_that_is_gone() {
        for gone in ["removed", "discarded"] {
            let (_temp, _store, mut ui) = open_keybinds(TWO);
            open_row(&mut ui, "Mod+Q");
            ui.get_by_label("More options").click();
            ui.run();
            let chord = if gone == "removed" {
                ui.get_by_label("Remove Mod+Q").click();
                "Mod+Q"
            } else {
                retype(&mut ui, "Mod+W");
                ui.get_by_label("Discard").click();
                "Mod+W"
            };
            ui.run();
            assert!(binds(&ui).get(chord).is_none(), "{gone}");

            add_shortcut(&mut ui, chord);
            let remove = format!("Remove {chord}");
            assert!(ui.query_by_label(&remove).is_none(), "{gone}");
            // It is not among the windows, where the old one was.
            let top = |label: &str| ui.get_by_label(label).rect().top();
            let new = top(&format!("{chord}: Open the overview"));
            let windows = top("Mod+F: Fullscreen on or off");
            let heading = ui
                .get_by_role_and_label(Role::Label, "Overview")
                .rect()
                .top();
            assert_eq!(new > windows, heading > windows, "{gone}");
            assert!(new > heading, "{gone}");

            open_row(&mut ui, chord);
            assert!(ui.query_by_label("Hide options").is_none(), "{gone}");
            ui.get_by_label("More options");
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_discard_closes_an_editor_whose_keys_belong_to_another_shortcut_again() {
        let (_temp, _store, mut ui) = open_keybinds(TWO);
        open_row(&mut ui, "Mod+F");
        ui.get_by_label("Remove Mod+F").click();
        ui.run();
        open_row(&mut ui, "Mod+Q");
        retype(&mut ui, "Mod+F");
        ui.get_by_label("Discard").click();
        ui.run();
        assert_eq!(binds(&ui).len(), 2);
        assert!(ui.query_by_label("Remove Mod+F").is_none());
        assert!(ui.query_by_label("Remove Mod+Q").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_remove_closes_the_editor_when_another_shortcut_waits_for_the_keys() {
        let (_temp, _store, mut ui) = open_keybinds(
            "[keybinds]\n\
             \"Mod+F\" = \"overview-open\"\n\
             \"Mod+Q\" = \"window-close\"\n\
             \"Mod+W\" = \"window-toggle-fullscreen\"\n",
        );
        open_row(&mut ui, "Mod+Q");
        retype(&mut ui, "Mod+F");
        ui.get_by_label("Already used by Mod+F.");
        open_row(&mut ui, "Mod+F");
        ui.get_by_label("More options").click();
        ui.run();
        ui.get_by_label("Remove Mod+F").click();
        ui.run();

        // The waiting shortcut has the keys now, but its line was not clicked.
        assert_eq!(binds(&ui).len(), 2);
        assert_eq!(binds(&ui).get("Mod+F"), Some(&Value::from("window-close")));
        assert!(ui.query_by_label("Remove Mod+F").is_none());
        // It stands in its own group. Nothing is left in the one of the removed shortcut.
        ui.get_by_label("Mod+F: Close a window");
        let heading = ui.query_by_role_and_label(Role::Label, "Overview");
        assert!(heading.is_none());

        open_row(&mut ui, "Mod+F");
        assert!(ui.query_by_label("Hide options").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_editor_stays_open_after_saving_but_not_when_other_shortcuts_are_loaded() {
        let (_temp, store, mut ui) = open_keybinds(TWO);
        let file = store.config_dir.join("sections/keybinds.toml");
        let before = fs::read_to_string(&file).unwrap();
        open_row(&mut ui, "Mod+F");
        ui.get_by_label("Remove Mod+F").click();
        ui.run();
        open_row(&mut ui, "Mod+Q");
        retype(&mut ui, "Mod+F");
        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        ui.get_by_label("Remove Mod+F");

        // As after undoing the save or restoring a backup: these keys are another shortcut's.
        fs::write(&file, before).unwrap();
        ui.state_mut().reload().unwrap();
        ui.run();
        assert_eq!(binds(&ui).len(), 2);
        assert!(ui.query_by_label("Remove Mod+F").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look16_unfinished_choice_follows_its_shortcut_and_goes_with_it() {
        let config = "[keybinds]\n\"Mod+Q\" = \"overview-open\"\n";
        // Removed: a new shortcut with the same keys and action starts without it.
        let (_temp, _store, mut ui) = open_keybinds(config);
        open_row(&mut ui, "Mod+Q");
        pick_program(&mut ui, "Open the overview");
        ui.get_by_label("Remove Mod+Q").click();
        ui.run();
        add_shortcut(&mut ui, "Mod+Q");
        open_row(&mut ui, "Mod+Q");
        assert!(ui.query_by_label(INCOMPLETE).is_none());

        // Given other keys: it moves along, and nothing is left for the old keys.
        pick_program(&mut ui, "Open the overview");
        retype(&mut ui, "Mod+W");
        ui.get_by_label(INCOMPLETE);
        ui.get_by_label_contains("Mod+W: ").click();
        ui.run();
        add_shortcut(&mut ui, "Mod+Q");
        open_row(&mut ui, "Mod+Q");
        assert!(ui.query_by_label(INCOMPLETE).is_none());
    }
}
