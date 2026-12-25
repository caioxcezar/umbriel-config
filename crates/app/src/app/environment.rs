//! Environment variables editor (UI-011): edits `[environment]` entries passed to every app.

use std::collections::BTreeMap;

use eframe::egui::{self, RichText};
use umbriel_config_core::environment::{self, NameError, ValueError};

use crate::text::Text;

use super::App;

#[derive(Default)]
pub(crate) struct State {
    filter: String,
    adding: Option<NewVariable>,
    /// Stable per-row identity carried across renames so widget focus and drafts stay with the
    /// renamed variable even when alphabetical sorting moves the row.
    row_ids: BTreeMap<String, u64>,
    next_row_id: u64,
    /// Invalid, reserved, empty, or duplicate rename drafts kept out of `loaded.owned`.
    pending_names: BTreeMap<String, String>,
    /// Invalid value drafts (containing NUL) kept out of `loaded.owned`.
    pending_values: BTreeMap<String, String>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        self.adding = None;
        self.row_ids.clear();
        self.pending_names.clear();
        self.pending_values.clear();
    }

    fn row_id(&mut self, name: &str) -> u64 {
        if let Some(&id) = self.row_ids.get(name) {
            id
        } else {
            let id = self.next_row_id;
            self.next_row_id += 1;
            self.row_ids.insert(name.to_owned(), id);
            id
        }
    }

    fn rename_row(&mut self, old_name: &str, new_name: &str) {
        if let Some(id) = self.row_ids.remove(old_name) {
            self.row_ids.insert(new_name.to_owned(), id);
        }
    }

    fn remove_row(&mut self, name: &str) {
        self.row_ids.remove(name);
    }
}

struct NewVariable {
    name: String,
    value: String,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum Source {
    Owned,
    External,
}

impl App {
    pub(super) fn environment(&mut self, ui: &mut egui::Ui) {
        let editable = self.editable();
        if editable && self.resolve_pending_env_names() {
            ui.ctx().request_repaint();
        }

        ui.label(self.text.get("env-help"));
        ui.add_space(4.0);

        ui.horizontal_wrapped(|ui| {
            ui.add_enabled_ui(editable && self.environment.adding.is_none(), |ui| {
                if ui.button(self.text.get("env-add")).clicked() {
                    self.environment.adding = Some(NewVariable {
                        name: String::new(),
                        value: String::new(),
                    });
                }
            });
            let filter_label = self.text.get("env-filter");
            let filter = ui.add(
                egui::TextEdit::singleline(&mut self.environment.filter)
                    .hint_text(filter_label.clone())
                    .desired_width(220.0),
            );
            ui.ctx()
                .accesskit_node_builder(filter.id, |node| node.set_label(filter_label));
        });
        ui.separator();

        if editable && self.environment.adding.is_some() {
            self.new_env_form(ui);
            ui.separator();
        }

        let owned = environment::entries(&self.loaded.owned);
        let external =
            environment::external_entries(&self.loaded.owned, &self.saved, &self.loaded.effective);
        let mut all: Vec<(String, String, Source)> = owned
            .into_iter()
            .map(|(k, v)| (k, v, Source::Owned))
            .chain(external.into_iter().map(|(k, v)| (k, v, Source::External)))
            .collect();
        all.sort_by(|a, b| a.0.cmp(&b.0));
        let all_empty = all.is_empty();

        let needle = self.environment.filter.trim().to_lowercase();
        let words: Vec<&str> = needle.split_whitespace().collect();

        let visible: Vec<(String, String, Source)> = all
            .into_iter()
            .filter(|(name, value, source)| {
                if words.is_empty() {
                    return true;
                }
                let shown_name = match source {
                    Source::Owned => self
                        .environment
                        .pending_names
                        .get(name)
                        .map_or(name.as_str(), String::as_str),
                    Source::External => name.as_str(),
                };
                let shown_value = self
                    .environment
                    .pending_values
                    .get(name)
                    .map_or(value.as_str(), String::as_str);
                let haystack = format!("{name} {shown_name} {value} {shown_value}").to_lowercase();
                words.iter().all(|word| haystack.contains(word))
            })
            .collect();

        if visible.is_empty() {
            if all_empty {
                ui.weak(self.text.get("env-empty"));
            } else {
                ui.weak(self.text.get("nothing-found"));
            }
        } else {
            for (name, value, source) in visible {
                match source {
                    Source::Owned => self.env_row(ui, editable, &name, &value),
                    Source::External => self.external_env_row(ui, editable, &name, &value),
                }
                ui.separator();
            }
            if editable && self.resolve_pending_env_names() {
                ui.ctx().request_repaint();
            }
        }
    }

    /// Applies any pending rename whose conflict has since been resolved (for example, after
    /// another variable was removed or renamed), and drops stale entries.
    fn resolve_pending_env_names(&mut self) -> bool {
        if self.environment.pending_names.is_empty() {
            return false;
        }
        let mut changed = false;
        loop {
            let mut pass_changed = false;
            let pending: Vec<(String, String)> = self
                .environment
                .pending_names
                .iter()
                .map(|(k, v)| (k.clone(), v.clone()))
                .collect();
            for (old_name, candidate) in pending {
                let exists = self
                    .loaded
                    .owned
                    .get("environment")
                    .and_then(umbriel_config_core::Value::as_table)
                    .is_some_and(|env| env.contains_key(&old_name));
                if !exists {
                    self.environment.pending_names.remove(&old_name);
                    self.environment.pending_values.remove(&old_name);
                    self.environment.remove_row(&old_name);
                    continue;
                }
                if candidate == old_name {
                    self.environment.pending_names.remove(&old_name);
                    continue;
                }
                if environment::rename(&mut self.loaded.owned, &old_name, &candidate).is_ok() {
                    self.environment.pending_names.remove(&old_name);
                    if let Some(pending_val) = self.environment.pending_values.remove(&old_name) {
                        self.environment
                            .pending_values
                            .insert(candidate.clone(), pending_val);
                    }
                    self.environment.rename_row(&old_name, &candidate);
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

    fn new_env_form(&mut self, ui: &mut egui::Ui) {
        let mut commit: Option<(String, String)> = None;
        let mut cancel = false;

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(self.text.get("env-new-title")).strong());

            let Some(draft) = self.environment.adding.as_mut() else {
                return;
            };

            ui.horizontal_wrapped(|ui| {
                let name_label = ui.label(self.text.get("env-name")).id;
                ui.add(
                    egui::TextEdit::singleline(&mut draft.name)
                        .desired_width(220.0)
                        .font(egui::TextStyle::Monospace),
                )
                .labelled_by(name_label);

                let value_label = ui.label(self.text.get("env-value")).id;
                ui.add(
                    egui::TextEdit::singleline(&mut draft.value)
                        .desired_width(260.0)
                        .font(egui::TextStyle::Monospace),
                )
                .labelled_by(value_label);
            });

            let name_check = environment::validate_new_name(&self.loaded.owned, &draft.name, None);
            let value_check = environment::validate_value(&draft.value);

            if let Err(err) = name_check
                && !matches!(err, NameError::Empty)
            {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    name_error_text(&self.text, &draft.name, err),
                );
            }
            if let Err(err) = value_check {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    value_error_text(&self.text, err),
                );
            }

            let can_add = name_check.is_ok() && value_check.is_ok();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(can_add, egui::Button::new(self.text.get("env-new-add")))
                    .clicked()
                {
                    commit = Some((draft.name.clone(), draft.value.clone()));
                }
                if ui.button(self.text.get("cancel")).clicked() {
                    cancel = true;
                }
            });
        });

        if let Some((name, val)) = commit {
            if environment::add(&mut self.loaded.owned, &name, &val).is_ok() {
                self.environment.adding = None;
                self.message.clear();
            }
        } else if cancel {
            self.environment.adding = None;
        }
    }

    fn env_row(&mut self, ui: &mut egui::Ui, editable: bool, name: &str, value: &str) {
        let displayed_name = self
            .environment
            .pending_names
            .get(name)
            .cloned()
            .unwrap_or_else(|| name.to_owned());
        let displayed_value = self
            .environment
            .pending_values
            .get(name)
            .cloned()
            .unwrap_or_else(|| value.to_owned());

        let row_id = self.environment.row_id(name);
        let mut renamed: Option<String> = None;
        let mut updated_value: Option<String> = None;
        let mut remove = false;

        ui.push_id(("env-row", self.generation, row_id), |ui| {
            ui.add_enabled_ui(editable, |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(self.text.get("env-name"));
                    let name_accessible = self.text.with("env-name-for", &[("name", name)]);
                    if let Some(typed) = self.draft_env_line(
                        ui,
                        row_id,
                        "name",
                        &displayed_name,
                        name_accessible,
                        220.0,
                    ) {
                        renamed = Some(typed);
                    }

                    ui.label(self.text.get("env-value"));
                    let value_accessible = self.text.with("env-value-for", &[("name", name)]);
                    if let Some(typed) = self.draft_env_line(
                        ui,
                        row_id,
                        "value",
                        &displayed_value,
                        value_accessible,
                        260.0,
                    ) {
                        updated_value = Some(typed);
                    }

                    let del = ui.small_button(self.text.get("remove"));
                    let del_name = self.text.with("env-remove-name", &[("name", name)]);
                    ui.ctx()
                        .accesskit_node_builder(del.id, |node| node.set_label(del_name));
                    if del.clicked() {
                        self.clear_env_draft(ui, row_id, "name");
                        self.clear_env_draft(ui, row_id, "value");
                        remove = true;
                    }
                });
            });
        });

        if remove {
            environment::remove(&mut self.loaded.owned, name);
            self.environment.pending_names.remove(name);
            self.environment.pending_values.remove(name);
            self.environment.remove_row(name);
            self.message.clear();
            return;
        }

        let mut current_name = name.to_owned();
        if let Some(candidate) = renamed {
            if candidate == name {
                self.environment.pending_names.remove(name);
            } else {
                match environment::rename(&mut self.loaded.owned, name, &candidate) {
                    Ok(()) => {
                        self.environment.pending_names.remove(name);
                        if let Some(pending_val) = self.environment.pending_values.remove(name) {
                            self.environment
                                .pending_values
                                .insert(candidate.clone(), pending_val);
                        }
                        self.environment.rename_row(name, &candidate);
                        self.message.clear();
                        ui.ctx().request_repaint();
                        current_name = candidate;
                    }
                    Err(_) => {
                        self.environment
                            .pending_names
                            .insert(name.to_owned(), candidate);
                    }
                }
            }
        }

        if let Some(new_val) = updated_value {
            match environment::set_value(&mut self.loaded.owned, &current_name, &new_val) {
                Ok(()) => {
                    self.environment.pending_values.remove(&current_name);
                    self.message.clear();
                }
                Err(_) => {
                    self.environment
                        .pending_values
                        .insert(current_name.clone(), new_val);
                }
            }
        }

        // Show inline refusal reason for a rejected pending rename or an invalid persisted key.
        let shown_name = self
            .environment
            .pending_names
            .get(&current_name)
            .map_or(current_name.as_str(), String::as_str);
        if let Err(err) =
            environment::validate_new_name(&self.loaded.owned, shown_name, Some(&current_name))
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                name_error_text(&self.text, shown_name, err),
            );
        }
        if let Some(pending_val) = self.environment.pending_values.get(&current_name)
            && let Err(err) = environment::validate_value(pending_val)
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                value_error_text(&self.text, err),
            );
        }
    }

    fn external_env_row(&mut self, ui: &mut egui::Ui, editable: bool, name: &str, value: &str) {
        let displayed_value = self
            .environment
            .pending_values
            .get(name)
            .cloned()
            .unwrap_or_else(|| value.to_owned());
        let name_check = environment::validate_name(name);
        let row_id = self.environment.row_id(name);
        let mut updated_value: Option<String> = None;

        ui.push_id(("env-row", self.generation, row_id), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(self.text.get("env-name"));
                ui.label(RichText::new(name).monospace());

                ui.add_enabled_ui(editable && name_check.is_ok(), |ui| {
                    ui.label(self.text.get("env-value"));
                    let value_accessible = self.text.with("env-value-for", &[("name", name)]);
                    if let Some(typed) = self.draft_env_line(
                        ui,
                        row_id,
                        "value",
                        &displayed_value,
                        value_accessible,
                        260.0,
                    ) {
                        updated_value = Some(typed);
                    }
                });

                ui.weak(self.text.get("set-elsewhere"));
            });
        });

        if let Some(new_val) = updated_value {
            if new_val == value {
                self.environment.pending_values.remove(name);
            } else {
                match environment::set_value(&mut self.loaded.owned, name, &new_val) {
                    Ok(()) => {
                        self.environment.pending_values.remove(name);
                        self.message.clear();
                        ui.ctx().request_repaint();
                    }
                    Err(_) => {
                        self.environment
                            .pending_values
                            .insert(name.to_owned(), new_val);
                    }
                }
            }
        }

        if let Err(err) = name_check {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                name_error_text(&self.text, name, err),
            );
        }
        if let Some(pending_val) = self.environment.pending_values.get(name)
            && let Err(err) = environment::validate_value(pending_val)
        {
            ui.colored_label(
                ui.visuals().warn_fg_color,
                value_error_text(&self.text, err),
            );
        }
    }

    /// Monospace single-line draft input with a dedicated accessible name, scoped to the current
    /// config generation so `Discard` and reloads never resurrect an in-progress edit.
    fn draft_env_line(
        &self,
        ui: &mut egui::Ui,
        row_id: u64,
        part: &str,
        current: &str,
        accessible_name: String,
        width: f32,
    ) -> Option<String> {
        let id = egui::Id::unique(("env-draft", self.generation, row_id, part));
        let mut value = ui
            .data(|d| d.get_temp::<String>(id))
            .unwrap_or_else(|| current.to_owned());
        let response = ui.add(
            egui::TextEdit::singleline(&mut value)
                .id_salt(("env-input", part))
                .desired_width(width)
                .font(egui::TextStyle::Monospace),
        );
        ui.ctx()
            .accesskit_node_builder(response.id, |node| node.set_label(accessible_name));
        let held = ui.input(|i| i.pointer.any_down()) && value != current;
        if !self.finish && (response.has_focus() || response.dragged() || held) {
            if value != current {
                self.unfinished.set(true);
            }
            ui.data_mut(|d| d.insert_temp(id, value));
            return None;
        }
        ui.data_mut(|d| d.remove::<String>(id));
        (value != current).then_some(value)
    }

    fn clear_env_draft(&self, ui: &egui::Ui, row_id: u64, part: &str) {
        let id = egui::Id::unique(("env-draft", self.generation, row_id, part));
        ui.data_mut(|d| d.remove::<String>(id));
    }
}

fn name_error_text(text: &Text, name: &str, err: NameError) -> String {
    match err {
        NameError::Empty => text.get("env-error-empty"),
        NameError::InvalidSyntax => text.get("env-error-syntax"),
        NameError::Reserved => text.with("env-error-reserved", &[("name", name)]),
        NameError::Duplicate => text.with("env-error-duplicate", &[("name", name)]),
    }
}

fn value_error_text(text: &Text, err: ValueError) -> String {
    match err {
        ValueError::ContainsNul => text.get("env-error-nul"),
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{By, NodeT, Queryable};
    use umbriel_config_core::environment;
    use umbriel_config_core::store::Store;
    use umbriel_config_core::umbriel::Umbriel;

    use super::*;
    use crate::app::tests::{managed_with, settle};

    type Window = Harness<'static, App>;

    fn open_environment(config: &str) -> (tempfile::TempDir, Store, Window) {
        let temp = tempfile::tempdir().unwrap();
        let (store, mut ui) = managed_with(&temp, config, Umbriel::default(), false);
        ui.get_by_label("Environment").click();
        ui.run();
        (temp, store, ui)
    }

    fn type_into(ui: &mut Window, label: &str, text: &str) {
        ui.get(By::new().label(label).role(Role::TextInput)).focus();
        ui.run();
        ui.get(By::new().label(label).role(Role::TextInput))
            .type_text(text);
        ui.run();
    }

    fn replace_field(ui: &mut Window, label: &str, text: &str) {
        ui.get(By::new().label(label).role(Role::TextInput)).focus();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
        if text.is_empty() {
            ui.key_press(egui::Key::Backspace);
        } else {
            ui.get(By::new().label(label).role(Role::TextInput))
                .type_text(text);
        }
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_add_change_and_remove_variables() {
        let (_temp, store, mut ui) = open_environment("[appearance]\nprefer_no_csd = false\n");

        // Empty state.
        assert!(ui.query_by_label("No environment variables set.").is_some());

        // Add a variable.
        ui.get_by_label("Add variable").click();
        ui.run();
        type_into(&mut ui, "Name", "MOZ_ENABLE_WAYLAND");
        type_into(&mut ui, "Value", "1");
        ui.get_by_label("Add").click();
        ui.run();

        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("MOZ_ENABLE_WAYLAND".into(), "1".into())]
        );

        // Change its value.
        replace_field(&mut ui, "Value for MOZ_ENABLE_WAYLAND", "0");
        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("MOZ_ENABLE_WAYLAND".into(), "0".into())]
        );

        // Rename the variable.
        replace_field(&mut ui, "Name for MOZ_ENABLE_WAYLAND", "QT_QPA_PLATFORM");
        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("QT_QPA_PLATFORM".into(), "0".into())]
        );

        // Save and verify persistence + restart notice.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(
            ui.query_by_label(
                "Saved.\nThis setting takes effect after you restart Umbriel:\n• Environment variables"
            )
            .is_some()
        );
        let reloaded = store.load().unwrap();
        assert_eq!(
            environment::entries(&reloaded.owned),
            vec![("QT_QPA_PLATFORM".into(), "0".into())]
        );

        // Remove the variable and save again.
        ui.get_by_label("Remove QT_QPA_PLATFORM").click();
        ui.run();
        assert!(environment::entries(&ui.state().loaded.owned).is_empty());
        assert!(!ui.state().loaded.owned.contains_key("environment"));

        ui.get_by_label("Save").click();
        settle(&mut ui);
        let reloaded = store.load().unwrap();
        assert!(!reloaded.owned.contains_key("environment"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_invalid_and_reserved_names_are_refused_with_a_reason() {
        let (_temp, _store, mut ui) = open_environment("[environment]\nEDITOR = \"hx\"\n");

        // In "Add variable" form: invalid syntax.
        ui.get_by_label("Add variable").click();
        ui.run();
        type_into(&mut ui, "Name", "1BAD-NAME");
        assert!(
            ui.query_by_label(
                "Variable names must start with a letter or underscore and use only ASCII letters, digits, and underscores."
            )
            .is_some()
        );
        assert!(ui.get_by_label("Add").accesskit_node().is_disabled());

        // Reserved name.
        replace_field(&mut ui, "Name", "WAYLAND_DISPLAY");
        assert!(
            ui.query_by_label("“WAYLAND_DISPLAY” is reserved by Umbriel and cannot be set here.")
                .is_some()
        );
        assert!(ui.get_by_label("Add").accesskit_node().is_disabled());

        // Duplicate name.
        replace_field(&mut ui, "Name", "EDITOR");
        assert!(
            ui.query_by_label("“EDITOR” is already in the list.")
                .is_some()
        );
        assert!(ui.get_by_label("Add").accesskit_node().is_disabled());

        ui.get_by_label("Cancel").click();
        ui.run();

        // Renaming an existing variable to a reserved name is refused and preserves owned config.
        replace_field(&mut ui, "Name for EDITOR", "DISPLAY");
        assert!(
            ui.query_by_label("“DISPLAY” is reserved by Umbriel and cannot be set here.")
                .is_some()
        );
        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("EDITOR".into(), "hx".into())]
        );

        // Renaming to invalid syntax is refused too.
        replace_field(&mut ui, "Name for EDITOR", "BAD-KEY");
        assert!(
            ui.query_by_label(
                "Variable names must start with a letter or underscore and use only ASCII letters, digits, and underscores."
            )
            .is_some()
        );
        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("EDITOR".into(), "hx".into())]
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_says_restart_of_umbriel_is_needed() {
        let (_temp, _store, mut ui) = open_environment("[appearance]\nprefer_no_csd = false\n");

        // Section notice mentions restarting Umbriel.
        assert!(
            ui.query_by_label(
                "Values passed to every app. Changes apply when you save, and take effect after you restart Umbriel."
            )
            .is_some()
        );

        // Saving a non-environment change keeps the normal "Saved." message.
        ui.get_by_label("Windows").click();
        ui.run();
        ui.get_by_label("Ask apps to hide their own frames").click();
        ui.run();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_filter_search_and_discard() {
        let (_temp, _store, mut ui) =
            open_environment("[environment]\nEDITOR = \"hx\"\nMOZ_ENABLE_WAYLAND = \"1\"\n");

        // Filter hides non-matching variables.
        type_into(&mut ui, "Filter variables", "wayland");
        assert!(ui.query_by_label("Name for MOZ_ENABLE_WAYLAND").is_some());
        assert!(ui.query_by_label("Name for EDITOR").is_none());

        // Clearing filter brings both back.
        replace_field(&mut ui, "Filter variables", "");
        assert!(ui.query_by_label("Name for EDITOR").is_some());

        // Edit and discard restores saved values and clears open add form.
        replace_field(&mut ui, "Value for EDITOR", "nvim");
        ui.get_by_label("Add variable").click();
        ui.run();
        ui.get_by_label("Discard").click();
        ui.run();
        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![
                ("EDITOR".into(), "hx".into()),
                ("MOZ_ENABLE_WAYLAND".into(), "1".into()),
            ]
        );
        assert!(ui.query_by_label("New variable").is_none());

        // Top search bar finds the environment editor from another section.
        ui.get_by_label("Windows").click();
        ui.run();
        ui.state_mut().search = "environment".into();
        ui.run();
        assert!(ui.query_by_label("Add variable").is_some());
        assert!(
            ui.query_by_label(
                "Values passed to every app. Changes apply when you save, and take effect after you restart Umbriel."
            )
            .is_some()
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_rename_then_tab_edits_renamed_variable_value() {
        let (_temp, _store, mut ui) = open_environment("[environment]\nAAA = \"a\"\nBBB = \"b\"\n");

        ui.get(By::new().label("Name for AAA").role(Role::TextInput))
            .focus();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
        ui.get(By::new().label("Name for AAA").role(Role::TextInput))
            .type_text("CCC");
        ui.run();
        ui.key_press(egui::Key::Tab);
        ui.run();

        // Focus must stay on the renamed variable's value field even after alphabetical re-sorting.
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
        ui.key_press(egui::Key::Backspace);
        ui.run();
        ui.input_mut().events.push(egui::Event::Text("new".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();

        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("BBB".into(), "b".into()), ("CCC".into(), "new".into()),]
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_rename_then_click_value_edits_renamed_variable_value() {
        let (_temp, _store, mut ui) = open_environment("[environment]\nAAA = \"a\"\nBBB = \"b\"\n");

        ui.get(By::new().label("Name for AAA").role(Role::TextInput))
            .focus();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
        ui.get(By::new().label("Name for AAA").role(Role::TextInput))
            .type_text("CCC");
        ui.run();
        ui.get(By::new().label("Value for AAA").role(Role::TextInput))
            .click();
        ui.run();

        // Focus must stay on the renamed variable's value field even after alphabetical re-sorting.
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
        ui.key_press(egui::Key::Backspace);
        ui.run();
        ui.input_mut().events.push(egui::Event::Text("new".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();

        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("BBB".into(), "b".into()), ("CCC".into(), "new".into()),]
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_readding_old_name_after_rename_keeps_new_value() {
        let (_temp, _store, mut ui) = open_environment("[environment]\nAAA = \"a\"\n");

        ui.get(By::new().label("Name for AAA").role(Role::TextInput))
            .focus();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
        ui.get(By::new().label("Name for AAA").role(Role::TextInput))
            .type_text("CCC");
        ui.run();
        ui.key_press(egui::Key::Tab);
        ui.run();

        ui.get_by_label("Add variable").click();
        ui.run();
        type_into(&mut ui, "Name", "AAA");
        type_into(&mut ui, "Value", "fresh");
        ui.get_by_label("Add").click();
        ui.run();

        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("AAA".into(), "fresh".into()), ("CCC".into(), "a".into()),]
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_resolved_pending_rename_preserves_identity_and_clears_old_name() {
        let (_temp, _store, mut ui) = open_environment("[environment]\nAAA = \"a\"\nBBB = \"b\"\n");

        // Attempt a duplicate rename AAA -> BBB (refused and held in pending_names).
        replace_field(&mut ui, "Name for AAA", "BBB");
        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("AAA".into(), "a".into()), ("BBB".into(), "b".into())]
        );

        // Rename BBB -> DDD and Tab to its value; AAA's pending rename to BBB resolves too.
        ui.get(By::new().label("Name for BBB").role(Role::TextInput))
            .focus();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
        ui.get(By::new().label("Name for BBB").role(Role::TextInput))
            .type_text("DDD");
        ui.run();
        ui.key_press(egui::Key::Tab);
        ui.run();

        // Typing into the focused value field must update DDD, not BBB.
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.run();
        ui.key_press(egui::Key::Backspace);
        ui.run();
        ui.input_mut()
            .events
            .push(egui::Event::Text("updated".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();

        // Re-adding AAA must keep its newly entered value.
        ui.get_by_label("Add variable").click();
        ui.run();
        type_into(&mut ui, "Name", "AAA");
        type_into(&mut ui, "Value", "fresh");
        ui.get_by_label("Add").click();
        ui.run();

        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![
                ("AAA".into(), "fresh".into()),
                ("BBB".into(), "a".into()),
                ("DDD".into(), "updated".into()),
            ]
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_external_variables_are_listed_marked_and_can_be_overridden() {
        let ext_dir = tempfile::tempdir().unwrap();
        let ext_file = ext_dir.path().join("external.toml");
        std::fs::write(&ext_file, "[environment]\nEDITOR = \"hx\"\n").unwrap();
        let config = format!("[include]\nfiles = [{:?}]\n", ext_file.to_str().unwrap());

        let (_temp, store, mut ui) = open_environment(&config);

        // External variable is listed with its value and marked "Set by another file".
        assert!(ui.query_by_label("No environment variables set.").is_none());
        assert!(ui.query_by_label("EDITOR").is_some());
        assert!(ui.query_by_label("Set by another file").is_some());
        assert_eq!(
            ui.get(By::new().label("Value for EDITOR").role(Role::TextInput))
                .accesskit_node()
                .value()
                .as_deref(),
            Some("hx")
        );
        assert!(ui.query_by_label("Remove EDITOR").is_none());

        // Filtering applies to external variables and does not show the empty-list message.
        type_into(&mut ui, "Filter variables", "nomatch");
        assert!(ui.query_by_label("Nothing to show.").is_some());
        assert!(ui.query_by_label("No environment variables set.").is_none());
        replace_field(&mut ui, "Filter variables", "");
        assert!(ui.query_by_label("Set by another file").is_some());

        // Editing the value overrides it in the owned config and clears the external mark.
        replace_field(&mut ui, "Value for EDITOR", "nvim");
        assert_eq!(
            environment::entries(&ui.state().loaded.owned),
            vec![("EDITOR".into(), "nvim".into())]
        );
        assert!(ui.query_by_label("Set by another file").is_none());
        assert!(ui.query_by_label("Remove EDITOR").is_some());

        // Saving persists the override.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(
            ui.query_by_label(
                "Saved.\nThis setting takes effect after you restart Umbriel:\n• Environment variables"
            )
            .is_some()
        );
        let reloaded = store.load().unwrap();
        assert_eq!(
            environment::entries(&reloaded.owned),
            vec![("EDITOR".into(), "nvim".into())]
        );

        // Removing the owned override hides it until save (not resurrected from stale effective).
        ui.get_by_label("Remove EDITOR").click();
        ui.run();
        assert!(ui.query_by_label("Set by another file").is_none());
        assert!(ui.query_by_label("No environment variables set.").is_some());

        // Saving reloads effective from disk, so the external variable reappears.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("No environment variables set.").is_none());
        assert!(ui.query_by_label("Set by another file").is_some());
        assert_eq!(
            ui.get(By::new().label("Value for EDITOR").role(Role::TextInput))
                .accesskit_node()
                .value()
                .as_deref(),
            Some("hx")
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn list08_removing_saved_owned_variable_does_not_mark_it_external() {
        let (_temp, _store, mut ui) = open_environment("[environment]\nEDITOR = \"hx\"\n");

        ui.get_by_label("Remove EDITOR").click();
        ui.run();

        assert!(ui.query_by_label("Set by another file").is_none());
        assert!(ui.query_by_label("No environment variables set.").is_some());
    }
}
