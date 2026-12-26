//! Shared editor for `array_of_tables` lists of entries (UI-001).

use std::collections::{BTreeSet, HashMap};

use eframe::egui::{self, RichText};
use umbriel_config_core::input_devices::{self, DeviceKinds, InputDevice};
use umbriel_config_core::keyboards::Layouts;
use umbriel_config_core::layers::{self, OpenLayer};
use umbriel_config_core::list::{self, SummarySubject};
use umbriel_config_core::sandbox::{self, AddPermissionError};
use umbriel_config_core::schema::Opt;
use umbriel_config_core::scratchpads;
use umbriel_config_core::windows::{self, OpenWindow};
use umbriel_config_core::workspaces;
use umbriel_config_core::{Table, Value, value};

use crate::control::{self, Field, Kind, Known};
use crate::text::Text;

use super::row::{self, Row};
use super::{App, config_path, leave_field};

/// Maximum number of configured settings shown in an entry's one-line summary.
const MAX_SUMMARY_DETAILS: usize = 3;

#[derive(Default)]
pub(crate) struct State {
    /// Expanded entry indices per collection path (e.g. `"window_rule"`, `"input.device"`).
    expanded: HashMap<String, BTreeSet<usize>>,
    /// Last rejected duplicate device name typed for an `input.device` entry, by entry index.
    duplicate_device_attempt: HashMap<usize, String>,
    /// Workspace monitor fields (`"home_output"` / `"output"`) added while no monitors were known.
    /// Shown with "None" until the user chooses a monitor or enters a custom name, without writing
    /// an empty string into the entry.
    pending_workspace_monitors: HashMap<usize, BTreeSet<String>>,
    /// Custom Wayland global input text for `security_context_rule` entries, by entry index.
    sandbox_custom_input: HashMap<usize, String>,
    /// Last rejected custom Wayland global submission for `security_context_rule`, by entry index.
    sandbox_custom_error: HashMap<usize, AddPermissionError>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        self.expanded.clear();
        self.duplicate_device_attempt.clear();
        self.pending_workspace_monitors.clear();
        self.sandbox_custom_input.clear();
        self.sandbox_custom_error.clear();
    }

    fn is_pending_workspace_monitor(&self, index: usize, rel_key: &str) -> bool {
        self.pending_workspace_monitors
            .get(&index)
            .is_some_and(|keys| keys.contains(rel_key))
    }

    fn set_pending_workspace_monitor(&mut self, index: usize, rel_key: String, pending: bool) {
        if pending {
            self.pending_workspace_monitors
                .entry(index)
                .or_default()
                .insert(rel_key);
        } else if let Some(keys) = self.pending_workspace_monitors.get_mut(&index) {
            keys.remove(&rel_key);
            if keys.is_empty() {
                self.pending_workspace_monitors.remove(&index);
            }
        }
    }

    fn is_expanded(&self, collection: &str, index: usize) -> bool {
        self.expanded
            .get(collection)
            .is_some_and(|set| set.contains(&index))
    }

    fn toggle(&mut self, collection: &str, index: usize) {
        let set = self.expanded.entry(collection.to_owned()).or_default();
        if !set.remove(&index) {
            set.insert(index);
        }
    }

    fn on_add(&mut self, collection: &str, new_index: usize) {
        self.expanded
            .entry(collection.to_owned())
            .or_default()
            .insert(new_index);
    }

    fn on_copy(&mut self, collection: &str, copied_index: usize) {
        let set = self.expanded.entry(collection.to_owned()).or_default();
        // Only the copy stays open, or else two editors with the same settings follow each other.
        let original = copied_index.checked_sub(1);
        let mut shifted: BTreeSet<usize> = set
            .iter()
            .filter(|&&i| Some(i) != original)
            .map(|&i| if i >= copied_index { i + 1 } else { i })
            .collect();
        shifted.insert(copied_index);
        *set = shifted;
        if collection == "input.device" {
            self.duplicate_device_attempt = self
                .duplicate_device_attempt
                .drain()
                .map(|(i, name)| (if i >= copied_index { i + 1 } else { i }, name))
                .collect();
        }
        if collection == "workspace" {
            self.pending_workspace_monitors = self
                .pending_workspace_monitors
                .drain()
                .map(|(i, keys)| (if i >= copied_index { i + 1 } else { i }, keys))
                .collect();
        }
        if collection == "security_context_rule" {
            self.sandbox_custom_input = self
                .sandbox_custom_input
                .drain()
                .map(|(i, text)| (if i >= copied_index { i + 1 } else { i }, text))
                .collect();
            self.sandbox_custom_error = self
                .sandbox_custom_error
                .drain()
                .map(|(i, err)| (if i >= copied_index { i + 1 } else { i }, err))
                .collect();
        }
    }

    fn on_remove(&mut self, collection: &str, removed_index: usize) {
        if let Some(set) = self.expanded.get_mut(collection) {
            *set = set
                .iter()
                .filter_map(|&i| {
                    if i == removed_index {
                        None
                    } else if i > removed_index {
                        Some(i - 1)
                    } else {
                        Some(i)
                    }
                })
                .collect();
        }
        if collection == "input.device" {
            self.duplicate_device_attempt.clear();
        }
        if collection == "workspace" {
            self.pending_workspace_monitors = self
                .pending_workspace_monitors
                .drain()
                .filter_map(|(i, keys)| {
                    if i == removed_index {
                        None
                    } else if i > removed_index {
                        Some((i - 1, keys))
                    } else {
                        Some((i, keys))
                    }
                })
                .collect();
        }
        if collection == "security_context_rule" {
            self.sandbox_custom_input = self
                .sandbox_custom_input
                .drain()
                .filter_map(|(i, text)| {
                    if i == removed_index {
                        None
                    } else if i > removed_index {
                        Some((i - 1, text))
                    } else {
                        Some((i, text))
                    }
                })
                .collect();
            self.sandbox_custom_error = self
                .sandbox_custom_error
                .drain()
                .filter_map(|(i, err)| {
                    if i == removed_index {
                        None
                    } else if i > removed_index {
                        Some((i - 1, err))
                    } else {
                        Some((i, err))
                    }
                })
                .collect();
        }
    }

    fn on_swap(&mut self, collection: &str, a: usize, b: usize) {
        if let Some(set) = self.expanded.get_mut(collection) {
            let has_a = set.contains(&a);
            let has_b = set.contains(&b);
            if has_a != has_b {
                if has_a {
                    set.remove(&a);
                    set.insert(b);
                } else {
                    set.remove(&b);
                    set.insert(a);
                }
            }
        }
        if collection == "input.device" {
            let err_a = self.duplicate_device_attempt.remove(&a);
            let err_b = self.duplicate_device_attempt.remove(&b);
            if let Some(name) = err_a {
                self.duplicate_device_attempt.insert(b, name);
            }
            if let Some(name) = err_b {
                self.duplicate_device_attempt.insert(a, name);
            }
        }
        if collection == "workspace" {
            let mon_a = self.pending_workspace_monitors.remove(&a);
            let mon_b = self.pending_workspace_monitors.remove(&b);
            if let Some(keys) = mon_a {
                self.pending_workspace_monitors.insert(b, keys);
            }
            if let Some(keys) = mon_b {
                self.pending_workspace_monitors.insert(a, keys);
            }
        }
        if collection == "security_context_rule" {
            let in_a = self.sandbox_custom_input.remove(&a);
            let in_b = self.sandbox_custom_input.remove(&b);
            if let Some(text) = in_a {
                self.sandbox_custom_input.insert(b, text);
            }
            if let Some(text) = in_b {
                self.sandbox_custom_input.insert(a, text);
            }
            let err_a = self.sandbox_custom_error.remove(&a);
            let err_b = self.sandbox_custom_error.remove(&b);
            if let Some(err) = err_a {
                self.sandbox_custom_error.insert(b, err);
            }
            if let Some(err) = err_b {
                self.sandbox_custom_error.insert(a, err);
            }
        }
    }
}

enum ListAction {
    Copy(usize),
    Remove(usize),
    MoveUp(usize),
    MoveDown(usize),
}

impl App {
    pub(super) fn list_editor(
        &mut self,
        ui: &mut egui::Ui,
        opt: &Opt,
        known: &Known,
        titled: bool,
    ) {
        let editable = self.editable();
        let path = opt.segments();
        let options: Vec<Opt> = self.schema.per_entry(&opt.path).cloned().collect();
        let mut entries = list::entries(&self.loaded.owned, &path);
        let mut changed = false;

        let is_window_rule = opt.path == "window_rule";
        let is_layer_rule = opt.path == "layer_rule";
        let is_input_device = opt.path == "input.device";
        let is_workspace = opt.path == "workspace";
        let is_scratchpad = opt.path == "scratchpad";
        let is_sandbox_rule = opt.path == "security_context_rule";
        let is_ordered_rule = is_window_rule || is_layer_rule;
        let mut request_refresh_windows = false;
        let mut request_refresh_layers = false;
        let mut request_refresh_devices = false;
        let external_devices = if is_input_device {
            input_devices::external_names(&self.loaded.effective, &self.saved)
        } else {
            BTreeSet::new()
        };
        let external_workspaces = if is_workspace {
            workspaces::external_names(&self.loaded.effective, &self.saved)
        } else {
            BTreeSet::new()
        };
        let external_scratchpads = if is_scratchpad {
            scratchpads::external_names(&self.loaded.effective, &self.saved)
        } else {
            BTreeSet::new()
        };

        if titled {
            let (title, description) = self.text.setting(&opt.path);
            config_path::name(ui, RichText::new(title).strong().size(15.0), &opt.path);
            if !description.is_empty() {
                ui.label(description);
            }
            config_path::if_unnamed(ui, &self.text, &opt.path, &opt.path);
        }
        ui.weak(self.text.get(if is_ordered_rule {
            "window-rule-help"
        } else if is_sandbox_rule {
            "sandbox-help"
        } else {
            "list-help"
        }));
        if is_scratchpad {
            ui.add_space(4.0);
            ui.label(self.text.get("scratchpad-replaces-builtin"));
        }
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            if ui
                .add_enabled(editable, egui::Button::new(self.text.get("list-add")))
                .clicked()
            {
                let initial = if is_input_device {
                    input_devices::blank_entry()
                } else if is_workspace {
                    workspaces::blank_entry()
                } else if is_scratchpad {
                    scratchpads::blank_entry()
                } else if is_sandbox_rule {
                    sandbox::blank_entry()
                } else {
                    Table::new()
                };
                let index = list::add(&mut entries, initial);
                self.lists.on_add(&opt.path, index);
                changed = true;
            }
            if is_input_device {
                let label = self.text.get("input-device-add-connected");
                let available = input_devices::available_devices(
                    &self.input_devices,
                    &entries,
                    &external_devices,
                    None,
                );
                let picked = ui
                    .add_enabled_ui(editable, |ui| {
                        pick_connected_device(
                            ui,
                            &self.text,
                            ("input device add connected", &opt.path),
                            &label,
                            &label,
                            &available,
                            !self.input_devices.is_empty(),
                            self.refreshing_input_devices,
                            &mut request_refresh_devices,
                        )
                    })
                    .inner;
                if let Some(device_name) = picked {
                    let index =
                        list::add(&mut entries, input_devices::entry_for_device(&device_name));
                    self.lists.on_add(&opt.path, index);
                    changed = true;
                }
            }
            if is_window_rule {
                let label = self.text.get("window-rule-add-open");
                let picked = ui
                    .add_enabled_ui(editable, |ui| {
                        pick_open_window(
                            ui,
                            &self.text,
                            ("window rule add open", &opt.path),
                            &label,
                            &label,
                            &self.open_windows,
                            self.refreshing_windows,
                            &mut request_refresh_windows,
                        )
                    })
                    .inner;
                if let Some(app_id) = picked {
                    let index = list::add(&mut entries, windows::rule_for_app(&app_id));
                    self.lists.on_add(&opt.path, index);
                    changed = true;
                }
            }
            if is_layer_rule {
                let label = self.text.get("layer-rule-add-open");
                let picked = ui
                    .add_enabled_ui(editable, |ui| {
                        pick_open_panel(
                            ui,
                            &self.text,
                            ("layer rule add open", &opt.path),
                            &label,
                            &label,
                            &self.open_layers,
                            self.refreshing_layers,
                            &mut request_refresh_layers,
                        )
                    })
                    .inner;
                if let Some(namespace) = picked {
                    let index = list::add(&mut entries, layers::rule_for_panel(&namespace));
                    self.lists.on_add(&opt.path, index);
                    changed = true;
                }
            }
        });
        ui.separator();

        if entries.is_empty() {
            ui.weak(self.text.get("list-empty"));
            ui.separator();
        } else {
            let mut action = None;
            let total = entries.len();
            let entries_snapshot = if is_input_device || is_workspace || is_scratchpad {
                entries.clone()
            } else {
                Vec::new()
            };
            let mut device_attempt_updates: Vec<(usize, Option<String>)> = Vec::new();
            let mut workspace_monitor_updates: Vec<(usize, String, bool)> = Vec::new();
            let mut sandbox_input_updates: Vec<(usize, String)> = Vec::new();
            let mut sandbox_error_updates: Vec<(usize, Option<AddPermissionError>)> = Vec::new();
            let mut effects_to_include: Vec<String> = Vec::new();
            let rows: Vec<_> = entries
                .iter()
                .enumerate()
                .map(|(i, entry)| {
                    let (subject, details) = summary_parts(&self.text, entry, &opt.path, &options);
                    let mut lead = Vec::new();
                    let mut number = String::new();
                    if is_ordered_rule {
                        number = (i + 1).to_string();
                        number = self.text.with("window-rule-order", &[("number", &number)]);
                        lead.push(RichText::new(format!("{number}   ")).weak());
                    }
                    // Without a subject, the settings are all there is to tell entries apart.
                    let (subject, details) = match (subject.is_empty(), details.is_empty()) {
                        (true, true) => (self.text.get("list-entry-empty"), details),
                        (true, false) => (details, String::new()),
                        _ => (subject, details),
                    };
                    lead.push(RichText::new(subject).strong());
                    (lead, details, number)
                })
                .collect();
            let lead_width = row::lead_width(ui, rows.iter().map(|(lead, ..)| lead.clone()));
            for ((i, entry), (lead, details, number)) in entries.iter_mut().enumerate().zip(rows) {
                let summary = format_summary(&self.text, entry, &opt.path, &options);
                let expanded = self.lists.is_expanded(&opt.path, i);
                ui.push_id((&opt.path, i), |ui| {
                    let spoken = if expanded {
                        "list-collapse-name"
                    } else {
                        "list-expand-name"
                    };
                    let row = Row {
                        lead,
                        text: &details,
                        details: "",
                        max_rows: usize::MAX,
                        below: "",
                        spoken: &self.text.with(spoken, &[("summary", &summary)]),
                        description: &number,
                        open: expanded,
                    };
                    let toggle = row.show(ui, lead_width);
                    if toggle.clicked() {
                        // The entry is still drawn below, which finishes an edit in it.
                        leave_field(&toggle);
                        self.lists.toggle(&opt.path, i);
                        ui.ctx().request_repaint();
                    }

                    if is_workspace
                        && workspaces::entry_has_duplicate_name(
                            &entries_snapshot,
                            &external_workspaces,
                            i,
                        )
                    {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            self.text.get("workspace-duplicate-badge"),
                        );
                    }
                    if is_scratchpad
                        && scratchpads::entry_has_duplicate_name(
                            &entries_snapshot,
                            &external_scratchpads,
                            i,
                        )
                    {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            self.text.get("scratchpad-duplicate-badge"),
                        );
                    }
                    if is_sandbox_rule && !sandbox::has_effective_permissions(entry) {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            self.text.get("sandbox-empty-permissions-badge"),
                        );
                    }

                    if expanded {
                        ui.add_space(4.0);
                        ui.indent((&opt.path, "entry", i), |ui| {
                            ui.horizontal_wrapped(|ui| {
                                let up = ui.add_enabled(
                                    editable && i > 0,
                                    egui::Button::new(self.text.get("move-earlier")).small(),
                                );
                                let up_name = self
                                    .text
                                    .with("list-move-up-name", &[("summary", &summary)]);
                                ui.ctx()
                                    .accesskit_node_builder(up.id, |node| node.set_label(up_name));
                                if up.clicked() {
                                    action = Some(ListAction::MoveUp(i));
                                }

                                let down = ui.add_enabled(
                                    editable && i + 1 < total,
                                    egui::Button::new(self.text.get("list-move-down")).small(),
                                );
                                let down_name = self
                                    .text
                                    .with("list-move-down-name", &[("summary", &summary)]);
                                ui.ctx().accesskit_node_builder(down.id, |node| {
                                    node.set_label(down_name)
                                });
                                if down.clicked() {
                                    action = Some(ListAction::MoveDown(i));
                                }

                                let copy = ui.add_enabled(
                                    editable,
                                    egui::Button::new(self.text.get("list-copy")).small(),
                                );
                                let copy_name =
                                    self.text.with("list-copy-name", &[("summary", &summary)]);
                                ui.ctx().accesskit_node_builder(copy.id, |node| {
                                    node.set_label(copy_name)
                                });
                                if copy.clicked() {
                                    leave_field(&copy);
                                    action = Some(ListAction::Copy(i));
                                }

                                let remove = ui.add_enabled(
                                    editable,
                                    egui::Button::new(self.text.get("remove")).small(),
                                );
                                let remove_name =
                                    self.text.with("list-remove-name", &[("summary", &summary)]);
                                ui.ctx().accesskit_node_builder(remove.id, |node| {
                                    node.set_label(remove_name)
                                });
                                if remove.clicked() {
                                    action = Some(ListAction::Remove(i));
                                }
                            });
                            ui.add_space(4.0);
                            if self.entry_body(
                                ui,
                                &opt.path,
                                i,
                                &summary,
                                entry,
                                &entries_snapshot,
                                &external_devices,
                                &external_workspaces,
                                &external_scratchpads,
                                &options,
                                known,
                                editable,
                                &mut request_refresh_windows,
                                &mut request_refresh_layers,
                                &mut request_refresh_devices,
                                &mut device_attempt_updates,
                                &mut workspace_monitor_updates,
                                &mut sandbox_input_updates,
                                &mut sandbox_error_updates,
                                &mut effects_to_include,
                            ) {
                                changed = true;
                            }
                        });
                        ui.add_space(8.0);
                    }
                });
            }
            ui.separator();

            for effect_name in effects_to_include {
                umbriel_config_core::effects::ensure_bundled_included(
                    &self.loaded.owned,
                    &mut self.loaded.effect_includes,
                    &self.loaded.external,
                    &self.loaded.external_entries,
                    &self.bundled_effects,
                    &effect_name,
                );
            }
            for (idx, attempt) in device_attempt_updates {
                match attempt {
                    Some(name) => {
                        self.lists.duplicate_device_attempt.insert(idx, name);
                    }
                    None => {
                        self.lists.duplicate_device_attempt.remove(&idx);
                    }
                }
            }
            for (idx, rel_key, pending) in workspace_monitor_updates {
                self.lists
                    .set_pending_workspace_monitor(idx, rel_key, pending);
            }
            for (idx, text) in sandbox_input_updates {
                if text.is_empty() {
                    self.lists.sandbox_custom_input.remove(&idx);
                } else {
                    self.lists.sandbox_custom_input.insert(idx, text);
                }
            }
            for (idx, err) in sandbox_error_updates {
                match err {
                    Some(err) => {
                        self.lists.sandbox_custom_error.insert(idx, err);
                    }
                    None => {
                        self.lists.sandbox_custom_error.remove(&idx);
                    }
                }
            }

            if let Some(action) = action {
                match action {
                    ListAction::Copy(i) => {
                        let copied = if is_input_device {
                            input_devices::copy_entry(&mut entries, i)
                        } else if is_workspace {
                            workspaces::copy_entry(&mut entries, i)
                        } else if is_scratchpad {
                            scratchpads::copy_entry(&mut entries, i)
                        } else {
                            list::copy(&mut entries, i)
                        };
                        if let Some(copied) = copied {
                            self.lists.on_copy(&opt.path, copied);
                            changed = true;
                        }
                    }
                    ListAction::Remove(i) => {
                        if list::remove(&mut entries, i).is_some() {
                            self.lists.on_remove(&opt.path, i);
                            changed = true;
                        }
                    }
                    ListAction::MoveUp(i) => {
                        if let Some(target) = list::move_up(&mut entries, i) {
                            self.lists.on_swap(&opt.path, i, target);
                            changed = true;
                        }
                    }
                    ListAction::MoveDown(i) => {
                        if let Some(target) = list::move_down(&mut entries, i) {
                            self.lists.on_swap(&opt.path, i, target);
                            changed = true;
                        }
                    }
                }
            }
        }

        if changed {
            list::set_entries(&mut self.loaded.owned, &path, entries);
            self.message.clear();
        }
        if request_refresh_windows {
            self.refresh_windows(ui.ctx());
        }
        if request_refresh_layers {
            self.refresh_layers(ui.ctx());
        }
        if request_refresh_devices {
            self.refresh_input_devices(ui.ctx());
        }
    }

    #[allow(clippy::too_many_arguments)]
    fn entry_body(
        &self,
        ui: &mut egui::Ui,
        collection: &str,
        index: usize,
        summary: &str,
        entry: &mut Table,
        entries_snapshot: &[Table],
        external_devices: &BTreeSet<String>,
        external_workspaces: &BTreeSet<String>,
        external_scratchpads: &BTreeSet<String>,
        options: &[Opt],
        known: &Known,
        editable: bool,
        request_refresh_windows: &mut bool,
        request_refresh_layers: &mut bool,
        request_refresh_devices: &mut bool,
        device_attempt_updates: &mut Vec<(usize, Option<String>)>,
        workspace_monitor_updates: &mut Vec<(usize, String, bool)>,
        sandbox_input_updates: &mut Vec<(usize, String)>,
        sandbox_error_updates: &mut Vec<(usize, Option<AddPermissionError>)>,
        effects_to_include: &mut Vec<String>,
    ) -> bool {
        let mut changed = false;
        if collection == "security_context_rule" && sandbox::is_broad_rule(entry) {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                self.text.get("sandbox-broad-rule-warning"),
            );
            ui.add_space(4.0);
        }
        let present: Vec<&Opt> = if collection == "workspace" {
            options
                .iter()
                .filter(|opt| {
                    list::relative_segments(collection, &opt.path).is_some_and(|rel| {
                        value::get(entry, &rel).is_some()
                            || self
                                .lists
                                .is_pending_workspace_monitor(index, &value::dotted(&rel))
                    })
                })
                .collect()
        } else {
            list::present_options(entry, collection, options)
        };
        if present.is_empty() {
            ui.weak(self.text.get("list-entry-no-settings"));
        } else {
            let mut to_remove: Option<Vec<String>> = None;
            let mut to_update: Option<(Vec<String>, Value)> = None;
            for child in present {
                let Some(rel) = list::relative_segments(collection, &child.path) else {
                    continue;
                };
                let rel_key = value::dotted(&rel);
                let is_pending = collection == "workspace"
                    && value::get(entry, &rel).is_none()
                    && self.lists.is_pending_workspace_monitor(index, &rel_key);
                let Some(current) = value::get(entry, &rel)
                    .cloned()
                    .or_else(|| is_pending.then(|| Value::String(String::new())))
                else {
                    continue;
                };
                let keyboard = match control::kind(child) {
                    Some(Kind::Keyboard(_)) => Some(self.device_layouts(entry)),
                    _ => None,
                };
                let current = keyboard.map_or(current, |both| both.to_table().into());
                let field_key = format!("{collection}[{index}].{rel_key}");
                ui.horizontal(|ui| {
                    let (name, description) = self.text.setting(&child.path);
                    let width =
                        control::name_width(ui, &self.text.get("remove")).clamp(180.0, 480.0);
                    let label = ui
                        .vertical(|ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = RichText::new(&name).strong();
                            let heading = config_path::name(ui, title, &child.path);
                            if !description.is_empty() {
                                ui.label(&description);
                            }
                            config_path::if_unnamed(ui, &self.text, &child.path, &child.path);
                            heading.id
                        })
                        .inner;
                    let field = Field {
                        opt: child,
                        key: &field_key,
                        label,
                        text: &self.text,
                        known,
                        monitor: None,
                        finish: self.finish,
                        unfinished: &self.unfinished,
                        full_name: None,
                    };
                    ui.add_enabled_ui(editable, |ui| {
                        ui.spacing_mut().slider_width = 150.0;
                        if control::kind(child).is_none() {
                            ui.weak(self.text.get("no-editor"));
                        } else if child.path == "window_rule[].match.app_id"
                            || child.path == "security_context_rule[].match.app_id"
                        {
                            ui.vertical(|ui| {
                                if let Some(new) = field.show(ui, &current) {
                                    to_update = Some((rel.clone(), new));
                                }
                                let pick_label = self.text.get("window-rule-pick-open");
                                let pick_name = self
                                    .text
                                    .with("window-rule-pick-open-name", &[("summary", summary)]);
                                if let Some(app_id) = pick_open_window(
                                    ui,
                                    &self.text,
                                    ("window rule pick open", collection, index),
                                    &pick_label,
                                    &pick_name,
                                    &self.open_windows,
                                    self.refreshing_windows,
                                    request_refresh_windows,
                                ) {
                                    let updated = windows::apply_app_id(Some(&current), &app_id);
                                    to_update = Some((rel.clone(), updated));
                                }
                            });
                        } else if child.path == "security_context_rule[].allow_globals" {
                            let globals = sandbox::allowed_globals(entry);
                            let mut custom_input = self
                                .lists
                                .sandbox_custom_input
                                .get(&index)
                                .cloned()
                                .unwrap_or_default();
                            let prev_custom_input = custom_input.clone();
                            let custom_error = self.lists.sandbox_custom_error.get(&index).copied();
                            let mut next_error = custom_error;
                            if let Some(updated_globals) = sandbox_permissions_editor(
                                ui,
                                &self.text,
                                index,
                                summary,
                                &globals,
                                &mut custom_input,
                                &mut next_error,
                            ) {
                                to_update = Some((rel.clone(), sandbox::to_value(updated_globals)));
                            }
                            if custom_input != prev_custom_input {
                                sandbox_input_updates.push((index, custom_input));
                            }
                            if next_error != custom_error {
                                sandbox_error_updates.push((index, next_error));
                            }
                        } else if child.path == "layer_rule[].match.namespace" {
                            ui.vertical(|ui| {
                                if let Some(new) = field.show(ui, &current) {
                                    to_update = Some((rel.clone(), new));
                                }
                                let pick_label = self.text.get("layer-rule-pick-open");
                                let pick_name = self
                                    .text
                                    .with("layer-rule-pick-open-name", &[("summary", summary)]);
                                if let Some(namespace) = pick_open_panel(
                                    ui,
                                    &self.text,
                                    ("layer rule pick open", collection, index),
                                    &pick_label,
                                    &pick_name,
                                    &self.open_layers,
                                    self.refreshing_layers,
                                    request_refresh_layers,
                                ) {
                                    let updated =
                                        layers::apply_namespace(Some(&current), &namespace);
                                    to_update = Some((rel.clone(), updated));
                                }
                            });
                        } else if child.path == "input.device[].name" {
                            ui.vertical(|ui| {
                                if let Some(new) = field.show(ui, &current) {
                                    let is_dup = new.as_str().is_some_and(|name| {
                                        input_devices::is_name_used(
                                            entries_snapshot,
                                            external_devices,
                                            name,
                                            Some(index),
                                        )
                                    });
                                    if is_dup {
                                        if let Some(name) = new.as_str() {
                                            device_attempt_updates
                                                .push((index, Some(name.to_owned())));
                                        }
                                    } else {
                                        to_update = Some((rel.clone(), new));
                                        device_attempt_updates.push((index, None));
                                    }
                                }
                                let available = input_devices::available_devices(
                                    &self.input_devices,
                                    entries_snapshot,
                                    external_devices,
                                    Some(index),
                                );
                                let pick_label = self.text.get("input-device-pick-connected");
                                let pick_name = self.text.with(
                                    "input-device-pick-connected-name",
                                    &[("summary", summary)],
                                );
                                if let Some(device_name) = pick_connected_device(
                                    ui,
                                    &self.text,
                                    ("input device pick connected", collection, index),
                                    &pick_label,
                                    &pick_name,
                                    &available,
                                    !self.input_devices.is_empty(),
                                    self.refreshing_input_devices,
                                    request_refresh_devices,
                                ) && !input_devices::is_name_used(
                                    entries_snapshot,
                                    external_devices,
                                    &device_name,
                                    Some(index),
                                ) {
                                    to_update = Some((rel.clone(), Value::String(device_name)));
                                    device_attempt_updates.push((index, None));
                                }
                                if let Some(attempted) =
                                    self.lists.duplicate_device_attempt.get(&index)
                                {
                                    ui.colored_label(
                                        ui.visuals().warn_fg_color,
                                        self.text.with(
                                            "input-device-duplicate-attempted",
                                            &[("device", attempted)],
                                        ),
                                    );
                                } else if input_devices::entry_name(entry).is_some_and(|name| {
                                    input_devices::is_name_used(
                                        entries_snapshot,
                                        external_devices,
                                        name,
                                        Some(index),
                                    )
                                }) {
                                    ui.colored_label(
                                        ui.visuals().warn_fg_color,
                                        self.text.get("input-device-duplicate"),
                                    );
                                }
                            });
                        } else if child.path == "workspace[].name" {
                            ui.vertical(|ui| {
                                if let Some(new) = field.show(ui, &current) {
                                    to_update = Some((rel.clone(), new));
                                }
                                if workspaces::entry_has_duplicate_name(
                                    entries_snapshot,
                                    external_workspaces,
                                    index,
                                ) {
                                    ui.colored_label(
                                        ui.visuals().warn_fg_color,
                                        self.text.get("workspace-duplicate"),
                                    );
                                }
                            });
                        } else if child.path == "scratchpad[].name" {
                            ui.vertical(|ui| {
                                if let Some(new) = field.show(ui, &current) {
                                    to_update = Some((rel.clone(), new));
                                }
                                if scratchpads::entry_has_duplicate_name(
                                    entries_snapshot,
                                    external_scratchpads,
                                    index,
                                ) {
                                    ui.colored_label(
                                        ui.visuals().warn_fg_color,
                                        self.text.get("scratchpad-duplicate"),
                                    );
                                }
                            });
                        } else if child.path == "workspace[].home_output"
                            || child.path == "workspace[].output"
                        {
                            if let Some(new) = field.show(ui, &current) {
                                if new.as_str() == Some("") {
                                    to_remove = Some(rel.clone());
                                } else {
                                    to_update = Some((rel.clone(), new));
                                }
                            }
                        } else if let Some(new) = field.show(ui, &current) {
                            if child.format.as_deref() == Some("effect")
                                && let Some(effect_name) = new.as_str()
                                && !effect_name.is_empty()
                            {
                                effects_to_include.push(effect_name.to_owned());
                            }
                            to_update = Some((rel.clone(), new));
                        }
                        let remove = ui.small_button(self.text.get("remove"));
                        let remove_name = self
                            .text
                            .with("list-setting-remove-name", &[("setting", &name)]);
                        ui.ctx()
                            .accesskit_node_builder(remove.id, |node| node.set_label(remove_name));
                        if remove.clicked() {
                            to_remove = Some(rel.clone());
                        }
                    });
                });
                ui.add_space(2.0);
            }
            if let Some((rel, new)) = to_update {
                match new {
                    Value::Table(both) if is_keyboard(collection, &rel) => entry.extend(both),
                    new => value::set(entry, &rel, new),
                }
                if collection == "workspace"
                    && matches!(rel.as_slice(), [k] if k == "home_output" || k == "output")
                {
                    workspace_monitor_updates.push((index, value::dotted(&rel), false));
                }
                changed = true;
            }
            if let Some(rel) = to_remove {
                if is_keyboard(collection, &rel) {
                    // Umbriel would combine the one left with the other of all keyboards.
                    changed |= entry.remove("layout").is_some();
                    changed |= entry.remove("variant").is_some();
                } else if value::get(entry, &rel).is_some() {
                    value::unset(entry, &rel);
                    changed = true;
                }
                if collection == "input.device" && rel.as_slice() == ["name"] {
                    device_attempt_updates.push((index, None));
                }
                if collection == "workspace"
                    && matches!(rel.as_slice(), [k] if k == "home_output" || k == "output")
                {
                    workspace_monitor_updates.push((index, value::dotted(&rel), false));
                }
                if collection == "security_context_rule" && rel.as_slice() == ["allow_globals"] {
                    sandbox_input_updates.push((index, String::new()));
                    sandbox_error_updates.push((index, None));
                }
            }
        }
        if collection == "security_context_rule"
            && value::get(entry, &["allow_globals".into()]).is_none()
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                self.text.get("sandbox-empty-permissions-warning"),
            );
        }

        let available_all = if collection == "input.device" {
            input_devices::available_options(entry, options, &self.input_devices)
        } else if collection == "workspace" {
            workspaces::available_options(entry, options)
        } else {
            list::available_options(entry, collection, options)
        };
        let available: Vec<&Opt> = available_all
            .into_iter()
            .filter(|opt| control::kind(opt).is_some())
            .filter(|opt| {
                !(collection == "workspace"
                    && list::relative_segments(collection, &opt.path).is_some_and(|rel| {
                        self.lists
                            .is_pending_workspace_monitor(index, &value::dotted(&rel))
                    }))
            })
            .collect();
        if !available.is_empty() {
            ui.add_space(4.0);
            let picked = ui
                .add_enabled_ui(editable, |ui| {
                    pick_setting(ui, &self.text, collection, index, &available)
                })
                .inner;
            if let Some(chosen) = picked
                && let Some(rel) = list::relative_segments(collection, &chosen.path)
            {
                if chosen.path == "workspace[].home_output" || chosen.path == "workspace[].output" {
                    if let Some(first) = known.monitors.first() {
                        value::set(entry, &rel, Value::String(first.name.clone()));
                        changed = true;
                    } else {
                        workspace_monitor_updates.push((index, value::dotted(&rel), true));
                    }
                } else if is_keyboard(collection, &rel) {
                    entry.extend(self.device_layouts(entry).to_table());
                    changed = true;
                } else {
                    let initial = if let Some(global_path) =
                        workspaces::global_layout_path(&chosen.path)
                            .or_else(|| scratchpads::global_layout_path(&chosen.path))
                            .or_else(|| windows::global_font_path(&chosen.path))
                        && let Some(global_opt) = self.schema.option(&global_path)
                        && let Some(default_val) = control::default(global_opt)
                    {
                        default_val
                    } else {
                        control::initial(chosen)
                    };
                    value::set(entry, &rel, initial);
                    changed = true;
                }
            }
        }
        changed
    }

    /// The layouts and variants of an input device. Umbriel takes either from the settings for all
    /// keyboards when the device does not have it.
    fn device_layouts(&self, entry: &Table) -> Layouts {
        let shared = self.keyboard_layouts().to_table();
        let [layout, variant] = ["layout", "variant"].map(|key| {
            let value = entry.get(key).or_else(|| shared.get(key));
            value.and_then(Value::as_str).unwrap_or_default()
        });
        Layouts::parse(layout, variant)
    }
}

/// Whether this is the layout or the variant of an input device, which only change together.
fn is_keyboard(collection: &str, rel: &[String]) -> bool {
    collection == "input.device" && matches!(rel, [key] if key == "layout" || key == "variant")
}

/// Menu of currently open apps reported by Umbriel, with a refresh button.
#[allow(clippy::too_many_arguments)]
fn pick_open_window(
    ui: &mut egui::Ui,
    text: &Text,
    id_salt: impl egui::AsIdSalt,
    button_text: &str,
    accessible_name: &str,
    open_windows: &[OpenWindow],
    refreshing: bool,
    request_refresh: &mut bool,
) -> Option<String> {
    let apps = windows::unique_apps(open_windows);
    let menu = egui::ComboBox::from_id_salt(id_salt)
        .selected_text(button_text)
        .width(220.0)
        .height(320.0)
        .truncate()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.set_width(340.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            if ui
                .add_enabled(
                    !refreshing,
                    egui::Button::new(text.get("window-rule-open-refresh")).small(),
                )
                .clicked()
            {
                *request_refresh = true;
            }
            ui.separator();
            let mut picked = None;
            if apps.is_empty() {
                ui.weak(text.get("window-rule-open-empty"));
            } else {
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for app in &apps {
                            let label = if app.title.is_empty() || app.title == app.app_id {
                                app.app_id.clone()
                            } else {
                                text.with(
                                    "window-rule-open-item",
                                    &[("app", &app.app_id), ("title", &app.title)],
                                )
                            };
                            let width = ui.available_width();
                            let button = egui::Button::selectable(false, label)
                                .min_size(egui::vec2(width, 0.0));
                            if ui.add(button).clicked() {
                                picked = Some(app.app_id.clone());
                            }
                        }
                    });
            }
            if picked.is_some() {
                ui.close();
            }
            picked
        });
    ui.ctx()
        .accesskit_node_builder(menu.response.id, |node| node.set_label(accessible_name));
    menu.inner.flatten()
}

/// Menu of currently open panels reported by Umbriel, with a refresh button.
#[allow(clippy::too_many_arguments)]
fn pick_open_panel(
    ui: &mut egui::Ui,
    text: &Text,
    id_salt: impl egui::AsIdSalt,
    button_text: &str,
    accessible_name: &str,
    open_layers: &[OpenLayer],
    refreshing: bool,
    request_refresh: &mut bool,
) -> Option<String> {
    let panels = layers::unique_panels(open_layers);
    let menu = egui::ComboBox::from_id_salt(id_salt)
        .selected_text(button_text)
        .width(220.0)
        .height(320.0)
        .truncate()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.set_width(340.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            if ui
                .add_enabled(
                    !refreshing,
                    egui::Button::new(text.get("window-rule-open-refresh")).small(),
                )
                .clicked()
            {
                *request_refresh = true;
            }
            ui.separator();
            let mut picked = None;
            if panels.is_empty() {
                ui.weak(text.get("layer-rule-open-empty"));
            } else {
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for panel in &panels {
                            let label = if panel.layer.is_empty() {
                                panel.namespace.clone()
                            } else {
                                let layer = text.choice("layer_rule[].match.layer", &panel.layer);
                                text.with(
                                    "layer-rule-open-item",
                                    &[("panel", &panel.namespace), ("layer", &layer)],
                                )
                            };
                            let width = ui.available_width();
                            let button = egui::Button::selectable(false, label)
                                .min_size(egui::vec2(width, 0.0));
                            if ui.add(button).clicked() {
                                picked = Some(panel.namespace.clone());
                            }
                        }
                    });
            }
            if picked.is_some() {
                ui.close();
            }
            picked
        });
    ui.ctx()
        .accesskit_node_builder(menu.response.id, |node| node.set_label(accessible_name));
    menu.inner.flatten()
}

/// Menu of connected input devices read from `/sys/class/input`, with a refresh button.
#[allow(clippy::too_many_arguments)]
fn pick_connected_device(
    ui: &mut egui::Ui,
    text: &Text,
    id_salt: impl egui::AsIdSalt,
    button_text: &str,
    accessible_name: &str,
    available: &[&InputDevice],
    any_connected: bool,
    refreshing: bool,
    request_refresh: &mut bool,
) -> Option<String> {
    let menu = egui::ComboBox::from_id_salt(id_salt)
        .selected_text(button_text)
        .width(220.0)
        .height(320.0)
        .truncate()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.set_width(340.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            if ui
                .add_enabled(
                    !refreshing,
                    egui::Button::new(text.get("window-rule-open-refresh")).small(),
                )
                .clicked()
            {
                *request_refresh = true;
            }
            ui.separator();
            let mut picked = None;
            if !any_connected {
                ui.weak(text.get("input-device-connected-empty"));
            } else if available.is_empty() {
                ui.weak(text.get("input-device-connected-all-added"));
            } else {
                egui::ScrollArea::vertical()
                    .max_height(260.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for device in available {
                            let kind = format_device_kinds(text, device.kinds);
                            let label = if kind.is_empty() {
                                device.name.clone()
                            } else {
                                text.with(
                                    "input-device-connected-item",
                                    &[("device", &device.name), ("kind", &kind)],
                                )
                            };
                            let width = ui.available_width();
                            let button = egui::Button::selectable(false, label)
                                .min_size(egui::vec2(width, 0.0));
                            if ui.add(button).clicked() {
                                picked = Some(device.name.clone());
                            }
                        }
                    });
            }
            if picked.is_some() {
                ui.close();
            }
            picked
        });
    ui.ctx()
        .accesskit_node_builder(menu.response.id, |node| node.set_label(accessible_name));
    menu.inner.flatten()
}

fn format_device_kinds(text: &Text, kinds: DeviceKinds) -> String {
    let mut parts = Vec::new();
    if kinds.keyboard {
        parts.push(text.get("input-device-kind-keyboard"));
    }
    if kinds.mouse {
        parts.push(text.get("input-device-kind-mouse"));
    }
    if kinds.touchpad {
        parts.push(text.get("input-device-kind-touchpad"));
    }
    text.list(&parts)
}

/// Editor for `security_context_rule[].allow_globals`: shows granted permissions with plain
/// names and descriptions of what the app gains, a searchable picker for known permissions, and
/// a custom Wayland global input.
fn sandbox_permissions_editor(
    ui: &mut egui::Ui,
    text: &Text,
    index: usize,
    summary: &str,
    globals: &[String],
    custom_input: &mut String,
    custom_error: &mut Option<AddPermissionError>,
) -> Option<Vec<String>> {
    let mut updated = None;
    ui.vertical(|ui| {
        ui.set_max_width((ui.available_width() - 72.0).max(220.0));
        let mut remove_idx = None;
        for (g_idx, global) in globals.iter().enumerate() {
            ui.push_id(("sandbox perm", index, g_idx), |ui| {
                let known = text.sandbox_permission(global);
                let display_name = known
                    .as_ref()
                    .map(|(name, _)| name.as_str())
                    .unwrap_or(global.as_str());
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 1.0;
                    ui.horizontal_wrapped(|ui| {
                        ui.label(RichText::new(display_name).strong());
                        let remove = ui.small_button(text.get("remove"));
                        let remove_name = text.with(
                            "sandbox-permission-remove-name",
                            &[("permission", display_name)],
                        );
                        ui.ctx()
                            .accesskit_node_builder(remove.id, |node| node.set_label(remove_name));
                        if remove.clicked() {
                            remove_idx = Some(g_idx);
                        }
                    });
                    if let Some((_, description)) = &known {
                        ui.label(description);
                        ui.label(RichText::new(global).monospace().size(10.0).weak());
                    } else {
                        ui.weak(text.get("sandbox-permission-custom-note"));
                    }
                    if sandbox::is_blocked_global(global) {
                        ui.colored_label(
                            ui.visuals().warn_fg_color,
                            text.get("sandbox-permission-blocked"),
                        );
                    }
                });
            });
            ui.add_space(4.0);
        }
        if let Some(rm) = remove_idx
            && let Some(next) = sandbox::remove_permission(globals, rm)
        {
            updated = Some(next);
            *custom_error = None;
        }

        if !globals
            .iter()
            .any(|g| !g.trim().is_empty() && !sandbox::is_blocked_global(g))
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                text.get("sandbox-empty-permissions-warning"),
            );
        }

        let available = sandbox::available_permissions(globals);
        if !available.is_empty()
            && let Some(chosen) = pick_sandbox_permission(ui, text, index, summary, &available)
            && let Ok(next) = sandbox::add_permission(globals, chosen)
        {
            updated = Some(next);
            *custom_error = None;
        }

        ui.horizontal(|ui| {
            let input_name = text.with("sandbox-permission-custom-name", &[("summary", summary)]);
            let edit = ui.add(
                egui::TextEdit::singleline(custom_input)
                    .hint_text(text.get("sandbox-permission-custom-placeholder"))
                    .desired_width(180.0),
            );
            ui.ctx()
                .accesskit_node_builder(edit.id, |node| node.set_label(input_name));
            if edit.changed() {
                *custom_error = None;
            }
            let enter = edit.lost_focus() && ui.input(|i| i.key_pressed(egui::Key::Enter));
            let add_clicked = ui
                .small_button(text.get("sandbox-permission-custom-add"))
                .clicked();
            if enter || add_clicked {
                match sandbox::add_permission(globals, custom_input) {
                    Ok(next) => {
                        updated = Some(next);
                        custom_input.clear();
                        *custom_error = None;
                    }
                    Err(AddPermissionError::Empty) => {
                        *custom_error = None;
                    }
                    Err(err) => {
                        *custom_error = Some(err);
                    }
                }
            }
        });
        if let Some(err) = *custom_error {
            let msg = match err {
                AddPermissionError::Blocked => text.get("sandbox-permission-blocked"),
                AddPermissionError::Duplicate => text.get("sandbox-permission-duplicate"),
                AddPermissionError::Empty => String::new(),
            };
            if !msg.is_empty() {
                ui.colored_label(ui.visuals().warn_fg_color, msg);
            }
        }
    });
    updated
}

/// Searchable menu of known Wayland permissions not yet granted on this rule.
fn pick_sandbox_permission(
    ui: &mut egui::Ui,
    text: &Text,
    index: usize,
    summary: &str,
    available: &[&'static str],
) -> Option<&'static str> {
    let label = text.get("sandbox-permission-add");
    let accessible_name = text.with("sandbox-permission-add-name", &[("summary", summary)]);
    let search_id = egui::Id::unique(("sandbox permission search", index));
    let menu = egui::ComboBox::from_id_salt(("sandbox add permission", index))
        .selected_text(label)
        .width(220.0)
        .height(360.0)
        .truncate()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.set_width(360.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            let query = ui.data(|d| d.get_temp::<String>(search_id));
            let opened = query.is_none();
            let mut query = query.unwrap_or_default();
            let search_label = text.get("sandbox-permission-search");
            let search = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .hint_text(search_label.clone())
                    .desired_width(f32::INFINITY),
            );
            ui.ctx()
                .accesskit_node_builder(search.id, |node| node.set_label(search_label));
            if opened {
                search.request_focus();
            }
            let needle = query.trim().to_lowercase();
            let words: Vec<&str> = needle.split_whitespace().collect();
            let mut picked = None;
            let mut shown_any = false;
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for &global in available {
                        let (name, description) = text
                            .sandbox_permission(global)
                            .unwrap_or_else(|| (global.to_owned(), String::new()));
                        let haystack = format!("{name} {description} {global}").to_lowercase();
                        if !words.iter().all(|w| haystack.contains(w)) {
                            continue;
                        }
                        shown_any = true;
                        let width = ui.available_width();
                        let button = egui::Button::selectable(false, RichText::new(&name).strong())
                            .min_size(egui::vec2(width, 0.0));
                        if ui.add(button).clicked() {
                            picked = Some(global);
                        }
                        if !description.is_empty() {
                            ui.label(&description);
                        }
                        ui.label(RichText::new(global).monospace().size(10.0).weak());
                        ui.add_space(4.0);
                    }
                    if !shown_any {
                        ui.label(text.get("nothing-found"));
                    }
                });
            ui.data_mut(|d| d.insert_temp(search_id, query));
            if picked.is_some() {
                ui.close();
            }
            picked
        });
    ui.ctx()
        .accesskit_node_builder(menu.response.id, |node| node.set_label(accessible_name));
    if menu.inner.is_none() {
        ui.data_mut(|d| d.remove::<String>(search_id));
    }
    menu.inner.flatten()
}

/// Searchable menu of schema settings not yet present on this entry.
fn pick_setting<'a>(
    ui: &mut egui::Ui,
    text: &Text,
    collection: &str,
    index: usize,
    available: &[&'a Opt],
) -> Option<&'a Opt> {
    let label = text.get("list-add-setting");
    let search_id = egui::Id::unique(("list setting search", collection, index));
    let menu = egui::ComboBox::from_id_salt(("list add setting", collection, index))
        .selected_text(label.clone())
        .width(240.0)
        .height(360.0)
        .truncate()
        .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
        .show_ui(ui, |ui| {
            ui.set_width(320.0);
            ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
            let query = ui.data(|d| d.get_temp::<String>(search_id));
            let opened = query.is_none();
            let mut query = query.unwrap_or_default();
            let search_label = text.get("list-add-setting-search");
            let search = ui.add(
                egui::TextEdit::singleline(&mut query)
                    .hint_text(search_label.clone())
                    .desired_width(f32::INFINITY),
            );
            ui.ctx()
                .accesskit_node_builder(search.id, |node| node.set_label(search_label));
            if opened {
                search.request_focus();
            }
            let needle = query.trim().to_lowercase();
            let words: Vec<&str> = needle.split_whitespace().collect();
            let mut picked = None;
            let mut shown_any = false;
            egui::ScrollArea::vertical()
                .max_height(280.0)
                .auto_shrink([false, true])
                .show(ui, |ui| {
                    for &opt in available {
                        let (name, description) = text.setting(&opt.path);
                        let rel = list::relative_segments(collection, &opt.path)
                            .map(|s| value::dotted(&s))
                            .unwrap_or_else(|| opt.path.clone());
                        let haystack = format!("{name} {description} {rel}").to_lowercase();
                        if !words.iter().all(|w| haystack.contains(w)) {
                            continue;
                        }
                        shown_any = true;
                        let width = ui.available_width();
                        let button =
                            egui::Button::selectable(false, name).min_size(egui::vec2(width, 0.0));
                        if ui.add(button).clicked() {
                            picked = Some(opt);
                        }
                        config_path::if_unnamed(ui, text, &opt.path, &opt.path);
                    }
                    if !shown_any {
                        ui.label(text.get("nothing-found"));
                    }
                });
            ui.data_mut(|d| d.insert_temp(search_id, query));
            if picked.is_some() {
                ui.close();
            }
            picked
        });
    ui.ctx()
        .accesskit_node_builder(menu.response.id, |node| node.set_label(label));
    if menu.inner.is_none() {
        ui.data_mut(|d| d.remove::<String>(search_id));
    }
    menu.inner.flatten()
}

/// Formats a readable one-line summary for an entry, such as `"Firefox: Default floating"`.
pub(crate) fn format_summary(
    text: &Text,
    entry: &Table,
    collection: &str,
    options: &[Opt],
) -> String {
    let (subject, details) = summary_parts(text, entry, collection, options);
    match (subject.is_empty(), details.is_empty()) {
        (false, false) => text.with(
            "list-summary",
            &[("subject", &subject), ("details", &details)],
        ),
        (false, true) => text.with("list-summary-only", &[("text", &subject)]),
        (true, false) => text.with("list-summary-only", &[("text", &details)]),
        (true, true) => text.get("list-entry-empty"),
    }
}

/// What an entry is about, and its settings. Each may be empty.
fn summary_parts(
    text: &Text,
    entry: &Table,
    collection: &str,
    options: &[Opt],
) -> (String, String) {
    let summary = list::summarize(entry, collection, options);
    let subject_parts: Vec<String> = summary
        .subjects
        .iter()
        .map(|s| match s {
            SummarySubject::Text(t) => t.clone(),
            SummarySubject::Setting {
                opt_path,
                value,
                is_enum,
            } => format_setting_value(text, opt_path, value, *is_enum),
        })
        .collect();
    let subject = text.list(&subject_parts);

    let shown_details: Vec<String> = summary
        .details
        .iter()
        .take(MAX_SUMMARY_DETAILS)
        .map(|d| format_setting_value(text, &d.opt_path, &d.value, d.is_enum))
        .collect();
    let mut details = text.list(&shown_details);
    let extra = summary.details.len().saturating_sub(MAX_SUMMARY_DETAILS);
    if extra > 0 {
        details = text.with(
            "list-summary-more",
            &[("details", &details), ("count", &extra.to_string())],
        );
    }

    (subject, details)
}

pub(super) fn format_setting_value(
    text: &Text,
    opt_path: &str,
    value: &Value,
    is_enum: bool,
) -> String {
    let name = text.setting(opt_path).0;
    match value {
        Value::Boolean(true) => name,
        Value::Boolean(false) => text.with("list-summary-off", &[("name", &name)]),
        Value::String(s) if is_enum => {
            let worded = text.choice(opt_path, s);
            text.with("list-summary-pair", &[("name", &name), ("value", &worded)])
        }
        Value::String(s) => text.with("list-summary-pair", &[("name", &name), ("value", s)]),
        Value::Integer(n) => text.with(
            "list-summary-pair",
            &[("name", &name), ("value", &n.to_string())],
        ),
        Value::Float(f) => text.with(
            "list-summary-pair",
            &[("name", &name), ("value", &f.to_string())],
        ),
        Value::Array(items) => {
            let formatted: Vec<String> = items
                .iter()
                .filter_map(|item| match item {
                    Value::String(s) if opt_path == "security_context_rule[].allow_globals" => {
                        Some(
                            text.sandbox_permission(s)
                                .map(|(perm_name, _)| perm_name)
                                .unwrap_or_else(|| s.clone()),
                        )
                    }
                    Value::String(s) => Some(s.clone()),
                    Value::Integer(n) => Some(n.to_string()),
                    Value::Float(f) => Some(f.to_string()),
                    Value::Boolean(b) => Some(b.to_string()),
                    _ => None,
                })
                .collect();
            let joined = text.list(&formatted);
            text.with("list-summary-pair", &[("name", &name), ("value", &joined)])
        }
        _ => name,
    }
}

#[cfg(test)]
mod tests {
    use std::fs;

    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{NodeT, Queryable};
    use umbriel_config_core::schema::Opt;
    use umbriel_config_core::store::Store;

    use super::*;
    use crate::app::tests::{managed, settle};

    type Window = Harness<'static, App>;

    fn opt(path: &str, kind: &str) -> Opt {
        Opt {
            path: path.into(),
            kind: kind.into(),
            format: None,
            min: None,
            max: None,
            values: Vec::new(),
            default: None,
        }
    }

    fn open_section(section: &str, config: &str) -> (tempfile::TempDir, Store, Window) {
        let (temp, store, mut ui) = managed(config);
        ui.state_mut().section = section.into();
        ui.run();
        (temp, store, ui)
    }

    fn open_entry(ui: &mut Window, summary: &str) {
        ui.get_by_label(&format!("Edit {summary}")).click();
        ui.run();
    }

    /// The names of all entries for screen readers, from top to bottom.
    fn rows(ui: &Window) -> Vec<String> {
        let mut rows: Vec<_> = ui
            .query_all_by_role(Role::Button)
            .filter(|node| node.accesskit_node().data().is_expanded().is_some())
            .map(|node| (node.rect().top(), node.accesskit_node().label().unwrap()))
            .filter(|(_, name)| name.starts_with("Edit ") || name.starts_with("Hide "))
            .collect();
        rows.sort_by(|a, b| a.0.total_cmp(&b.0));
        rows.into_iter().map(|(_, name)| name).collect()
    }

    #[test]
    fn list01_each_entry_has_a_readable_summary() {
        let text = Text::new("en-US");

        // Window rule: subject + boolean detail ("Firefox: Open floating").
        let wr_opts = vec![
            opt("window_rule[].match.app_id", "string_or_string_array"),
            opt("window_rule[].default_floating", "bool"),
            opt("window_rule[].blur", "bool"),
            opt("window_rule[].opacity", "float"),
            opt("window_rule[].default_pinned", "bool"),
        ];
        let mut firefox = Table::new();
        value::set(
            &mut firefox,
            &["match".into(), "app_id".into()],
            "^Firefox$".into(),
        );
        value::set(&mut firefox, &["default_floating".into()], true.into());
        assert_eq!(
            format_summary(&text, &firefox, "window_rule", &wr_opts),
            "Firefox: Open floating"
        );

        // Rule with no match -> details only.
        let mut global = Table::new();
        value::set(&mut global, &["blur".into()], true.into());
        assert_eq!(
            format_summary(&text, &global, "window_rule", &wr_opts),
            "Blur"
        );

        // More than 3 details -> truncated with "+1".
        let mut many = firefox.clone();
        value::set(&mut many, &["blur".into()], true.into());
        value::set(&mut many, &["opacity".into()], 0.9.into());
        value::set(&mut many, &["default_pinned".into()], true.into());
        assert_eq!(
            format_summary(&text, &many, "window_rule", &wr_opts),
            "Firefox: Open floating, Blur, Opacity: 0.9, +1"
        );

        // Empty entry -> "Empty entry".
        assert_eq!(
            format_summary(&text, &Table::new(), "window_rule", &wr_opts),
            "Empty entry"
        );

        // Input device: named subject + boolean detail.
        let dev_opts = vec![
            opt("input.device[].name", "string"),
            opt("input.device[].natural_scroll", "bool"),
        ];
        let mut dev = Table::new();
        value::set(&mut dev, &["name".into()], "Apple Magic Trackpad".into());
        value::set(&mut dev, &["natural_scroll".into()], true.into());
        assert_eq!(
            format_summary(&text, &dev, "input.device", &dev_opts),
            "Apple Magic Trackpad: Reverse scrolling"
        );

        // Workspace: named subject + enum detail.
        let ws_opts = vec![
            opt("workspace[].name", "string"),
            opt("workspace[].layout.mode", "enum"),
        ];
        let mut ws = Table::new();
        value::set(&mut ws, &["name".into()], "Web".into());
        value::set(
            &mut ws,
            &["layout".into(), "mode".into()],
            "scrolling".into(),
        );
        assert_eq!(
            format_summary(&text, &ws, "workspace", &ws_opts),
            "Web: Window arrangement: Scrolling"
        );

        // Layer rule: match.namespace + true/false booleans.
        let lr_opts = vec![
            opt("layer_rule[].match.namespace", "string_or_string_array"),
            opt("layer_rule[].blur", "bool"),
            opt("layer_rule[].blur_popups", "bool"),
        ];
        let mut lr = Table::new();
        value::set(
            &mut lr,
            &["match".into(), "namespace".into()],
            "^waybar$".into(),
        );
        value::set(&mut lr, &["blur".into()], true.into());
        value::set(&mut lr, &["blur_popups".into()], false.into());
        assert_eq!(
            format_summary(&text, &lr, "layer_rule", &lr_opts),
            "waybar: Blur, Blur popups: off"
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list01_entries_can_be_added_copied_reordered_and_removed() {
        let config = r#"
[[window_rule]]
match.app_id = "^Firefox$"
default_floating = true

[[window_rule]]
match.app_id = "^Foot$"
blur = true
"#;
        let (_temp, store, mut ui) = open_section("window_rule", config);

        // Both summaries are shown.
        let both = ["Edit Firefox: Open floating", "Edit Foot: Blur"];
        assert_eq!(rows(&ui), both);

        // Reorder: move Firefox down, then back up.
        open_entry(&mut ui, "Firefox: Open floating");
        ui.get_by_label("Move Firefox: Open floating down").click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(rules.len(), 2);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^Foot$")
        );
        assert_eq!(
            value::get(&rules[1], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^Firefox$")
        );

        ui.get_by_label("Move Firefox: Open floating up").click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^Firefox$")
        );

        // Copy Firefox -> inserted right after it (index 1).
        ui.get_by_label("Copy Firefox: Open floating").click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(rules.len(), 3);
        assert_eq!(rules[0], rules[1]);
        assert_eq!(
            value::get(&rules[2], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^Foot$")
        );

        // Add a new empty entry, then remove it.
        ui.get_by_label("Add entry").click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(rules.len(), 4);
        ui.get_by_label("Remove Empty entry").click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(rules.len(), 3);

        // Save and verify the persisted file passes real Umbriel validation.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/window_rule.toml")).unwrap();
        assert_eq!(saved_toml.matches("[[window_rule]]").count(), 3);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list01_entry_shows_only_its_settings_and_offers_others_from_schema() {
        let config = r#"
[[window_rule]]
match.app_id = "^Firefox$"
default_floating = true
"#;
        let (_temp, _store, mut ui) = open_section("window_rule", config);

        // Expand the entry.
        ui.get_by_label("Edit Firefox: Open floating").click();
        ui.run();

        // Only present settings are shown in the entry body.
        ui.get_by_label("App");
        ui.get_by_label("Open floating");
        assert!(ui.query_by_label("Remove Blur").is_none());

        // Open "Add setting…", search for "blur", and add it.
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.event(egui::Event::Text("blur".into()));
        ui.run();
        // Pick "Blur" from the popup.
        ui.get_by_role_and_label(Role::Button, "Blur").click();
        ui.run();

        // Blur is now present on the entry and has its own Remove button.
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["blur".into()]),
            Some(&Value::Boolean(false))
        );
        ui.get_by_label("Remove Blur");

        // Remove Blur from the entry -> no longer present.
        ui.get_by_label("Remove Blur").click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(value::get(&rules[0], &["blur".into()]), None);
        assert!(ui.query_by_label("Remove Blur").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list01_works_across_sibling_collections_and_search() {
        let config = r#"
[[input.device]]
name = "Trackpad"
natural_scroll = true

[[workspace]]
name = "Web"
layout.mode = "scrolling"
"#;
        let (_temp, _store, mut ui) = open_section("input", config);
        // Its group is below the visible part, where a pointer cannot reach it.
        ui.get_by_role_and_label(Role::Button, "Settings per device")
            .click_accesskit();
        ui.run();
        ui.get_by_label("Edit Trackpad: Reverse scrolling");

        ui.state_mut().section = "workspaces".into();
        ui.run();
        ui.get_by_label("Edit Web: Window arrangement: Scrolling");

        // Also works when opened from top-bar search.
        ui.state_mut().search = "Named workspaces".into();
        ui.run();
        ui.get_by_label("Edit Web: Window arrangement: Scrolling");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list01_every_control_has_an_accessible_name() {
        let config = r#"
[[window_rule]]
match.app_id = "^Firefox$"
default_floating = true
"#;
        let (_temp, _store, mut ui) = open_section("window_rule", config);
        ui.get_by_label("Edit Firefox: Open floating").click();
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
    fn list01_editing_entry_settings_updates_summary_and_saves() {
        let config = r#"
[[window_rule]]
match.app_id = "^Firefox$"
default_floating = true
"#;
        let (_temp, store, mut ui) = open_section("window_rule", config);
        ui.get_by_label("Edit Firefox: Open floating").click();
        ui.run();

        // Toggle default_floating off -> summary updates to "Firefox: Open floating: off".
        ui.get_by_role_and_label(Role::CheckBox, "Open floating")
            .click();
        ui.run();
        ui.get_by_label("Hide Firefox: Open floating: off");

        // Add default_workspace (int_or_string) -> defaults to 1, can be saved and validated.
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.event(egui::Event::Text("default_workspace".into()));
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Open on workspace")
            .click();
        ui.run();

        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["default_workspace".into()]),
            Some(&Value::Integer(1))
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/window_rule.toml")).unwrap();
        assert!(saved_toml.contains("default_floating = false"));
        assert!(saved_toml.contains("default_workspace = 1"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list01_removing_all_entries_and_discarding_restores_saved() {
        let config = r#"
[[layer_rule]]
match.namespace = "^waybar$"
blur = true
"#;
        let (_temp, _store, mut ui) = open_section("layer_rule", config);
        open_entry(&mut ui, "waybar: Blur");
        ui.get_by_label("Remove waybar: Blur").click();
        ui.run();
        assert!(ui.state().loaded.owned.get("layer_rule").is_none());
        ui.get_by_label("No entries yet.");

        ui.get_by_label("Discard").click();
        ui.run();
        ui.get_by_label("Edit waybar: Blur");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list02_choose_app_from_open_windows_without_writing_pattern() {
        let (_temp, store, mut ui) = open_section("window_rule", "");

        // When no windows are open, the picker shows an empty state.
        ui.state_mut().open_windows.clear();
        ui.run();
        ui.get_by_label("Add from open window…").click();
        ui.run();
        ui.get_by_label("No open windows found.");
        // Close popup by clicking the button again.
        ui.get_by_label("Add from open window…").click();
        ui.run();

        // Populate open windows (including duplicates and dots in app_id).
        ui.state_mut().open_windows = vec![
            OpenWindow {
                app_id: "app.zen_browser.zen".into(),
                title: "Docs — Zen Browser".into(),
            },
            OpenWindow {
                app_id: "app.zen_browser.zen".into(),
                title: "Second tab".into(),
            },
            OpenWindow {
                app_id: "foot".into(),
                title: "Terminal".into(),
            },
        ];
        ui.run();

        // Pick Zen Browser from "Add from open window…".
        ui.get_by_label("Add from open window…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "app.zen_browser.zen — Docs — Zen Browser")
            .click();
        ui.run();

        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(rules.len(), 1);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some(r"^app\.zen_browser\.zen$")
        );
        // Summary unescapes the exact pattern for readability.
        ui.get_by_label("Hide app.zen_browser.zen");

        // Switch the same rule's app using the per-rule "Choose from open windows…" picker.
        ui.get_by_label("Choose an open window for app.zen_browser.zen")
            .click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "foot — Terminal")
            .click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^foot$")
        );

        // Save and verify Umbriel accepts the generated pattern.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/window_rule.toml")).unwrap();
        assert!(saved_toml.contains(r#"app_id = "^foot$""#));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list02_existing_patterns_are_kept_and_can_be_edited_as_text() {
        let config = r#"
[[window_rule]]
match.app_id = "^firefox|zen$"
default_floating = true

[[window_rule]]
match.app_id = ["^foot$", "^alacritty$"]
blur = true
"#;
        let (_temp, store, mut ui) = open_section("window_rule", config);
        ui.state_mut().open_windows = vec![OpenWindow {
            app_id: "kitty".into(),
            title: "Kitty".into(),
        }];
        ui.run();

        // Existing patterns are kept untouched on load.
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^firefox|zen$")
        );

        // Expand the first rule and edit the regex directly as text.
        ui.get_by_label("Edit firefox|zen: Open floating").click();
        ui.run();
        let input = ui.get_by_role_and_label(Role::TextInput, "App");
        input.click();
        ui.run();
        ui.key_press(egui::Key::End);
        ui.event(egui::Event::Text("".into()));
        // Select all and type a new custom regex pattern.
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("^librewolf.*$".into()));
        ui.run();
        // Finish editing by pressing Enter, which commits the draft and updates the summary.
        ui.key_press(egui::Key::Enter);
        ui.run();
        ui.get_by_label("Hide librewolf.*: Open floating").click();
        ui.run();

        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^librewolf.*$")
        );

        // On an array rule, picking an open window appends without dropping existing patterns.
        ui.get_by_label("Edit foot, alacritty: Blur").click();
        ui.run();
        ui.get_by_label("Choose an open window for foot, alacritty: Blur")
            .click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "kitty — Kitty")
            .click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[1], &["match".into(), "app_id".into()]),
            Some(&Value::Array(vec![
                Value::String("^foot$".into()),
                Value::String("^alacritty$".into()),
                Value::String("^kitty$".into()),
            ]))
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/window_rule.toml")).unwrap();
        assert!(saved_toml.contains("^librewolf.*$"));
        assert!(saved_toml.contains("^kitty$"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list02_rule_order_is_visible_and_can_be_changed() {
        let config = r#"
[[window_rule]]
match.app_id = "^Firefox$"
default_floating = true

[[window_rule]]
match.app_id = "^Foot$"
blur = true
"#;
        let (_temp, store, mut ui) = open_section("window_rule", config);

        // Order note and 1-based rule numbers are visible.
        ui.get_by_label(
            "Rules are checked from top to bottom, so later rules win. Changes apply when you save.",
        );
        let number = |label: &str| {
            let row = ui.get_by_label(label).accesskit_node();
            row.description().unwrap()
        };
        assert_eq!(number("Edit Firefox: Open floating"), "#1");
        assert_eq!(number("Edit Foot: Blur"), "#2");

        // Move rule #1 down so it becomes #2 (later rule wins).
        open_entry(&mut ui, "Firefox: Open floating");
        ui.get_by_label("Move Firefox: Open floating down").click();
        ui.run();

        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^Foot$")
        );
        assert_eq!(
            value::get(&rules[1], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^Firefox$")
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/window_rule.toml")).unwrap();
        let foot_pos = saved_toml.find("^Foot$").unwrap();
        let firefox_pos = saved_toml.find("^Firefox$").unwrap();
        assert!(foot_pos < firefox_pos);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list02_title_bar_automatic_sizes_use_automatic_checkbox_and_lower_limits() {
        let config = r#"
[[window_rule]]
match.app_id = "^Firefox$"
title_bar_button_size = -1
"#;
        let (_temp, store, mut ui) = open_section("window_rule", config);

        // All five window_rule title_bar_button_* options with min = -1 use auto sliders,
        // while symmetric -1..=1 sensitivity options do not.
        for path in [
            "window_rule[].title_bar_button_size",
            "window_rule[].title_bar_button_padding",
            "window_rule[].title_bar_button_corner_radius",
            "window_rule[].title_bar_button_glyph_size",
            "window_rule[].title_bar_button_glyph_stroke",
        ] {
            let opt = ui
                .state()
                .schema
                .option(path)
                .unwrap_or_else(|| panic!("missing schema option {path}"));
            assert_eq!(
                control::kind(opt),
                Some(control::Kind::Slider {
                    auto: true,
                    logarithmic: false,
                }),
                "{path} should use an automatic slider"
            );
        }
        for path in ["input.device[].sensitivity", "input.touchpad.sensitivity"] {
            let opt = ui
                .state()
                .schema
                .option(path)
                .unwrap_or_else(|| panic!("missing schema option {path}"));
            assert_eq!(
                control::kind(opt),
                Some(control::Kind::Slider {
                    auto: false,
                    logarithmic: false,
                }),
                "{path} should not treat -1 as automatic"
            );
        }

        // Expand the rule: with -1, "Automatic" is checked and no slider is shown.
        ui.get_by_label("Edit Firefox: Title bar button size: -1")
            .click();
        ui.run();
        assert_eq!(ui.query_all_by_role(Role::Slider).count(), 0);
        ui.get_by_role_and_label(Role::CheckBox, "Automatic")
            .click();
        ui.run();

        // Unchecking "Automatic" reveals a slider starting at 1 (NEVER_ZERO) and sets a custom size.
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["title_bar_button_size".into()]),
            Some(&Value::Integer(8))
        );
        let sliders: Vec<_> = ui.query_all_by_role(Role::Slider).collect();
        assert_eq!(sliders.len(), 1);
        assert_eq!(sliders[0].accesskit_node().min_numeric_value(), Some(1.0));

        // Checking "Automatic" again restores -1 and hides the slider.
        ui.get_by_role_and_label(Role::CheckBox, "Automatic")
            .click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["title_bar_button_size".into()]),
            Some(&Value::Integer(-1))
        );
        assert_eq!(ui.query_all_by_role(Role::Slider).count(), 0);

        // Adding title_bar_button_corner_radius starts at -1 (Automatic), and unchecking it
        // allows 0 (since corner radius is not in NEVER_ZERO).
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.event(egui::Event::Text("title_bar_button_corner_radius".into()));
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Title bar button roundness")
            .click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["title_bar_button_corner_radius".into()]),
            Some(&Value::Integer(-1))
        );
        let auto_boxes: Vec<_> = ui
            .query_all_by_role(Role::CheckBox)
            .filter(|n| n.accesskit_node().label().as_deref() == Some("Automatic"))
            .collect();
        assert_eq!(auto_boxes.len(), 2);
        auto_boxes[1].click();
        ui.run();
        let sliders: Vec<_> = ui.query_all_by_role(Role::Slider).collect();
        assert_eq!(sliders.len(), 1);
        assert_eq!(sliders[0].accesskit_node().min_numeric_value(), Some(0.0));

        // Save and verify real Umbriel validation accepts the rule.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/window_rule.toml")).unwrap();
        assert!(saved_toml.contains("title_bar_button_size = -1"));
        assert!(saved_toml.contains("title_bar_button_corner_radius = 8"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list03_choose_panel_from_open_panels_without_writing_pattern() {
        let (_temp, store, mut ui) = open_section("layer_rule", "");

        // When no panels are open, the picker shows an empty state.
        ui.state_mut().open_layers.clear();
        ui.run();
        ui.get_by_label("Add from open panel…").click();
        ui.run();
        ui.get_by_label("No open panels found.");
        // Close popup by clicking the button again.
        ui.get_by_label("Add from open panel…").click();
        ui.run();

        // Populate open panels (including duplicates and regex metacharacters in namespace).
        ui.state_mut().open_layers = vec![
            OpenLayer {
                namespace: "noctalia.bar+1".into(),
                layer: "top".into(),
            },
            OpenLayer {
                namespace: "noctalia.bar+1".into(),
                layer: "overlay".into(),
            },
            OpenLayer {
                namespace: "noctalia-wallpaper".into(),
                layer: "background".into(),
            },
        ];
        ui.run();

        // Pick a panel from "Add from open panel…".
        ui.get_by_label("Add from open panel…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "noctalia.bar+1 — Top")
            .click();
        ui.run();

        let rules = list::entries(&ui.state().loaded.owned, &["layer_rule".into()]);
        assert_eq!(rules.len(), 1);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "namespace".into()]).and_then(Value::as_str),
            Some(r"^noctalia\.bar\+1$")
        );
        // Rule order number and unescaped summary are visible.
        let row = ui.get_by_label("Hide noctalia.bar+1");
        assert_eq!(row.accesskit_node().description().as_deref(), Some("#1"));

        // Switch the same rule's panel using the per-rule "Choose from open panels…" picker.
        ui.get_by_label("Choose an open panel for noctalia.bar+1")
            .click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "noctalia-wallpaper — Background")
            .click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["layer_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "namespace".into()]).and_then(Value::as_str),
            Some("^noctalia-wallpaper$")
        );

        // Save and verify Umbriel accepts the generated pattern.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/layer_rule.toml")).unwrap();
        assert!(saved_toml.contains(r#"namespace = "^noctalia-wallpaper$""#));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list03_existing_panel_patterns_and_all_settings_work_in_editor() {
        let config = r#"
[[layer_rule]]
match.namespace = ["^waybar$", "^mako$"]
match.layer = "top"
blur = true
dim_behind = 0.25
"#;
        let (_temp, store, mut ui) = open_section("layer_rule", config);
        ui.state_mut().open_layers = vec![OpenLayer {
            namespace: "rofi".into(),
            layer: "overlay".into(),
        }];
        ui.run();

        // Expand the rule and check that plain names and descriptions are shown.
        ui.get_by_label("Edit waybar, mako, Layer: Top: Blur, Dim behind panel: 0.25")
            .click();
        ui.run();
        ui.get_by_role_and_label(Role::Label, "Panel");
        ui.get_by_label(
            "Matches panels by their name (namespace). Regular expressions are supported.",
        );
        ui.get_by_role_and_label(Role::Label, "Layer");
        ui.get_by_role_and_label(Role::Label, "Blur");
        ui.get_by_role_and_label(Role::Label, "Dim behind panel");

        // On an array rule, picking an open panel appends without dropping existing patterns.
        ui.get_by_label(
            "Choose an open panel for waybar, mako, Layer: Top: Blur, Dim behind panel: 0.25",
        )
        .click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "rofi — Overlay")
            .click();
        ui.run();

        let rules = list::entries(&ui.state().loaded.owned, &["layer_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "namespace".into()]),
            Some(&Value::Array(vec![
                Value::String("^waybar$".into()),
                Value::String("^mako$".into()),
                Value::String("^rofi$".into()),
            ]))
        );

        // Add another setting from the schema (Hide from screen sharing).
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Hide from screen sharing")
            .click();
        ui.run();

        let rules = list::entries(&ui.state().loaded.owned, &["layer_rule".into()]);
        assert!(value::get(&rules[0], &["block_capture".into()]).is_some());

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/layer_rule.toml")).unwrap();
        assert!(saved_toml.contains("^waybar$"));
        assert!(saved_toml.contains("^rofi$"));
        assert!(saved_toml.contains("block_capture ="));
    }

    fn open_input_devices(config: &str) -> (tempfile::TempDir, Store, Window) {
        let (temp, store, mut ui) = open_section("input", config);
        // `input.device` sits near the bottom of the Input section; filter to keep it in view.
        ui.state_mut().search = "Settings per device".into();
        ui.run();
        (temp, store, ui)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list04_connected_devices_can_be_chosen_by_name() {
        let (_temp, store, mut ui) = open_input_devices("");

        // When no connected devices are found, the picker shows an empty state.
        ui.state_mut().input_devices.clear();
        ui.run();
        ui.get_by_label("Add connected device…").click();
        ui.run();
        ui.get_by_label("No connected input devices found.");
        ui.get_by_label("Add connected device…").click();
        ui.run();

        // Populate connected devices.
        ui.state_mut().input_devices = vec![
            InputDevice {
                name: "AT Translated Set 2 keyboard".into(),
                kinds: DeviceKinds {
                    keyboard: true,
                    ..Default::default()
                },
            },
            InputDevice {
                name: "PNP0C50:0b 093A:0255 Touchpad".into(),
                kinds: DeviceKinds {
                    touchpad: true,
                    ..Default::default()
                },
            },
        ];
        ui.run();

        // Add a connected device by name.
        ui.get_by_label("Add connected device…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "AT Translated Set 2 keyboard — Keyboard")
            .click();
        ui.run();

        let devices = list::entries(&ui.state().loaded.owned, &["input".into(), "device".into()]);
        assert_eq!(devices.len(), 1);
        assert_eq!(
            value::get(&devices[0], &["name".into()]).and_then(Value::as_str),
            Some("AT Translated Set 2 keyboard")
        );

        // Switch the entry's device via "Choose connected device…".
        ui.get_by_label("Choose a connected device for AT Translated Set 2 keyboard")
            .click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "PNP0C50:0b 093A:0255 Touchpad — Touchpad")
            .click();
        ui.run();

        let devices = list::entries(&ui.state().loaded.owned, &["input".into(), "device".into()]);
        assert_eq!(
            value::get(&devices[0], &["name".into()]).and_then(Value::as_str),
            Some("PNP0C50:0b 093A:0255 Touchpad")
        );

        // Save and verify real Umbriel validation accepts the config.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml = fs::read_to_string(store.config_dir.join("sections/input.toml")).unwrap();
        assert!(saved_toml.contains(r#"name = "PNP0C50:0b 093A:0255 Touchpad""#));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list04_only_settings_fitting_device_kind_are_offered() {
        let (_temp, _store, mut ui) = open_input_devices("");
        ui.state_mut().input_devices = vec![
            InputDevice {
                name: "My Keyboard".into(),
                kinds: DeviceKinds {
                    keyboard: true,
                    ..Default::default()
                },
            },
            InputDevice {
                name: "My Mouse".into(),
                kinds: DeviceKinds {
                    mouse: true,
                    ..Default::default()
                },
            },
            InputDevice {
                name: "My Touchpad".into(),
                kinds: DeviceKinds {
                    touchpad: true,
                    ..Default::default()
                },
            },
        ];
        ui.run();

        // 1. Keyboard: keyboard settings are offered; mouse/touchpad settings are not.
        ui.get_by_label("Add connected device…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "My Keyboard — Keyboard")
            .click();
        ui.run();

        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Keyboard layout");
        ui.get_by_role_and_label(Role::Button, "Key repeat delay");
        assert!(
            ui.query_by_role_and_label(Role::Button, "Tap to click")
                .is_none()
        );
        assert!(
            ui.query_by_role_and_label(Role::Button, "Scroll by holding a button")
                .is_none()
        );
        assert!(
            ui.query_by_role_and_label(Role::Button, "Reverse scrolling")
                .is_none()
        );
        // Close popup and collapse keyboard entry.
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_label("Hide My Keyboard").click();
        ui.run();

        // 2. Mouse: mouse + pointer settings are offered; keyboard & touchpad-only are not.
        ui.get_by_label("Add connected device…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "My Mouse — Mouse")
            .click();
        ui.run();

        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Scroll by holding a button");
        ui.get_by_role_and_label(Role::Button, "Reverse scrolling");
        assert!(
            ui.query_by_role_and_label(Role::Button, "Keyboard layout")
                .is_none()
        );
        assert!(
            ui.query_by_role_and_label(Role::Button, "Tap to click")
                .is_none()
        );
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_label("Hide My Mouse").click();
        ui.run();

        // 3. Touchpad: touchpad + pointer settings are offered; keyboard & mouse-only are not.
        ui.get_by_label("Add connected device…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "My Touchpad — Touchpad")
            .click();
        ui.run();

        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Tap to click");
        ui.get_by_role_and_label(Role::Button, "Reverse scrolling");
        assert!(
            ui.query_by_role_and_label(Role::Button, "Keyboard layout")
                .is_none()
        );
        assert!(
            ui.query_by_role_and_label(Role::Button, "Scroll by holding a button")
                .is_none()
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list04_device_cannot_be_added_twice() {
        let ext_dir = tempfile::tempdir().unwrap();
        let ext_file = ext_dir.path().join("external-devices.toml");
        fs::write(&ext_file, "[[input.device]]\nname = \"External Mouse\"\n").unwrap();
        let config = format!("[include.optional]\nfiles = [\"{}\"]\n", ext_file.display());
        let (_temp, store, mut ui) = open_input_devices(&config);
        ui.state_mut().input_devices = vec![
            InputDevice {
                name: "My Keyboard".into(),
                kinds: DeviceKinds {
                    keyboard: true,
                    ..Default::default()
                },
            },
            InputDevice {
                name: "External Mouse".into(),
                kinds: DeviceKinds {
                    mouse: true,
                    ..Default::default()
                },
            },
        ];
        ui.run();

        // External Mouse is already defined in the external include, so only My Keyboard is offered.
        ui.get_by_label("Add connected device…").click();
        ui.run();
        assert!(
            ui.query_by_role_and_label(Role::Button, "External Mouse — Mouse")
                .is_none()
        );
        ui.get_by_role_and_label(Role::Button, "My Keyboard — Keyboard")
            .click();
        ui.run();

        // Now all connected devices are already added.
        ui.get_by_label("Add connected device…").click();
        ui.run();
        ui.get_by_label("All connected devices are already added.");
        ui.get_by_label("Add connected device…").click();
        ui.run();

        // Copying My Keyboard clears its `name` so it never creates a duplicate.
        ui.get_by_label("Copy My Keyboard").click();
        ui.run();
        let devices = list::entries(&ui.state().loaded.owned, &["input".into(), "device".into()]);
        assert_eq!(devices.len(), 2);
        assert_eq!(
            value::get(&devices[1], &["name".into()]).and_then(Value::as_str),
            Some("")
        );

        // Typing a duplicate name into the copied entry is refused with an inline warning.
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Device name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.event(egui::Event::Text("My Keyboard".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        ui.get_by_label("“My Keyboard” is already in the list.");
        let devices = list::entries(&ui.state().loaded.owned, &["input".into(), "device".into()]);
        assert_eq!(
            value::get(&devices[1], &["name".into()]).and_then(Value::as_str),
            Some("")
        );

        // Typing a unique name clears the warning and saves cleanly through Umbriel.
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Device name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.event(egui::Event::Text("Second Keyboard".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        assert!(
            ui.query_by_label("“My Keyboard” is already in the list.")
                .is_none()
        );
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml = fs::read_to_string(store.config_dir.join("sections/input.toml")).unwrap();
        assert!(saved_toml.contains(r#"name = "My Keyboard""#));
        assert!(saved_toml.contains(r#"name = "Second Keyboard""#));
    }

    fn open_workspaces(config: &str) -> (tempfile::TempDir, Store, Window) {
        let (temp, store, mut ui) = managed(config);
        ui.state_mut().section = "workspaces".into();
        ui.run();
        (temp, store, ui)
    }

    fn mock_monitor(name: &str, make: &str, model: &str) -> umbriel_config_core::monitors::Monitor {
        umbriel_config_core::monitors::Monitor {
            name: name.into(),
            config_name: String::new(),
            make: make.into(),
            model: model.into(),
            modes: Vec::new(),
            scale: 1.0,
            transform: "normal".into(),
            position: umbriel_config_core::monitors::Position { x: 0, y: 0 },
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list05_workspace_name_home_monitor_and_arrangement_save_and_validate() {
        let (_temp, store, mut ui) = open_workspaces("");
        ui.state_mut().monitors = vec![
            mock_monitor("DP-1", "Acme", "One"),
            mock_monitor("HDMI-A-1", "Beta", "Two"),
        ];
        ui.run();

        // Add a new named workspace entry -> starts with `name` ready to edit.
        ui.get_by_label("Add entry").click();
        ui.run();

        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Workspace name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.event(egui::Event::Text("web".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        // Named workspaces offer home_output and layout overrides, and omit index / output.
        ui.get_by_label("Add setting…").click();
        ui.run();
        assert!(
            ui.query_by_role_and_label(Role::Button, "Workspace number")
                .is_none()
        );
        assert!(
            ui.query_by_role_and_label(Role::Button, "Monitor")
                .is_none()
        );
        ui.get_by_role_and_label(Role::Button, "Home monitor")
            .click();
        ui.run();

        // Starts with the first connected monitor, and can switch to another monitor from the menu.
        let entries = list::entries(&ui.state().loaded.owned, &["workspace".into()]);
        assert_eq!(
            value::get(&entries[0], &["home_output".into()]).and_then(Value::as_str),
            Some("DP-1")
        );
        ui.get_by_label("Home monitor").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Beta Two (HDMI-A-1)")
            .click();
        ui.run();

        // Add arrangement overrides: layout.mode and layout.extent_presets.
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Window arrangement")
            .click();
        ui.run();
        ui.get_by_label("Window arrangement").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Splits").click();
        ui.run();

        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Window size steps")
            .click();
        ui.run();

        // Save and verify real Umbriel validation accepts the generated workspace file.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/workspace.toml")).unwrap();
        assert!(saved_toml.contains(r#"name = "web""#));
        assert!(saved_toml.contains(r#"home_output = "HDMI-A-1""#));
        assert!(saved_toml.contains(r#"mode = "dwindle""#));

        // Re-expand after save and verify choosing "None" for Home monitor unsets home_output
        // instead of writing an empty string.
        ui.get_all_by_role(Role::Button)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .as_deref()
                    .is_some_and(|l| l.starts_with("Edit web:"))
            })
            .unwrap()
            .click();
        ui.run();
        ui.get_by_label("Home monitor").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "None").click();
        ui.run();
        let entries = list::entries(&ui.state().loaded.owned, &["workspace".into()]);
        assert!(value::get(&entries[0], &["home_output".into()]).is_none());

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list05_duplicate_names_are_pointed_out_before_saving() {
        let ext_dir = tempfile::tempdir().unwrap();
        let ext_file = ext_dir.path().join("external-workspaces.toml");
        fs::write(&ext_file, "[[workspace]]\nname = \"chat\"\n").unwrap();
        let config = format!(
            "[include.optional]\nfiles = [\"{}\"]\n\n[[workspace]]\nname = \"web\"\nhome_output = \"DP-1\"\n",
            ext_file.display()
        );
        let (_temp, store, mut ui) = open_workspaces(&config);

        // Copying a named workspace preserves settings and clears `name` to avoid instant duplicates.
        open_entry(&mut ui, "web: Home monitor: DP-1");
        ui.get_by_label("Copy web: Home monitor: DP-1").click();
        ui.run();
        let entries = list::entries(&ui.state().loaded.owned, &["workspace".into()]);
        assert_eq!(entries.len(), 2);
        assert_eq!(
            value::get(&entries[1], &["name".into()]).and_then(Value::as_str),
            Some("")
        );
        assert_eq!(
            value::get(&entries[1], &["home_output".into()]).and_then(Value::as_str),
            Some("DP-1")
        );
        assert!(ui.query_by_label("Duplicate name").is_none());

        // Naming the copy "web" points out the duplicate immediately on both the expanded field
        // and the collapsed first row.
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Workspace name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.event(egui::Event::Text("web".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        ui.get_by_label("Another workspace already uses this name.");
        assert_eq!(ui.get_all_by_label("Duplicate name").count(), 2);

        // Renaming to "chat" (defined in the external include) still points out the duplicate.
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Workspace name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("chat".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        ui.get_by_label("Another workspace already uses this name.");
        assert_eq!(ui.get_all_by_label("Duplicate name").count(), 1);

        // Renaming to a unique name clears all warnings and saves cleanly through Umbriel.
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Workspace name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("mail".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        assert!(
            ui.query_by_label("Another workspace already uses this name.")
                .is_none()
        );
        assert!(ui.query_by_label("Duplicate name").is_none());

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/workspace.toml")).unwrap();
        assert!(saved_toml.contains(r#"name = "web""#));
        assert!(saved_toml.contains(r#"name = "mail""#));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list05_workspace_monitor_without_known_monitors_never_saves_empty_string() {
        let (_temp, store, mut ui) = open_workspaces("");
        ui.state_mut().monitors.clear();
        ui.run();

        // Add a named workspace "web" with no known monitors.
        ui.get_by_label("Add entry").click();
        ui.run();
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Workspace name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.event(egui::Event::Text("web".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        // Adding "Home monitor" with no monitors shows "None" without storing an empty string.
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Home monitor")
            .click();
        ui.run();
        let entries = list::entries(&ui.state().loaded.owned, &["workspace".into()]);
        assert!(value::get(&entries[0], &["home_output".into()]).is_none());

        // Choosing "None" and saving succeeds through Umbriel (no empty home_output written).
        ui.get_by_label("Home monitor").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "None").click();
        ui.run();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/workspace.toml")).unwrap();
        assert!(!saved_toml.contains("home_output"));

        // Re-expand after save, add "Home monitor" again, and choose "Custom…" to set a monitor
        // name, which saves cleanly.
        ui.get_by_role_and_label(Role::Button, "Edit web").click();
        ui.run();
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Home monitor")
            .click();
        ui.run();
        ui.get_by_label("Home monitor").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Custom…").click();
        ui.run();
        let custom_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Home monitor"))
            .unwrap();
        custom_input.click();
        ui.run();
        ui.event(egui::Event::Text("DP-1".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/workspace.toml")).unwrap();
        assert!(saved_toml.contains(r#"home_output = "DP-1""#));

        // Same check for numbered workspace `output` when no monitors are known.
        let (_temp2, store2, mut ui2) = open_workspaces("[[workspace]]\nindex = 1\n");
        ui2.state_mut().monitors.clear();
        ui2.run();
        ui2.get_all_by_role(Role::Button)
            .find(|n| {
                n.accesskit_node()
                    .label()
                    .as_deref()
                    .is_some_and(|l| l.starts_with("Edit "))
            })
            .unwrap()
            .click();
        ui2.run();
        ui2.get_by_label("Add setting…").click();
        ui2.run();
        ui2.get_by_role_and_label(Role::Button, "Monitor").click();
        ui2.run();
        let entries2 = list::entries(&ui2.state().loaded.owned, &["workspace".into()]);
        assert!(value::get(&entries2[0], &["output".into()]).is_none());
        ui2.get_by_label("Monitor").click();
        ui2.run();
        ui2.get_by_role_and_label(Role::Button, "None").click();
        ui2.run();
        // Make another change so Save is enabled and verify Umbriel accepts the entry without `output`.
        ui2.get_by_label("Add setting…").click();
        ui2.run();
        ui2.get_by_role_and_label(Role::Button, "Window arrangement")
            .click();
        ui2.run();
        ui2.get_by_label("Save").click();
        settle(&mut ui2);
        assert_eq!(ui2.state().message, "Saved.");
        let saved_toml2 =
            fs::read_to_string(store2.config_dir.join("sections/workspace.toml")).unwrap();
        assert!(!saved_toml2.contains("output ="));
    }

    fn open_scratchpads(config: &str) -> (tempfile::TempDir, Store, Window) {
        let (temp, store, mut ui) = managed(config);
        ui.state_mut().section = "scratchpad".into();
        ui.run();
        (temp, store, ui)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list06_scratchpad_can_be_added_with_name_and_app_and_validated() {
        let (_temp, store, mut ui) = open_scratchpads("");

        // Before any scratchpad is added, the editor explains that a first named scratchpad
        // replaces the built-in one.
        ui.get_by_label(
            "Adding your first named scratchpad replaces the built-in one. Update any scratchpad shortcuts to name the scratchpad you want.",
        );

        // Add a scratchpad -> expands with both name and app to start ready to edit.
        ui.get_by_label("Add entry").click();
        ui.run();

        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Scratchpad name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.event(egui::Event::Text("term".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        let app_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("App to start when empty"))
            .unwrap();
        app_input.click();
        ui.run();
        ui.event(egui::Event::Text("foot".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        // Add a behavior toggle and a layout override to verify schema-driven controls and global
        // layout defaults.
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Stay across workspaces")
            .click();
        ui.run();
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Window arrangement")
            .click();
        ui.run();
        ui.get_by_label("Window arrangement").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Splits").click();
        ui.run();

        // Save and verify real Umbriel validation accepts the generated scratchpad file.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/scratchpad.toml")).unwrap();
        assert!(saved_toml.contains(r#"name = "term""#));
        assert!(saved_toml.contains(r#"spawn_when_empty = "foot""#));
        assert!(saved_toml.contains(r#"mode = "dwindle""#));

        // The explanation remains visible when named scratchpads exist.
        ui.get_by_label(
            "Adding your first named scratchpad replaces the built-in one. Update any scratchpad shortcuts to name the scratchpad you want.",
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list06_scratchpad_duplicate_names_and_copy_are_handled_before_saving() {
        let ext_dir = tempfile::tempdir().unwrap();
        let ext_file = ext_dir.path().join("external-scratchpads.toml");
        fs::write(&ext_file, "[[scratchpad]]\nname = \"music\"\n").unwrap();
        let config = format!(
            "[include.optional]\nfiles = [\"{}\"]\n\n[[scratchpad]]\nname = \"term\"\nspawn_when_empty = \"foot\"\n",
            ext_file.display()
        );
        let (_temp, store, mut ui) = open_scratchpads(&config);

        // Copying a scratchpad preserves `spawn_when_empty` and clears `name` to avoid instant
        // duplicates.
        open_entry(&mut ui, "term: App to start when empty: foot");
        ui.get_by_label("Copy term: App to start when empty: foot")
            .click();
        ui.run();
        let entries = list::entries(&ui.state().loaded.owned, &["scratchpad".into()]);
        assert_eq!(entries.len(), 2);
        assert_eq!(
            value::get(&entries[1], &["name".into()]).and_then(Value::as_str),
            Some("")
        );
        assert_eq!(
            value::get(&entries[1], &["spawn_when_empty".into()]).and_then(Value::as_str),
            Some("foot")
        );
        assert!(ui.query_by_label("Duplicate name").is_none());

        // Naming the copy "term" points out the duplicate on both the expanded field and the
        // collapsed first row.
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Scratchpad name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.event(egui::Event::Text("term".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        ui.get_by_label("Another scratchpad already uses this name.");
        assert_eq!(ui.get_all_by_label("Duplicate name").count(), 2);

        // Colliding with an external include ("music") still flags a duplicate.
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Scratchpad name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("music".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        ui.get_by_label("Another scratchpad already uses this name.");
        assert_eq!(ui.get_all_by_label("Duplicate name").count(), 1);

        // Renaming to a unique name clears all warnings and saves cleanly through Umbriel.
        let name_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Scratchpad name"))
            .unwrap();
        name_input.click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("notes".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        assert!(
            ui.query_by_label("Another scratchpad already uses this name.")
                .is_none()
        );
        assert!(ui.query_by_label("Duplicate name").is_none());

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/scratchpad.toml")).unwrap();
        assert!(saved_toml.contains(r#"name = "term""#));
        assert!(saved_toml.contains(r#"name = "notes""#));
    }

    #[test]
    fn list09_sandbox_rule_summary_uses_plain_permission_names() {
        let text = Text::new("en-US");
        let opts = vec![
            opt(
                "security_context_rule[].match.app_id",
                "string_or_string_array",
            ),
            opt(
                "security_context_rule[].match.sandbox_engine",
                "string_or_string_array",
            ),
            opt("security_context_rule[].allow_globals", "string_array"),
        ];

        let blank = sandbox::blank_entry();
        assert_eq!(
            format_summary(&text, &blank, "security_context_rule", &opts),
            "Empty entry"
        );

        let mut rule = sandbox::blank_entry();
        value::set(
            &mut rule,
            &["match".into(), "app_id".into()],
            "^menu\\.kando\\.Kando$".into(),
        );
        value::set(
            &mut rule,
            &["allow_globals".into()],
            sandbox::to_value(vec!["zwlr_layer_shell_v1".into(), "ext_custom_v1".into()]),
        );
        assert_eq!(
            format_summary(&text, &rule, "security_context_rule", &opts),
            "menu.kando.Kando: Allowed permissions: Panels and overlays, ext_custom_v1"
        );
    }

    fn open_sandbox_rules(config: &str) -> (tempfile::TempDir, Store, Window) {
        let (temp, store, mut ui) = managed(config);
        ui.state_mut().section = "security_context_rule".into();
        ui.run();
        (temp, store, ui)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list09_sandbox_rule_can_be_added_changed_and_removed_with_descriptions() {
        let (_temp, store, mut ui) = open_sandbox_rules("");

        ui.get_by_label(
            "Rules add extra permissions to sandboxed apps. Changes apply when you save and take effect when an app restarts.",
        );

        // Add a rule -> expands with allow_globals ready and warns about missing permissions and
        // missing app/sandbox filters.
        ui.get_by_label("Add entry").click();
        ui.run();
        ui.get_by_label("No permissions");
        ui.get_by_label(
            "Add at least one permission before saving, or Umbriel will reject this rule.",
        );
        ui.get_by_label(
            "No app or sandbox filter is set, so this rule applies to every sandboxed app.",
        );

        // Open the permission picker: descriptions explain what an app gains from each permission.
        ui.get_by_label("Add permission to Empty entry").click();
        ui.run();
        ui.get_by_label("Lets the app draw overlays, bars, docks, or menus above other windows.");
        ui.get_by_role_and_label(Role::Button, "Panels and overlays")
            .click();
        ui.run();

        // Permission name and description stay visible on the rule, and the empty-permissions
        // warning disappears.
        ui.get_by_label("Panels and overlays");
        ui.get_by_label("Lets the app draw overlays, bars, docks, or menus above other windows.");
        assert!(ui.query_by_label("No permissions").is_none());

        // Add App and Sandbox engine filters.
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "App").click();
        ui.run();
        let app_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("App"))
            .unwrap();
        app_input.click();
        ui.run();
        ui.event(egui::Event::Text("^menu\\.kando\\.Kando$".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        assert!(
            ui.query_by_label(
                "No app or sandbox filter is set, so this rule applies to every sandboxed app."
            )
            .is_none()
        );

        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Sandbox engine")
            .click();
        ui.run();
        let engine_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some("Sandbox engine"))
            .unwrap();
        engine_input.click();
        ui.run();
        ui.event(egui::Event::Text("^org\\.flatpak$".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        // Save and validate through real Umbriel.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let path = store.config_dir.join("sections/security_context_rule.toml");
        let saved_toml = fs::read_to_string(&path).unwrap();
        assert!(saved_toml.contains(r#"zwlr_layer_shell_v1"#));
        assert!(saved_toml.contains(r#"org\.flatpak"#));
        assert!(saved_toml.contains(r#"menu\.kando\.Kando"#));

        // Change the rule: expand it again after save, add another permission and remove the first.
        let summary = "menu.kando.Kando, org.flatpak: Allowed permissions: Panels and overlays";
        ui.get_by_label(&format!("Edit {summary}")).click();
        ui.run();
        ui.get_by_label(&format!("Add permission to {summary}"))
            .click();
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Background clipboard")
            .click();
        ui.run();
        ui.get_by_label("Remove Panels and overlays").click();
        ui.run();

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml2 = fs::read_to_string(&path).unwrap();
        assert!(!saved_toml2.contains("zwlr_layer_shell_v1"));
        assert!(saved_toml2.contains("ext_data_control_manager_v1"));

        // Remove the rule and save -> rule is gone from the section file.
        open_entry(
            &mut ui,
            "menu.kando.Kando, org.flatpak: Allowed permissions: Background clipboard",
        );
        ui.get_by_label(
            "Remove menu.kando.Kando, org.flatpak: Allowed permissions: Background clipboard",
        )
        .click();
        ui.run();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        assert!(
            list::entries(&ui.state().loaded.owned, &["security_context_rule".into()]).is_empty()
        );
        let saved_toml3 = fs::read_to_string(&path).unwrap();
        assert!(!saved_toml3.contains("security_context_rule"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list09_sandbox_custom_blocked_and_existing_globals_handled() {
        let config = r#"
[[security_context_rule]]
match.app_id = "^org\\.example\\.App$"
allow_globals = ["ext_future_protocol_v1"]
"#;
        let (_temp, store, mut ui) = open_sandbox_rules(config);

        // Expand the existing rule.
        let summary = "org.example.App: Allowed permissions: ext_future_protocol_v1";
        ui.get_by_label(&format!("Edit {summary}")).click();
        ui.run();

        // Unknown/custom global is kept and noted as custom.
        ui.get_by_label("ext_future_protocol_v1");
        ui.get_by_label("Custom Wayland global.");

        // Blocked nested security context global is refused with an explanation.
        let custom_label = format!("Custom Wayland global for {summary}");
        let custom_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some(custom_label.as_str()))
            .unwrap();
        custom_input.click();
        ui.run();
        ui.event(egui::Event::Text("wp_security_context_manager_v1".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();
        ui.get_by_label(
            "Umbriel always blocks nested security contexts, so this permission cannot be granted.",
        );
        let entries = list::entries(&ui.state().loaded.owned, &["security_context_rule".into()]);
        assert_eq!(
            sandbox::allowed_globals(&entries[0]),
            vec!["ext_future_protocol_v1".to_owned()]
        );

        // Duplicate custom global is refused.
        let custom_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some(custom_label.as_str()))
            .unwrap();
        custom_input.click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("ext_future_protocol_v1".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();
        ui.get_by_label("This permission is already in the list.");

        // A new custom global is added and accepted by Umbriel.
        let custom_input = ui
            .get_all_by_role(Role::TextInput)
            .find(|n| n.accesskit_node().label().as_deref() == Some(custom_label.as_str()))
            .unwrap();
        custom_input.click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("ext_another_global_v1".into()));
        ui.key_press(egui::Key::Enter);
        ui.run();

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/security_context_rule.toml"))
                .unwrap();
        assert!(saved_toml.contains("ext_future_protocol_v1"));
        assert!(saved_toml.contains("ext_another_global_v1"));
        assert!(!saved_toml.contains("wp_security_context_manager_v1"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list09_sandbox_window_icon_and_importer_permissions_have_descriptions() {
        let (_temp, store, mut ui) = open_sandbox_rules("");

        ui.get_by_label("Add entry").click();
        ui.run();

        // Search for xdg_toplevel_icon_manager_v1 in the permission menu and verify its description.
        ui.get_by_label("Add permission to Empty entry").click();
        ui.run();
        ui.event(egui::Event::Text("xdg_toplevel_icon_manager_v1".into()));
        ui.run();
        ui.get_by_label("Lets the app set custom icons for its own windows.");
        ui.get_by_role_and_label(Role::Button, "Set custom window icons")
            .click();
        ui.run();

        ui.get_by_label("Set custom window icons");
        ui.get_by_label("Lets the app set custom icons for its own windows.");
        assert!(ui.query_by_label("Custom Wayland global.").is_none());

        // Search for zxdg_importer_v2 in the permission menu and verify its description.
        ui.get_by_label("Add permission to Allowed permissions: Set custom window icons")
            .click();
        ui.run();
        ui.event(egui::Event::Text("zxdg_importer_v2".into()));
        ui.run();
        ui.get_by_label(
            "Lets the app attach its windows, such as dialogs, to windows exported by other apps.",
        );
        ui.get_by_role_and_label(Role::Button, "Attach windows to other apps")
            .click();
        ui.run();

        ui.get_by_label("Attach windows to other apps");
        ui.get_by_label(
            "Lets the app attach its windows, such as dialogs, to windows exported by other apps.",
        );
        assert!(ui.query_by_label("Custom Wayland global.").is_none());

        // Save and confirm Umbriel validates both globals.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(ui.state().message, "Saved.");
        let saved_toml =
            fs::read_to_string(store.config_dir.join("sections/security_context_rule.toml"))
                .unwrap();
        assert!(saved_toml.contains("xdg_toplevel_icon_manager_v1"));
        assert!(saved_toml.contains("zxdg_importer_v2"));
    }

    const RULES: &str = "[[window_rule]]\n\
        match.app_id = \"^Firefox$\"\ndefault_floating = true\n\
        [[window_rule]]\nmatch.app_id = \"^Foot$\"\nopacity = 0.5\n";

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look17_closed_entries_are_one_line_without_buttons() {
        let workspaces = "[[workspace]]\nname = \"web\"\nhome_output = \"DP-1\"\n\
            [[workspace]]\nname = \"chat\"\n";
        for (section, config, first, second) in [
            (
                "window_rule",
                RULES,
                "Firefox: Open floating",
                "Foot: Opacity: 0.5",
            ),
            ("workspaces", workspaces, "web: Home monitor: DP-1", "chat"),
        ] {
            let (_temp, _store, mut ui) = open_section(section, config);
            let closed = [format!("Edit {first}"), format!("Edit {second}")];
            assert_eq!(rows(&ui), closed);
            for button in ["Move ", "Copy ", "Remove "] {
                let count = ui.query_all_by_label_contains(button).count();
                assert_eq!(count, 0, "{section}: {button}");
            }
            let row = |ui: &Window, label: &str| ui.get_by_label(label).rect();
            assert!(row(&ui, &closed[0]).height() < 40.0);

            // A click anywhere on the line opens it, and another one closes it.
            open_entry(&mut ui, first);
            let buttons = [
                format!("Move {first} up"),
                format!("Move {first} down"),
                format!("Copy {first}"),
                format!("Remove {first}"),
            ];
            for button in &buttons {
                assert!(row(&ui, button).top() > row(&ui, &format!("Hide {first}")).top());
                assert!(row(&ui, button).bottom() < row(&ui, &closed[1]).top());
            }
            ui.get_by_label(&format!("Hide {first}")).click();
            ui.run();
            assert_eq!(rows(&ui), closed);
            assert!(!ui.state().dirty());
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look17_moved_entry_stays_open_and_a_copy_replaces_its_original() {
        let (_temp, _store, mut ui) = open_section("window_rule", RULES);
        open_entry(&mut ui, "Firefox: Open floating");
        ui.get_by_label("Move Firefox: Open floating down").click();
        ui.run();
        let (edit, hide) = ("Edit Firefox: Open floating", "Hide Firefox: Open floating");
        assert_eq!(rows(&ui), ["Edit Foot: Opacity: 0.5", hide]);

        ui.get_by_label("Copy Firefox: Open floating").click();
        ui.run();
        assert_eq!(rows(&ui), ["Edit Foot: Opacity: 0.5", edit, hide]);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look17_closing_an_entry_keeps_an_unfinished_edit() {
        let config = "[[workspace]]\nname = \"web\"\n";
        let (_temp, _store, mut ui) = open_section("workspaces", config);
        open_entry(&mut ui, "web");
        ui.get_by_role_and_label(Role::TextInput, "Workspace name")
            .click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("mail".into()));
        ui.run();
        // Screen readers can press the line without taking the focus from the field.
        ui.get_by_label("Hide web").click_accesskit();
        ui.run();
        assert_eq!(rows(&ui), ["Edit mail"]);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look17_duplicate_names_are_pointed_out_on_closed_entries() {
        let config = "[[workspace]]\nname = \"web\"\n[[workspace]]\nname = \"chat\"\n";
        let (_temp, _store, mut ui) = open_section("workspaces", config);
        let owned = &mut ui.state_mut().loaded.owned;
        let web = Table::from_iter([("name".to_owned(), Value::from("web"))]);
        list::set_entries(owned, &["workspace".into()], vec![web.clone(), web]);
        ui.run();
        assert_eq!(rows(&ui), ["Edit web", "Edit web"]);
        assert_eq!(ui.query_all_by_label("Duplicate name").count(), 2);
    }
}
