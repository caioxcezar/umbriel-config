//! App shortcuts editor (UI-010): lists global shortcuts reported by Umbriel and edits overrides
//! in `[global_shortcuts.<application>]`.

use std::collections::{BTreeMap, BTreeSet};
use std::time::{Duration, Instant};

use eframe::egui::{self, RichText};
use umbriel_config_core::global_shortcuts::{
    self, AppEntry, AppSource, ReportedApp, ReportedShortcut, ShortcutEntry,
};
use umbriel_config_core::keybinds::{self, Modifier};
use umbriel_config_core::schema::Opt;
use umbriel_config_core::{Table, Value};

use crate::control::{Field, Known};

use super::App;
use super::recorder::{self, Outcome, Recording};

/// Retry delays when an early post-save query returns Umbriel's pre-reload state.
const RETRY_DELAYS: [Duration; 3] = [
    Duration::from_millis(150),
    Duration::from_millis(300),
    Duration::from_millis(500),
];

struct StaleReport {
    /// What Umbriel reported for this shortcut before the configuration change.
    previous: Option<ReportedShortcut>,
    /// The new effective override after the configuration change (`None` if removed).
    expected: Option<String>,
}

#[derive(Default)]
pub(crate) struct State {
    filter: String,
    adding: Option<NewOverride>,
    recording: Option<Recording<RecordTarget>>,
    /// Remembers the previous non-empty configured chord when a shortcut is turned off in this
    /// session so turning it back on restores it.
    last_chord: BTreeMap<(String, String), String>,
    /// Config-only shortcuts that were re-enabled from `""` without a remembered chord, kept
    /// editable until the user enters or records a chord.
    editing_enabled: BTreeSet<(String, String)>,
    /// Incremented whenever saved or effective `[global_shortcuts]` changes on disk so in-flight
    /// refreshes started before the change cannot clear post-change staleness.
    report_generation: u64,
    /// Shortcuts whose saved override changed and whose pre-change reported status must not be
    /// shown as current until Umbriel reports the updated state.
    stale: BTreeMap<(String, String), StaleReport>,
    /// Whether a refresh was requested while another refresh was already in flight.
    refresh_queued: bool,
    /// Whether the active or queued refresh was explicitly requested by the user (Refresh button
    /// or opening the section).
    manual_refresh: bool,
    /// Next scheduled follow-up refresh when an early reply still reflects pre-reload state.
    retry_at: Option<Instant>,
    retry_count: usize,
    retry_delays: Option<Vec<Duration>>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        self.adding = None;
        self.recording = None;
        self.editing_enabled.clear();
    }

    pub(crate) fn is_recording(&self) -> bool {
        self.recording.is_some()
    }

    pub(crate) fn report_generation(&self) -> u64 {
        self.report_generation
    }

    /// Records any `[global_shortcuts]` entries that changed across a config reload (save,
    /// restore, take-over, or undo). Returns `true` when `[global_shortcuts]` changed and
    /// Umbriel should be queried again.
    pub(crate) fn on_config_reloaded(
        &mut self,
        previous_saved: &Table,
        previous_effective: &Table,
        new_saved: &Table,
        new_effective: &Table,
        reported: &[ReportedApp],
    ) -> bool {
        let mut changed = global_shortcuts::changed_keys(previous_saved, new_saved);
        changed.extend(global_shortcuts::changed_keys(
            previous_effective,
            new_effective,
        ));
        if changed.is_empty() {
            return false;
        }
        self.report_generation += 1;
        self.retry_at = None;
        self.retry_count = 0;
        self.manual_refresh = false;
        for (app_id, id) in changed {
            let expected = read_override(new_saved, &app_id, &id)
                .or_else(|| read_override(new_effective, &app_id, &id))
                .map(str::to_owned);
            if expected.as_deref() == Some("") {
                // Turning a shortcut off never shows reported conflict/pending statuses.
                self.stale.remove(&(app_id, id));
                continue;
            }
            let previous = find_reported(reported, &app_id, &id).cloned();
            self.stale
                .insert((app_id, id), StaleReport { previous, expected });
        }
        true
    }

    pub(crate) fn mark_refresh_started(&mut self, manual: bool) {
        self.retry_at = None;
        if manual {
            self.manual_refresh = true;
            self.retry_count = 0;
        }
    }

    pub(crate) fn queue_refresh(&mut self, manual: bool) {
        self.refresh_queued = true;
        if manual {
            self.manual_refresh = true;
            self.retry_count = 0;
        }
    }

    pub(crate) fn take_queued_refresh(&mut self) -> bool {
        std::mem::take(&mut self.refresh_queued)
    }

    pub(crate) fn take_manual_refresh(&mut self) -> bool {
        std::mem::take(&mut self.manual_refresh)
    }

    pub(crate) fn clear_stale(&mut self) {
        self.stale.clear();
        self.retry_at = None;
        self.retry_count = 0;
    }

    /// Updates `stale` after a `global-shortcuts --json` reply for the current generation.
    pub(crate) fn reconcile_report(
        &mut self,
        reported: &[ReportedApp],
        mod_key: Modifier,
        manual: bool,
    ) {
        self.stale.retain(|(app_id, id), stale| {
            let current = find_reported(reported, app_id, id);
            !is_report_current(stale, current, mod_key, manual)
        });
        if self.stale.is_empty() {
            self.retry_at = None;
            self.retry_count = 0;
        }
    }

    /// Schedules a follow-up refresh if any shortcuts are still awaiting Umbriel's async reload.
    pub(crate) fn schedule_retry(&mut self) -> Option<Duration> {
        if self.stale.is_empty() {
            self.retry_at = None;
            return None;
        }
        let delay = self.next_retry_delay()?;
        self.retry_count += 1;
        self.retry_at = Some(Instant::now() + delay);
        Some(delay)
    }

    fn next_retry_delay(&self) -> Option<Duration> {
        if let Some(delays) = &self.retry_delays {
            return delays.get(self.retry_count).copied();
        }
        RETRY_DELAYS.get(self.retry_count).copied()
    }

    pub(crate) fn retry_remaining(&self) -> Option<Duration> {
        let at = self.retry_at?;
        Some(at.saturating_duration_since(Instant::now()))
    }

    fn is_stale(&self, app_id: &str, id: &str) -> bool {
        self.stale.contains_key(&(app_id.to_owned(), id.to_owned()))
    }
}

fn read_override<'a>(root: &'a Table, app_id: &str, id: &str) -> Option<&'a str> {
    root.get("global_shortcuts")
        .and_then(Value::as_table)
        .and_then(|apps| apps.get(app_id))
        .and_then(Value::as_table)
        .and_then(|shortcuts| shortcuts.get(id))
        .and_then(Value::as_str)
}

fn find_reported<'a>(
    reported: &'a [ReportedApp],
    app_id: &str,
    id: &str,
) -> Option<&'a ReportedShortcut> {
    reported
        .iter()
        .find(|app| app.application.trim() == app_id)
        .and_then(|app| app.shortcuts.iter().find(|s| s.id.trim() == id))
}

fn chords_match(a: &str, b: &str, mod_key: Modifier) -> bool {
    match (
        keybinds::canonical(a, mod_key),
        keybinds::canonical(b, mod_key),
    ) {
        (Some(ca), Some(cb)) => ca == cb,
        _ => a.trim().eq_ignore_ascii_case(b.trim()),
    }
}

fn report_contradicts_override(
    rep: &ReportedShortcut,
    expected_chord: &str,
    mod_key: Modifier,
) -> bool {
    if rep
        .assigned_chord()
        .is_some_and(|c| chords_match(c, expected_chord, mod_key))
    {
        return false;
    }
    if rep
        .candidate_chord()
        .is_some_and(|c| chords_match(c, expected_chord, mod_key))
    {
        return false;
    }
    rep.assigned_chord().is_some() || rep.candidate_chord().is_some()
}

fn is_report_current(
    stale: &StaleReport,
    current: Option<&ReportedShortcut>,
    mod_key: Modifier,
    manual: bool,
) -> bool {
    let Some(rep) = current else {
        return true;
    };
    if let Some(expected_chord) = stale
        .expected
        .as_deref()
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        if rep
            .assigned_chord()
            .is_some_and(|c| chords_match(c, expected_chord, mod_key))
            || rep
                .candidate_chord()
                .is_some_and(|c| chords_match(c, expected_chord, mod_key))
        {
            return true;
        }
        if rep.assigned_chord().is_some() || rep.candidate_chord().is_some() {
            return false;
        }
        return manual || stale.previous.as_ref() != Some(rep);
    }
    manual || stale.previous.as_ref() != Some(rep)
}

struct NewOverride {
    application: String,
    id: String,
    chord: String,
    disabled: bool,
}

#[derive(Clone, PartialEq, Eq)]
enum RecordTarget {
    New,
    Shortcut { app: String, id: String },
}

impl App {
    pub(super) fn global_shortcuts(&mut self, ui: &mut egui::Ui, opt: &Opt, known: &Known) {
        if self.finish {
            self.global_shortcuts.reset();
        }
        let editable = self.editable();

        ui.label(self.text.get("app-shortcuts-help"));
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            let refresh = ui.add_enabled(
                !self.refreshing_global_shortcuts,
                egui::Button::new(self.text.get("app-shortcuts-refresh")),
            );
            if refresh.clicked() {
                self.refresh_global_shortcuts_manual(ui.ctx());
            }

            ui.add_enabled_ui(editable && self.global_shortcuts.adding.is_none(), |ui| {
                if ui.button(self.text.get("app-shortcuts-add")).clicked() {
                    self.global_shortcuts.adding = Some(NewOverride {
                        application: String::new(),
                        id: String::new(),
                        chord: String::new(),
                        disabled: false,
                    });
                    self.global_shortcuts.recording = None;
                }
            });

            let filter_label = self.text.get("app-shortcuts-filter");
            let filter = ui.add(
                egui::TextEdit::singleline(&mut self.global_shortcuts.filter)
                    .hint_text(filter_label.clone())
                    .desired_width(220.0),
            );
            ui.ctx()
                .accesskit_node_builder(filter.id, |node| node.set_label(filter_label));
        });
        ui.separator();

        if editable && self.global_shortcuts.adding.is_some() {
            self.new_app_shortcut_form(ui);
            ui.separator();
        }

        let merged = global_shortcuts::merge(
            &self.reported_global_shortcuts,
            &self.loaded.owned,
            &self.saved,
            &self.loaded.effective,
        );
        let any_entries = !merged.is_empty();

        let needle = self.global_shortcuts.filter.trim().to_lowercase();
        let words: Vec<&str> = needle.split_whitespace().collect();

        let visible: Vec<AppEntry> = merged
            .into_iter()
            .filter_map(|app| filter_app(app, &words))
            .collect();

        if visible.is_empty() {
            if !any_entries {
                if self.global_shortcuts_unavailable {
                    ui.weak(self.text.get("app-shortcuts-unavailable"));
                } else {
                    ui.weak(self.text.get("app-shortcuts-empty"));
                }
            } else {
                ui.weak(self.text.get("nothing-found"));
            }
        } else {
            for app in &visible {
                self.app_shortcut_group(ui, opt, known, editable, app);
                ui.add_space(6.0);
            }
        }

        self.prune_hidden_app_recording(editable, &visible);
    }

    fn prune_hidden_app_recording(&mut self, editable: bool, visible: &[AppEntry]) {
        let Some(rec) = self.global_shortcuts.recording.as_ref() else {
            return;
        };
        let still_visible = editable
            && match &rec.target {
                RecordTarget::New => self
                    .global_shortcuts
                    .adding
                    .as_ref()
                    .is_some_and(|draft| !draft.disabled),
                RecordTarget::Shortcut { app, id } => visible.iter().any(|entry| {
                    entry.application == *app
                        && entry.shortcuts.iter().any(|s| {
                            s.id == *id
                                && (!s.is_disabled()
                                    || self
                                        .global_shortcuts
                                        .editing_enabled
                                        .contains(&(app.clone(), id.clone())))
                        })
                }),
            };
        if !still_visible {
            self.global_shortcuts.recording = None;
        }
    }

    fn new_app_shortcut_form(&mut self, ui: &mut egui::Ui) {
        let mut commit: Option<(String, String, String)> = None;
        let mut cancel = false;

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(self.text.get("app-shortcut-new-title")).strong());

            let Some(draft) = self.global_shortcuts.adding.as_mut() else {
                return;
            };

            ui.horizontal_wrapped(|ui| {
                let app_label = ui.label(self.text.get("app-shortcut-app-id")).id;
                ui.add(
                    egui::TextEdit::singleline(&mut draft.application)
                        .desired_width(220.0)
                        .font(egui::TextStyle::Monospace),
                )
                .labelled_by(app_label);

                let id_label = ui.label(self.text.get("app-shortcut-id")).id;
                ui.add(
                    egui::TextEdit::singleline(&mut draft.id)
                        .desired_width(180.0)
                        .font(egui::TextStyle::Monospace),
                )
                .labelled_by(id_label);
            });

            if ui
                .checkbox(&mut draft.disabled, self.text.get("app-shortcut-disable"))
                .changed()
                && draft.disabled
                && self
                    .global_shortcuts
                    .recording
                    .as_ref()
                    .is_some_and(|r| r.target == RecordTarget::New)
            {
                self.global_shortcuts.recording = None;
            }

            let disabled = draft.disabled;
            if !disabled {
                ui.horizontal_wrapped(|ui| {
                    let chord_label = ui.label(self.text.get("shortcut-chord")).id;
                    ui.add(
                        egui::TextEdit::singleline(&mut draft.chord)
                            .desired_width(180.0)
                            .font(egui::TextStyle::Monospace),
                    )
                    .labelled_by(chord_label);

                    let is_recording = self
                        .global_shortcuts
                        .recording
                        .as_ref()
                        .is_some_and(|r| r.target == RecordTarget::New);
                    if !is_recording {
                        let record = ui.button(self.text.get("shortcut-record"));
                        let name = self.text.get("app-shortcut-record-new");
                        ui.ctx()
                            .accesskit_node_builder(record.id, |node| node.set_label(name));
                        if record.clicked() {
                            self.global_shortcuts.recording =
                                Some(Recording::start(RecordTarget::New));
                        }
                    }
                });

                if let Some(captured) = self.app_recorder_ui(ui, &RecordTarget::New)
                    && let Some(draft) = self.global_shortcuts.adding.as_mut()
                {
                    draft.chord = captured;
                }
            }

            if let Some(draft) = self.global_shortcuts.adding.as_ref() {
                let can_add = !draft.application.trim().is_empty()
                    && !draft.id.trim().is_empty()
                    && (draft.disabled || !draft.chord.trim().is_empty());
                ui.horizontal(|ui| {
                    if ui
                        .add_enabled(
                            can_add,
                            egui::Button::new(self.text.get("shortcut-new-add")),
                        )
                        .clicked()
                    {
                        let chord = if draft.disabled {
                            String::new()
                        } else {
                            draft.chord.trim().to_owned()
                        };
                        commit = Some((
                            draft.application.trim().to_owned(),
                            draft.id.trim().to_owned(),
                            chord,
                        ));
                    }
                    if ui.button(self.text.get("cancel")).clicked() {
                        cancel = true;
                    }
                });
            }
        });

        if let Some((app, id, chord)) = commit {
            self.global_shortcuts
                .editing_enabled
                .remove(&(app.clone(), id.clone()));
            global_shortcuts::set(&mut self.loaded.owned, &app, &id, &chord);
            self.global_shortcuts.adding = None;
            self.global_shortcuts.recording = None;
        } else if cancel {
            self.global_shortcuts.adding = None;
            if self
                .global_shortcuts
                .recording
                .as_ref()
                .is_some_and(|r| r.target == RecordTarget::New)
            {
                self.global_shortcuts.recording = None;
            }
        }
    }

    fn app_shortcut_group(
        &mut self,
        ui: &mut egui::Ui,
        opt: &Opt,
        known: &Known,
        editable: bool,
        app: &AppEntry,
    ) {
        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&app.application).strong().size(15.0));
                let source = match app.source {
                    AppSource::Live => self.text.get("app-shortcuts-source-live"),
                    AppSource::Remembered => self.text.get("app-shortcuts-source-remembered"),
                    AppSource::Configured => self.text.get("app-shortcuts-source-configured"),
                };
                ui.weak(source);
            });

            if app.shortcuts.is_empty() {
                ui.weak(self.text.get("app-shortcuts-app-empty"));
                return;
            }

            for (index, shortcut) in app.shortcuts.iter().enumerate() {
                if index > 0 {
                    ui.separator();
                }
                self.app_shortcut_row(ui, opt, known, editable, &app.application, shortcut);
            }
        });
    }

    fn app_shortcut_row(
        &mut self,
        ui: &mut egui::Ui,
        opt: &Opt,
        known: &Known,
        editable: bool,
        app_id: &str,
        shortcut: &ShortcutEntry,
    ) {
        let key_pair = (app_id.to_owned(), shortcut.id.clone());
        let display_name = shortcut
            .reported
            .as_ref()
            .map(|r| r.description.trim())
            .filter(|d| !d.is_empty())
            .unwrap_or(&shortcut.id);

        ui.vertical(|ui| {
            ui.spacing_mut().item_spacing.y = 2.0;
            ui.label(RichText::new(display_name).strong());
            if display_name != shortcut.id {
                ui.label(RichText::new(&shortcut.id).monospace().size(10.0).weak());
            }
            for status in self.shortcut_statuses(app_id, shortcut) {
                ui.weak(status);
            }
        });

        let editing_enabled = self.global_shortcuts.editing_enabled.contains(&key_pair);
        let mut enabled = !shortcut.is_disabled() || editing_enabled;
        let target = RecordTarget::Shortcut {
            app: app_id.to_owned(),
            id: shortcut.id.clone(),
        };
        let field_key = format!("global_shortcuts.{app_id}.{}", shortcut.id);

        ui.add_enabled_ui(editable, |ui| {
            ui.horizontal_wrapped(|ui| {
                let checkbox = ui.checkbox(&mut enabled, self.text.get("app-shortcut-enabled"));
                let enable_name = self
                    .text
                    .with("app-shortcut-enable-name", &[("shortcut", display_name)]);
                ui.ctx()
                    .accesskit_node_builder(checkbox.id, |node| node.set_label(enable_name));
                if checkbox.changed() {
                    Field::clear_draft::<String>(ui, &field_key, "chord");
                    if !enabled {
                        if let Some(prev) = shortcut
                            .configured
                            .as_deref()
                            .map(str::trim)
                            .filter(|s| !s.is_empty())
                        {
                            self.global_shortcuts
                                .last_chord
                                .insert(key_pair.clone(), prev.to_owned());
                        }
                        self.global_shortcuts.editing_enabled.remove(&key_pair);
                        if self
                            .global_shortcuts
                            .recording
                            .as_ref()
                            .is_some_and(|r| r.target == target)
                        {
                            self.global_shortcuts.recording = None;
                        }
                        if shortcut.configured.is_some() || shortcut.external.as_deref() != Some("")
                        {
                            global_shortcuts::disable(&mut self.loaded.owned, app_id, &shortcut.id);
                        }
                    } else if let Some(prev) = self
                        .global_shortcuts
                        .last_chord
                        .remove(&key_pair)
                        .filter(|s| !s.is_empty())
                    {
                        self.global_shortcuts.editing_enabled.remove(&key_pair);
                        global_shortcuts::set(&mut self.loaded.owned, app_id, &shortcut.id, &prev);
                    } else if shortcut.external.as_deref() == Some("") {
                        if let Some(chord) = shortcut
                            .reported
                            .as_ref()
                            .and_then(ReportedShortcut::assigned_chord)
                        {
                            self.global_shortcuts.editing_enabled.remove(&key_pair);
                            global_shortcuts::set(
                                &mut self.loaded.owned,
                                app_id,
                                &shortcut.id,
                                chord,
                            );
                        } else {
                            self.global_shortcuts
                                .editing_enabled
                                .insert(key_pair.clone());
                        }
                    } else if shortcut.reported.is_some() || shortcut.external.is_some() {
                        self.global_shortcuts.editing_enabled.remove(&key_pair);
                        global_shortcuts::remove(&mut self.loaded.owned, app_id, &shortcut.id);
                    } else {
                        self.global_shortcuts
                            .editing_enabled
                            .insert(key_pair.clone());
                    }
                }

                ui.add_enabled_ui(enabled, |ui| {
                    let chord_label = ui.label(self.text.get("shortcut-chord")).id;
                    let field = Field {
                        opt,
                        key: &field_key,
                        label: chord_label,
                        text: &self.text,
                        known,
                        monitor: None,
                        finish: self.finish,
                        unfinished: &self.unfinished,
                    };
                    let displayed = if enabled {
                        shortcut.displayed_chord()
                    } else {
                        ""
                    };
                    if let Some(typed) = field.line(ui, "chord", displayed)
                        && !checkbox.changed()
                    {
                        let typed = typed.trim();
                        if typed.is_empty() {
                            self.global_shortcuts.editing_enabled.remove(&key_pair);
                            if shortcut.reported.is_some() || shortcut.external.is_some() {
                                global_shortcuts::remove(
                                    &mut self.loaded.owned,
                                    app_id,
                                    &shortcut.id,
                                );
                            } else {
                                global_shortcuts::disable(
                                    &mut self.loaded.owned,
                                    app_id,
                                    &shortcut.id,
                                );
                            }
                        } else {
                            self.global_shortcuts.editing_enabled.remove(&key_pair);
                            global_shortcuts::set(
                                &mut self.loaded.owned,
                                app_id,
                                &shortcut.id,
                                typed,
                            );
                        }
                    }

                    let is_recording = self
                        .global_shortcuts
                        .recording
                        .as_ref()
                        .is_some_and(|r| r.target == target);
                    if !is_recording {
                        let record = ui.button(self.text.get("shortcut-record"));
                        let name = self
                            .text
                            .with("app-shortcut-record-name", &[("shortcut", display_name)]);
                        ui.ctx()
                            .accesskit_node_builder(record.id, |node| node.set_label(name));
                        if record.clicked() {
                            self.global_shortcuts.recording =
                                Some(Recording::start(target.clone()));
                        }
                    }
                });

                if shortcut.configured.is_some() {
                    if shortcut.reported.is_some() {
                        let reset = ui.small_button(self.text.get("reset"));
                        let name = self
                            .text
                            .with("app-shortcut-reset-name", &[("shortcut", display_name)]);
                        ui.ctx()
                            .accesskit_node_builder(reset.id, |node| node.set_label(name));
                        if reset.clicked() {
                            Field::clear_draft::<String>(ui, &field_key, "chord");
                            self.global_shortcuts.editing_enabled.remove(&key_pair);
                            self.global_shortcuts.last_chord.remove(&key_pair);
                            if self
                                .global_shortcuts
                                .recording
                                .as_ref()
                                .is_some_and(|r| r.target == target)
                            {
                                self.global_shortcuts.recording = None;
                            }
                            global_shortcuts::remove(&mut self.loaded.owned, app_id, &shortcut.id);
                        }
                    } else {
                        let del = ui.small_button(self.text.get("remove"));
                        let name = self
                            .text
                            .with("app-shortcut-remove-name", &[("shortcut", display_name)]);
                        ui.ctx()
                            .accesskit_node_builder(del.id, |node| node.set_label(name));
                        if del.clicked() {
                            Field::clear_draft::<String>(ui, &field_key, "chord");
                            self.global_shortcuts.editing_enabled.remove(&key_pair);
                            self.global_shortcuts.last_chord.remove(&key_pair);
                            if self
                                .global_shortcuts
                                .recording
                                .as_ref()
                                .is_some_and(|r| r.target == target)
                            {
                                self.global_shortcuts.recording = None;
                            }
                            global_shortcuts::remove(&mut self.loaded.owned, app_id, &shortcut.id);
                        }
                    }
                }
            });

            if enabled && let Some(captured) = self.app_recorder_ui(ui, &target) {
                self.global_shortcuts.editing_enabled.remove(&key_pair);
                global_shortcuts::set(&mut self.loaded.owned, app_id, &shortcut.id, &captured);
            }
        });
    }

    fn saved_global_shortcut(&self, app_id: &str, id: &str) -> Option<&str> {
        self.saved
            .get("global_shortcuts")
            .and_then(Value::as_table)
            .and_then(|apps| apps.get(app_id))
            .and_then(Value::as_table)
            .and_then(|shortcuts| shortcuts.get(id))
            .and_then(Value::as_str)
    }

    fn shortcut_statuses(&self, app_id: &str, shortcut: &ShortcutEntry) -> Vec<String> {
        let mut statuses = Vec::new();
        if shortcut.is_disabled() {
            statuses.push(self.text.get("app-shortcut-status-disabled"));
            if shortcut.configured.is_none() && shortcut.external.is_some() {
                statuses.push(self.text.get("set-elsewhere"));
            }
            return statuses;
        }
        if shortcut.configured.is_none() && shortcut.external.is_some() {
            statuses.push(self.text.get("set-elsewhere"));
        }
        let matches_saved =
            shortcut.configured.as_deref() == self.saved_global_shortcut(app_id, &shortcut.id);
        if matches_saved
            && !self.global_shortcuts.is_stale(app_id, &shortcut.id)
            && let Some(rep) = &shortcut.reported
        {
            let mod_key =
                keybinds::mod_key(&self.loaded.owned, &self.saved, &self.loaded.effective);
            let effective = shortcut
                .effective_override()
                .map(str::trim)
                .filter(|s| !s.is_empty());
            if !effective.is_some_and(|chord| report_contradicts_override(rep, chord, mod_key)) {
                if rep.pending {
                    statuses.push(self.text.get("app-shortcut-status-pending"));
                }
                if let Some(conflict) = rep.conflict_kind() {
                    statuses.push(match conflict {
                        "reserved" => self.text.get("app-shortcut-conflict-reserved"),
                        "in_use" => self.text.get("app-shortcut-conflict-in-use"),
                        "unassigned" => self.text.get("app-shortcut-status-unassigned"),
                        other => self
                            .text
                            .with("app-shortcut-conflict-other", &[("reason", other)]),
                    });
                } else if !rep.pending && rep.assigned_chord().is_none() {
                    statuses.push(self.text.get("app-shortcut-status-unassigned"));
                }
            }
        }
        statuses
    }

    fn app_recorder_ui(&mut self, ui: &mut egui::Ui, target: &RecordTarget) -> Option<String> {
        let rec = self
            .global_shortcuts
            .recording
            .as_mut()
            .filter(|r| &r.target == target)?;

        match recorder::show(ui, &self.text, rec, false) {
            Outcome::Captured(chord) => {
                self.global_shortcuts.recording = None;
                Some(chord)
            }
            Outcome::Cancelled => {
                self.global_shortcuts.recording = None;
                None
            }
            Outcome::Active => None,
        }
    }
}

fn filter_app(app: AppEntry, words: &[&str]) -> Option<AppEntry> {
    if words.is_empty() {
        return Some(app);
    }
    let app_lower = app.application.to_lowercase();
    if words.iter().all(|w| app_lower.contains(w)) {
        return Some(app);
    }
    let shortcuts: Vec<ShortcutEntry> = app
        .shortcuts
        .into_iter()
        .filter(|s| {
            let desc = s
                .reported
                .as_ref()
                .map(|r| r.description.as_str())
                .unwrap_or_default();
            let haystack = format!(
                "{} {} {desc} {}",
                app.application,
                s.id,
                s.displayed_chord()
            )
            .to_lowercase();
            words.iter().all(|w| haystack.contains(w))
        })
        .collect();
    if shortcuts.is_empty() {
        None
    } else {
        Some(AppEntry { shortcuts, ..app })
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use umbriel_config_core::Value;
    use umbriel_config_core::global_shortcuts::{ReportedApp, ReportedShortcut};
    use umbriel_config_core::store::Store;

    use super::*;
    use crate::app::tests::{managed_with, settle, wrapped_umbriel};

    type Window = Harness<'static, App>;

    struct FakeGlobalShortcuts {
        reply_file: std::path::PathBuf,
        calls_file: std::path::PathBuf,
    }

    impl FakeGlobalShortcuts {
        fn set_reported(&self, reported: &[ReportedApp]) {
            std::fs::write(&self.reply_file, serde_json::to_string(reported).unwrap()).unwrap();
        }

        fn calls(&self) -> usize {
            std::fs::read_to_string(&self.calls_file)
                .map(|s| s.lines().count())
                .unwrap_or(0)
        }
    }

    fn open_global_shortcuts_with_fake(
        config: &str,
        reported: Vec<ReportedApp>,
    ) -> (tempfile::TempDir, Store, Window, FakeGlobalShortcuts) {
        let temp = tempfile::tempdir().unwrap();
        let reply_file = temp.path().join("global-shortcuts.json");
        let calls_file = temp.path().join("global-shortcuts.calls");
        let fake = FakeGlobalShortcuts {
            reply_file: reply_file.clone(),
            calls_file: calls_file.clone(),
        };
        fake.set_reported(&reported);
        let body = format!(
            "if [ \"$1\" = global-shortcuts ] && [ \"$2\" = --json ]; then\n\
               echo call >> \"{}\"\n\
               cat \"{}\"\n\
               exit 0\n\
             fi",
            calls_file.display(),
            reply_file.display(),
        );
        let umbriel = wrapped_umbriel(&temp, &body, Duration::from_secs(5));
        let (store, mut ui) = managed_with(&temp, config, umbriel, false);
        ui.state_mut().section = "global_shortcuts".into();
        ui.run();
        (temp, store, ui, fake)
    }

    fn open_global_shortcuts(
        config: &str,
        reported: Vec<ReportedApp>,
    ) -> (tempfile::TempDir, Store, Window) {
        let (temp, store, ui, _fake) = open_global_shortcuts_with_fake(config, reported);
        (temp, store, ui)
    }

    fn sample_reported() -> Vec<ReportedApp> {
        vec![
            ReportedApp {
                application: "com.github.wwmm.easyeffects".into(),
                live: true,
                shortcuts: vec![],
            },
            ReportedApp {
                application: "org.example.App".into(),
                live: true,
                shortcuts: vec![
                    ReportedShortcut {
                        id: "push-to-talk".into(),
                        description: "Push to talk".into(),
                        chord: Some("Mod+P".into()),
                        candidate: Some("Mod+P".into()),
                        pending: false,
                        conflict: None,
                    },
                    ReportedShortcut {
                        id: "toggle-overlay".into(),
                        description: "Toggle overlay".into(),
                        chord: None,
                        candidate: None,
                        pending: true,
                        conflict: None,
                    },
                ],
            },
            ReportedApp {
                application: "org.remembered.App".into(),
                live: false,
                shortcuts: vec![ReportedShortcut {
                    id: "mute-mic".into(),
                    description: String::new(),
                    chord: None,
                    candidate: None,
                    pending: false,
                    conflict: Some("reserved".into()),
                }],
            },
        ]
    }

    fn configured_chord(ui: &Window, app: &str, id: &str) -> Option<String> {
        ui.state()
            .loaded
            .owned
            .get("global_shortcuts")
            .and_then(Value::as_table)
            .and_then(|root| root.get(app))
            .and_then(Value::as_table)
            .and_then(|table| table.get(id))
            .and_then(Value::as_str)
            .map(str::to_owned)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list07_apps_and_shortcuts_are_listed_as_umbriel_reports_them() {
        let (_temp, _store, mut ui) = open_global_shortcuts(
            "[global_shortcuts.\"org.offline.App\"]\n\"quick-note\" = \"Ctrl+Alt+N\"\n",
            sample_reported(),
        );

        ui.get_by_label("com.github.wwmm.easyeffects");
        ui.get_by_label("No shortcuts registered for this app yet.");
        ui.get_by_label("org.example.App");
        ui.get_by_label("Push to talk");
        ui.get_by_label("push-to-talk");
        ui.get_by_label("Toggle overlay");
        ui.get_by_label("Waiting for approval in Umbriel");
        ui.get_by_label("org.remembered.App");
        ui.get_by_label("Remembered");
        ui.get_by_label("mute-mic");
        ui.get_by_label("Reserved by Umbriel");
        ui.get_by_label("org.offline.App");
        ui.get_by_label("From configuration");
        ui.get_by_label("quick-note");

        // Filtering narrows to matching apps and shortcuts.
        ui.state_mut().global_shortcuts.filter = "Push".into();
        ui.run();
        ui.get_by_label("Push to talk");
        assert!(ui.query_by_label("Toggle overlay").is_none());
        assert!(ui.query_by_label("org.remembered.App").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list07_keys_are_recorded_and_typed_like_keyboard_shortcuts() {
        let (_temp, store, mut ui) = open_global_shortcuts("", sample_reported());

        // Record using Mod modifier checkbox + pressing M.
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        assert!(ui.state().global_shortcuts.is_recording());
        ui.get_by_label("Mod").click();
        ui.run();
        ui.key_press(egui::Key::M);
        ui.run();
        assert!(!ui.state().global_shortcuts.is_recording());
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Mod+M")
        );

        // Record with held Ctrl+Shift+P.
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::CTRL | egui::Modifiers::SHIFT, egui::Key::P);
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Ctrl+Shift+P")
        );

        // Record Ctrl+C via Copy event (matches keybinds recorder behavior).
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        ui.event(egui::Event::Copy);
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Ctrl+C")
        );

        // Bare Escape cancels recording without changing the chord.
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        ui.key_press(egui::Key::Escape);
        ui.run();
        assert!(!ui.state().global_shortcuts.is_recording());
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Ctrl+C")
        );

        // Pointer buttons are ignored because global_shortcuts only accepts keyboard chords.
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        let prompt_rect = ui.get_by_label("Press keys here (Esc to cancel)").rect();
        ui.event(egui::Event::PointerButton {
            pos: prompt_rect.center(),
            button: egui::PointerButton::Secondary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        ui.event(egui::Event::PointerButton {
            pos: prompt_rect.center(),
            button: egui::PointerButton::Secondary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();
        assert!(ui.state().global_shortcuts.is_recording());
        ui.key_press(egui::Key::Escape);
        ui.run();

        // Direct typing into the chord text field updates and saves cleanly through validation.
        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.value().as_deref() == Some("Ctrl+C"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("Mod+Shift+M".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Mod+Shift+M")
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        let saved = store.load().unwrap().owned;
        assert_eq!(
            saved["global_shortcuts"]["org.example.App"]["push-to-talk"],
            Value::String("Mod+Shift+M".into())
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list07_shortcut_can_be_turned_off_re_enabled_and_reset() {
        let (_temp, store, mut ui) = open_global_shortcuts(
            "[global_shortcuts.\"org.example.App\"]\n\"push-to-talk\" = \"Mod+Shift+M\"\n\
             [global_shortcuts.\"org.offline.App\"]\n\"silent\" = \"\"\n",
            sample_reported(),
        );

        // Turn off a reported shortcut that has an override: writes "" and disables its controls.
        ui.get_by_label("Enable Push to talk").click();
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("")
        );
        // Both Push to talk and config-only silent are now turned off.
        assert_eq!(ui.get_all_by_label("Turned off").count(), 2);

        // Turn off a reported shortcut without a prior override: writes "".
        ui.get_by_label("Enable Toggle overlay").click();
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "toggle-overlay").as_deref(),
            Some("")
        );

        // Save and confirm Umbriel validates "" overrides cleanly.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        let saved = store.load().unwrap().owned;
        assert_eq!(
            saved["global_shortcuts"]["org.example.App"]["push-to-talk"],
            Value::String(String::new())
        );
        assert_eq!(
            saved["global_shortcuts"]["org.example.App"]["toggle-overlay"],
            Value::String(String::new())
        );

        // Re-enabling Push to talk restores the last chord from this session.
        ui.get_by_label("Enable Push to talk").click();
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Mod+Shift+M")
        );

        // Re-enabling Toggle overlay (which had no prior override) removes the "" override.
        ui.get_by_label("Enable Toggle overlay").click();
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "toggle-overlay"),
            None
        );

        // Reset removes the override on Push to talk too.
        ui.get_by_label("Reset Push to talk").click();
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk"),
            None
        );

        // Re-enabling a config-only disabled shortcut keeps it visible so a chord can be recorded.
        ui.get_by_label("Enable silent").click();
        ui.run();
        ui.get_by_label("Record shortcut for silent").click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::ALT, egui::Key::S);
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.offline.App", "silent").as_deref(),
            Some("Alt+S")
        );

        // Removing the last config-only override removes the [global_shortcuts] table.
        ui.get_by_label("Remove silent").click();
        ui.run();
        assert!(ui.state().loaded.owned.get("global_shortcuts").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list07_add_override_form_search_and_recording_cleanup() {
        let (_temp, store, mut ui) = open_global_shortcuts("", sample_reported());
        ui.state_mut().section = "appearance".into();
        // Open via top-bar search instead of sidebar click.
        ui.state_mut().search = "App shortcuts".into();
        ui.run();

        // Add a disabled override via the Add override form.
        ui.get_by_label("Add override").click();
        ui.run();
        ui.get_by_label("Application ID").click();
        ui.run();
        ui.event(egui::Event::Text("org.custom.App".into()));
        ui.run();
        ui.get_by_label("Shortcut ID").click();
        ui.run();
        ui.event(egui::Event::Text("mute".into()));
        ui.run();
        ui.get_by_label("Turn off this shortcut").click();
        ui.run();
        ui.get_by_label("Add").click();
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.custom.App", "mute").as_deref(),
            Some("")
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        let saved = store.load().unwrap().owned;
        assert_eq!(
            saved["global_shortcuts"]["org.custom.App"]["mute"],
            Value::String(String::new())
        );

        // Recording stops if the row is filtered out.
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        assert!(ui.state().global_shortcuts.is_recording());
        ui.state_mut().global_shortcuts.filter = "no-such-shortcut".into();
        ui.run();
        assert!(!ui.state().global_shortcuts.is_recording());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list07_every_control_has_an_accessible_name() {
        let (_temp, _store, mut ui) = open_global_shortcuts(
            "[global_shortcuts.\"org.example.App\"]\n\"push-to-talk\" = \"Mod+Shift+M\"\n",
            sample_reported(),
        );
        ui.get_by_label("Add override").click();
        ui.run();
        ui.get_by_label("Record new app shortcut").click();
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
    fn list07_disabling_wins_over_unfinished_chord_edit() {
        use eframe::egui::accesskit::Toggled;

        let (_temp, _store, mut ui) = open_global_shortcuts("", sample_reported());

        // Type a new chord into Push to talk without pressing Enter.
        let inputs: Vec<_> = ui
            .get_all_by_role(Role::TextInput)
            .filter(|n| n.value().as_deref() == Some("Mod+P"))
            .collect();
        inputs[0].click();
        drop(inputs);
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("Mod+Shift+M".into()));
        ui.run();

        // Click "Enable Push to talk" with a separate pointer press and release.
        let checkbox_center = ui.get_by_label("Enable Push to talk").rect().center();
        ui.event(egui::Event::PointerButton {
            pos: checkbox_center,
            button: egui::PointerButton::Primary,
            pressed: true,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();
        ui.event(egui::Event::PointerButton {
            pos: checkbox_center,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: egui::Modifiers::NONE,
        });
        ui.run();

        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("")
        );
        assert_eq!(
            ui.get_by_label("Enable Push to talk")
                .accesskit_node()
                .toggled(),
            Some(Toggled::False)
        );
        ui.get_by_label("Turned off");

        // Re-enabling must not resurrect the discarded draft.
        ui.get_by_label("Enable Push to talk").click();
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk"),
            None
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list07_external_disabled_shortcut_is_shown_off_and_can_be_reenabled() {
        use eframe::egui::accesskit::Toggled;

        let ext_dir = tempfile::tempdir().unwrap();
        let ext_file = ext_dir.path().join("external.toml");
        std::fs::write(
            &ext_file,
            "[global_shortcuts.\"org.example.App\"]\n\"push-to-talk\" = \"\"\n",
        )
        .unwrap();
        let config = format!("[include]\nfiles = [{:?}]\n", ext_file.to_str().unwrap());

        let reported = vec![ReportedApp {
            application: "org.example.App".into(),
            live: true,
            shortcuts: vec![ReportedShortcut {
                id: "push-to-talk".into(),
                description: "Push to talk".into(),
                chord: None,
                candidate: None,
                pending: false,
                conflict: None,
            }],
        }];

        let (_temp, _store, mut ui) = open_global_shortcuts(&config, reported);

        // Disabled by the external file: checkbox unchecked, both statuses shown.
        assert_eq!(
            ui.get_by_label("Enable Push to talk")
                .accesskit_node()
                .toggled(),
            Some(Toggled::False)
        );
        ui.get_by_label("Turned off");
        ui.get_by_label("Set by another file");
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk"),
            None
        );

        // Re-enabling opens the row for input so an owned override can replace the external "".
        ui.get_by_label("Enable Push to talk").click();
        ui.run();
        assert_eq!(
            ui.get_by_label("Enable Push to talk")
                .accesskit_node()
                .toggled(),
            Some(Toggled::True)
        );
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::ALT, egui::Key::K);
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Alt+K")
        );
        assert!(ui.query_by_label("Turned off").is_none());
        assert!(ui.query_by_label("Set by another file").is_none());

        // Reset removes the owned override, so the external "" takes effect again.
        ui.get_by_label("Reset Push to talk").click();
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk"),
            None
        );
        assert_eq!(
            ui.get_by_label("Enable Push to talk")
                .accesskit_node()
                .toggled(),
            Some(Toggled::False)
        );
        ui.get_by_label("Turned off");
        ui.get_by_label("Set by another file");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list07_reported_status_is_shown_for_saved_overrides() {
        let reported = vec![ReportedApp {
            application: "org.example.App".into(),
            live: true,
            shortcuts: vec![
                ReportedShortcut {
                    id: "push-to-talk".into(),
                    description: "Push to talk".into(),
                    chord: None,
                    candidate: Some("Mod+Q".into()),
                    pending: false,
                    conflict: Some("reserved".into()),
                },
                ReportedShortcut {
                    id: "toggle-overlay".into(),
                    description: "Toggle overlay".into(),
                    chord: None,
                    candidate: Some("Mod+O".into()),
                    pending: true,
                    conflict: None,
                },
            ],
        }];

        let (_temp, _store, mut ui) = open_global_shortcuts(
            "[global_shortcuts.\"org.example.App\"]\n\
             \"push-to-talk\" = \"Mod+Q\"\n\
             \"toggle-overlay\" = \"Mod+O\"\n",
            reported,
        );

        // Both reported statuses are shown even though both shortcuts have saved overrides.
        ui.get_by_label("Reserved by Umbriel");
        ui.get_by_label("Waiting for approval in Umbriel");

        // An unsaved edit to push-to-talk hides its potentially stale conflict status while
        // keeping toggle-overlay's saved pending status visible.
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::ALT, egui::Key::P);
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Alt+P")
        );
        assert!(ui.query_by_label("Reserved by Umbriel").is_none());
        ui.get_by_label("Waiting for approval in Umbriel");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list07_saving_new_chord_hides_stale_conflict_and_refreshes_async() {
        let initial_reported = vec![ReportedApp {
            application: "org.example.App".into(),
            live: true,
            shortcuts: vec![
                ReportedShortcut {
                    id: "push-to-talk".into(),
                    description: "Push to talk".into(),
                    chord: None,
                    candidate: Some("Mod+Q".into()),
                    pending: false,
                    conflict: Some("reserved".into()),
                },
                ReportedShortcut {
                    id: "toggle-overlay".into(),
                    description: "Toggle overlay".into(),
                    chord: None,
                    candidate: Some("Mod+O".into()),
                    pending: true,
                    conflict: None,
                },
            ],
        }];

        let (_temp, _store, mut ui, fake) = open_global_shortcuts_with_fake(
            "[global_shortcuts.\"org.example.App\"]\n\
             \"push-to-talk\" = \"Mod+Q\"\n\
             \"toggle-overlay\" = \"Mod+O\"\n",
            initial_reported,
        );
        ui.state_mut().global_shortcuts.retry_delays =
            Some(vec![Duration::from_millis(15), Duration::from_millis(25)]);

        let calls_before_save = fake.calls();
        ui.get_by_label("Reserved by Umbriel");
        ui.get_by_label("Waiting for approval in Umbriel");

        // Record Alt+P for Push to talk. The old conflict status disappears while unsaved.
        ui.get_by_label("Record shortcut for Push to talk").click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::ALT, egui::Key::P);
        ui.run();
        assert_eq!(
            configured_chord(&ui, "org.example.App", "push-to-talk").as_deref(),
            Some("Alt+P")
        );
        assert!(ui.query_by_label("Reserved by Umbriel").is_none());

        // Save while Umbriel has not reloaded yet: the immediate post-save query still gets the
        // old Mod+Q conflict reply. The old status must NOT come back for Alt+P, while the
        // unchanged shortcut keeps its pending status.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        assert!(
            fake.calls() > calls_before_save,
            "save should re-query global-shortcuts"
        );
        assert!(ui.query_by_label("Reserved by Umbriel").is_none());
        ui.get_by_label("Waiting for approval in Umbriel");
        assert!(
            ui.state().global_shortcuts.retry_remaining().is_some(),
            "early pre-reload reply should schedule a follow-up refresh"
        );

        // Now Umbriel finishes reloading and reports that Alt+P is already in use.
        fake.set_reported(&[ReportedApp {
            application: "org.example.App".into(),
            live: true,
            shortcuts: vec![
                ReportedShortcut {
                    id: "push-to-talk".into(),
                    description: "Push to talk".into(),
                    chord: None,
                    candidate: Some("Alt+P".into()),
                    pending: false,
                    conflict: Some("in_use".into()),
                },
                ReportedShortcut {
                    id: "toggle-overlay".into(),
                    description: "Toggle overlay".into(),
                    chord: None,
                    candidate: Some("Mod+O".into()),
                    pending: true,
                    conflict: None,
                },
            ],
        }]);
        std::thread::sleep(Duration::from_millis(30));
        settle(&mut ui);
        ui.get_by_label("Already used by another shortcut");
        assert!(ui.query_by_label("Reserved by Umbriel").is_none());
        assert!(ui.state().global_shortcuts.retry_remaining().is_none());

        // Reset Push to talk and save while Umbriel still returns the Alt+P conflict: the old
        // conflict must stay hidden until Umbriel reports the post-reset state.
        ui.get_by_label("Reset Push to talk").click();
        ui.run();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        assert!(
            ui.query_by_label("Already used by another shortcut")
                .is_none()
        );
        assert!(ui.state().global_shortcuts.retry_remaining().is_some());

        fake.set_reported(&[ReportedApp {
            application: "org.example.App".into(),
            live: true,
            shortcuts: vec![
                ReportedShortcut {
                    id: "push-to-talk".into(),
                    description: "Push to talk".into(),
                    chord: Some("Mod+P".into()),
                    candidate: Some("Mod+P".into()),
                    pending: false,
                    conflict: None,
                },
                ReportedShortcut {
                    id: "toggle-overlay".into(),
                    description: "Toggle overlay".into(),
                    chord: None,
                    candidate: Some("Mod+O".into()),
                    pending: true,
                    conflict: None,
                },
            ],
        }]);
        std::thread::sleep(Duration::from_millis(30));
        settle(&mut ui);
        assert!(
            ui.query_by_label("Already used by another shortcut")
                .is_none()
        );
        assert!(ui.state().global_shortcuts.retry_remaining().is_none());
    }
}
