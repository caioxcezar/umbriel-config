//! Shared editor for `array_of_tables` lists of entries (UI-001).

use std::collections::{BTreeSet, HashMap};

use eframe::egui::{self, RichText};
use umbriel_config_core::list::{self, SummarySubject};
use umbriel_config_core::schema::Opt;
use umbriel_config_core::{Table, Value, value};

use crate::control::{self, Field, Known};
use crate::text::Text;

use super::App;

/// Maximum number of configured settings shown in an entry's one-line summary.
const MAX_SUMMARY_DETAILS: usize = 3;

#[derive(Default)]
pub(crate) struct State {
    /// Expanded entry indices per collection path (e.g. `"window_rule"`, `"input.device"`).
    expanded: HashMap<String, BTreeSet<usize>>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        self.expanded.clear();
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
        let mut shifted: BTreeSet<usize> = set
            .iter()
            .map(|&i| if i >= copied_index { i + 1 } else { i })
            .collect();
        shifted.insert(copied_index);
        *set = shifted;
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
    }
}

enum ListAction {
    Copy(usize),
    Remove(usize),
    MoveUp(usize),
    MoveDown(usize),
}

impl App {
    pub(super) fn list_editor(&mut self, ui: &mut egui::Ui, opt: &Opt, known: &Known) {
        let editable = self.editable();
        let path = opt.segments();
        let options: Vec<Opt> = self.schema.per_entry(&opt.path).cloned().collect();
        let mut entries = list::entries(&self.loaded.owned, &path);
        let mut changed = false;

        let (title, description) = self.text.setting(&opt.path);
        ui.label(RichText::new(title).strong().size(15.0));
        if !description.is_empty() {
            ui.label(description);
        }
        ui.weak(self.text.get("list-help"));
        ui.add_space(4.0);

        if ui
            .add_enabled(editable, egui::Button::new(self.text.get("list-add")))
            .clicked()
        {
            let index = list::add(&mut entries, Table::new());
            self.lists.on_add(&opt.path, index);
            changed = true;
        }
        ui.separator();

        if entries.is_empty() {
            ui.weak(self.text.get("list-empty"));
            ui.separator();
        } else {
            let mut action = None;
            let total = entries.len();
            for (i, entry) in entries.iter_mut().enumerate() {
                let summary = format_summary(&self.text, entry, &opt.path, &options);
                let expanded = self.lists.is_expanded(&opt.path, i);
                ui.push_id((&opt.path, i), |ui| {
                    ui.horizontal_wrapped(|ui| {
                        let (toggle_text, toggle_name) = if expanded {
                            (
                                self.text.get("list-collapse"),
                                self.text
                                    .with("list-collapse-name", &[("summary", &summary)]),
                            )
                        } else {
                            (
                                self.text.get("list-expand"),
                                self.text.with("list-expand-name", &[("summary", &summary)]),
                            )
                        };
                        let toggle = ui.small_button(toggle_text);
                        ui.ctx()
                            .accesskit_node_builder(toggle.id, |node| node.set_label(toggle_name));
                        if toggle.clicked() {
                            self.lists.toggle(&opt.path, i);
                        }

                        ui.label(RichText::new(&summary).strong());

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
                        ui.ctx()
                            .accesskit_node_builder(down.id, |node| node.set_label(down_name));
                        if down.clicked() {
                            action = Some(ListAction::MoveDown(i));
                        }

                        let copy = ui.add_enabled(
                            editable,
                            egui::Button::new(self.text.get("list-copy")).small(),
                        );
                        let copy_name = self.text.with("list-copy-name", &[("summary", &summary)]);
                        ui.ctx()
                            .accesskit_node_builder(copy.id, |node| node.set_label(copy_name));
                        if copy.clicked() {
                            action = Some(ListAction::Copy(i));
                        }

                        let remove = ui.add_enabled(
                            editable,
                            egui::Button::new(self.text.get("remove")).small(),
                        );
                        let remove_name =
                            self.text.with("list-remove-name", &[("summary", &summary)]);
                        ui.ctx()
                            .accesskit_node_builder(remove.id, |node| node.set_label(remove_name));
                        if remove.clicked() {
                            action = Some(ListAction::Remove(i));
                        }
                    });

                    if expanded {
                        ui.add_space(4.0);
                        ui.indent((&opt.path, "entry", i), |ui| {
                            if self.entry_body(ui, &opt.path, i, entry, &options, known, editable) {
                                changed = true;
                            }
                        });
                    }
                });
                ui.separator();
            }

            if let Some(action) = action {
                match action {
                    ListAction::Copy(i) => {
                        if let Some(copied) = list::copy(&mut entries, i) {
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
    }

    #[allow(clippy::too_many_arguments)]
    fn entry_body(
        &self,
        ui: &mut egui::Ui,
        collection: &str,
        index: usize,
        entry: &mut Table,
        options: &[Opt],
        known: &Known,
        editable: bool,
    ) -> bool {
        let mut changed = false;
        let present = list::present_options(entry, collection, options);
        if present.is_empty() {
            ui.weak(self.text.get("list-entry-no-settings"));
        } else {
            let mut to_remove: Option<Vec<String>> = None;
            let mut to_update: Option<(Vec<String>, Value)> = None;
            for child in present {
                let Some(rel) = list::relative_segments(collection, &child.path) else {
                    continue;
                };
                let Some(current) = value::get(entry, &rel).cloned() else {
                    continue;
                };
                let rel_key = value::dotted(&rel);
                let field_key = format!("{collection}[{index}].{rel_key}");
                ui.horizontal(|ui| {
                    let (name, description) = self.text.setting(&child.path);
                    let width = (ui.available_width() - 350.0).clamp(180.0, 480.0);
                    let label = ui
                        .vertical(|ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let heading = ui.label(RichText::new(&name).strong());
                            if !description.is_empty() {
                                ui.label(&description);
                            }
                            ui.label(RichText::new(&rel_key).monospace().size(10.0).weak());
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
                    };
                    ui.add_enabled_ui(editable, |ui| {
                        ui.spacing_mut().slider_width = 150.0;
                        if control::kind(child).is_none() {
                            ui.weak(self.text.get("no-editor"));
                        } else if let Some(new) = field.show(ui, &current) {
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
                value::set(entry, &rel, new);
                changed = true;
            }
            if let Some(rel) = to_remove {
                value::unset(entry, &rel);
                changed = true;
            }
        }

        let available: Vec<&Opt> = list::available_options(entry, collection, options)
            .into_iter()
            .filter(|opt| control::kind(opt).is_some())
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
                value::set(entry, &rel, control::initial(chosen));
                changed = true;
            }
        }
        changed
    }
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

fn format_setting_value(text: &Text, opt_path: &str, value: &Value, is_enum: bool) -> String {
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

    #[test]
    fn list01_each_entry_has_a_readable_summary() {
        let text = Text::new("en-US");

        // Window rule: subject + boolean detail ("Firefox: Default floating").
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
            "Firefox: Default floating"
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
            "Firefox: Default floating, Blur, Opacity: 0.9, +1"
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
            "Apple Magic Trackpad: Natural scroll"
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
            "Web: Layout mode: Scrolling"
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
        ui.get_by_label("Firefox: Default floating");
        ui.get_by_label("Foot: Blur");

        // Reorder: move Firefox down, then back up.
        ui.get_by_label("Move Firefox: Default floating down")
            .click();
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

        ui.get_by_label("Move Firefox: Default floating up").click();
        ui.run();
        let rules = list::entries(&ui.state().loaded.owned, &["window_rule".into()]);
        assert_eq!(
            value::get(&rules[0], &["match".into(), "app_id".into()]).and_then(Value::as_str),
            Some("^Firefox$")
        );

        // Copy Firefox -> inserted right after it (index 1).
        ui.get_by_label("Copy Firefox: Default floating").click();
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
        ui.get_by_label("Empty entry");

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
        ui.get_by_label("Edit Firefox: Default floating").click();
        ui.run();

        // Only present settings are shown in the entry body.
        ui.get_by_label("Match app id");
        ui.get_by_label("Default floating");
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
        ui.get_by_label("Trackpad: Natural scroll");

        ui.state_mut().section = "workspace".into();
        ui.run();
        ui.get_by_label("Web: Layout mode: Scrolling");

        // Also works when opened from top-bar search.
        ui.state_mut().search = "Named workspaces".into();
        ui.run();
        ui.get_by_label("Web: Layout mode: Scrolling");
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
        ui.get_by_label("Edit Firefox: Default floating").click();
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
        ui.get_by_label("Edit Firefox: Default floating").click();
        ui.run();

        // Toggle default_floating off -> summary updates to "Firefox: Default floating: off".
        ui.get_by_role_and_label(Role::CheckBox, "Default floating")
            .click();
        ui.run();
        ui.get_by_label("Firefox: Default floating: off");

        // Add default_workspace (int_or_string) -> defaults to 1, can be saved and validated.
        ui.get_by_label("Add setting…").click();
        ui.run();
        ui.event(egui::Event::Text("default_workspace".into()));
        ui.run();
        ui.get_by_role_and_label(Role::Button, "Default workspace")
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
        ui.get_by_label("Remove waybar: Blur").click();
        ui.run();
        assert!(ui.state().loaded.owned.get("layer_rule").is_none());
        ui.get_by_label("No entries yet.");

        ui.get_by_label("Discard").click();
        ui.run();
        ui.get_by_label("waybar: Blur");
    }
}
