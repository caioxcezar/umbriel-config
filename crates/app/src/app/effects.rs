//! Effects and effect groups editor (UI-013): manages bundled Umbriel effects, custom
//! `[effects.preset.<name>]` presets, and `[effects.pool.<name>]` groups.

use std::collections::BTreeSet;

use eframe::egui::{self, RichText};
use umbriel_config_core::effects::{self, BundledEffect, BundledState, NameError, SchemaOptions};
use umbriel_config_core::schema::Opt;
use umbriel_config_core::{Table, Value, value};

use crate::control::{self, Field, Known};
use crate::text::Text;

use super::{App, config_path};

#[derive(Default)]
pub(crate) struct State {
    expanded_presets: BTreeSet<String>,
    expanded_pools: BTreeSet<String>,
    adding_preset: Option<NewPreset>,
    adding_pool: Option<NewPool>,
}

impl State {
    pub(crate) fn reset(&mut self) {
        self.expanded_presets.clear();
        self.expanded_pools.clear();
        self.adding_preset = None;
        self.adding_pool = None;
    }
}

struct NewPreset {
    name: String,
    kind: String,
    shader: String,
}

struct NewPool {
    name: String,
    kind: String,
}

impl App {
    /// Editor for `effects.preset`: bundled effects, custom presets, and external presets.
    pub(super) fn effects_presets(&mut self, ui: &mut egui::Ui, opt: &Opt, known: &Known) {
        let editable = self.editable();
        let (name, description) = self.text.setting(&opt.path);
        config_path::name(ui, RichText::new(name).strong().size(15.0), &opt.path);
        if !description.is_empty() {
            ui.label(description);
        }
        config_path::if_unnamed(ui, &self.text, &opt.path, &opt.path);
        ui.add_space(4.0);

        let bundled_list = self.bundled_effects.clone();
        if !bundled_list.is_empty() {
            ui.label(RichText::new(self.text.get("effects-bundled-heading")).strong());
            ui.add_space(2.0);
            for bundled in &bundled_list {
                self.bundled_effect_row(ui, editable, bundled, known);
                ui.separator();
            }
        }

        let schema_opts = SchemaOptions::from_schema(&self.schema);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(self.text.get("effects-custom-heading")).strong());
            ui.add_enabled_ui(editable && self.effects.adding_preset.is_none(), |ui| {
                if ui.button(self.text.get("effects-custom-add")).clicked() {
                    self.effects.adding_preset = Some(NewPreset {
                        name: String::new(),
                        kind: schema_opts.default_preset_kind().to_owned(),
                        shader: String::new(),
                    });
                }
            });
        });

        if editable && self.effects.adding_preset.is_some() {
            self.new_preset_form(ui, &schema_opts);
        }

        let custom = effects::custom_presets(&self.loaded.owned, &bundled_list);
        for (preset_name, table) in custom {
            self.custom_preset_row(ui, editable, &preset_name, &table, known);
            ui.separator();
        }

        let external = effects::external_presets(
            &self.loaded.owned,
            &self.saved,
            &self.loaded.effective,
            &bundled_list,
        );
        for (preset_name, table) in external {
            let kind = table
                .get("kind")
                .and_then(Value::as_str)
                .map(|k| self.text.choice("effects.preset.<name>.kind", k))
                .unwrap_or_default();
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&preset_name).strong());
                if !kind.is_empty() {
                    ui.weak(kind);
                }
                ui.weak(self.text.get("set-elsewhere"));
            });
            ui.separator();
        }
    }

    fn bundled_effect_row(
        &mut self,
        ui: &mut egui::Ui,
        editable: bool,
        bundled: &BundledEffect,
        known: &Known,
    ) {
        let state = effects::bundled_state(
            &self.loaded.owned,
            &self.loaded.effect_includes,
            &self.loaded.external,
            &self.loaded.external_entries,
            bundled,
        );
        if state == BundledState::External {
            let kind = effects::external_preset(
                &self.loaded.external,
                &self.loaded.external_entries,
                &bundled.name,
            )
            .and_then(|t| t.get("kind"))
            .and_then(Value::as_str)
            .unwrap_or(&bundled.kind);
            let kind_label = self.text.choice("effects.preset.<name>.kind", kind);
            ui.push_id(("bundled-effect", &bundled.name), |ui| {
                ui.horizontal_wrapped(|ui| {
                    ui.label(RichText::new(&bundled.name).strong());
                    ui.weak(kind_label);
                    ui.weak(self.text.get("set-elsewhere"));
                });
            });
            return;
        }
        let active = state != BundledState::Off;
        let expanded = active && self.effects.expanded_presets.contains(&bundled.name);
        let kind_label = self
            .text
            .choice("effects.preset.<name>.kind", &bundled.kind);

        let mut toggled: Option<bool> = None;
        let mut toggle_expand = false;
        let mut reset_defaults = false;

        ui.push_id(("bundled-effect", &bundled.name), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.add_enabled_ui(editable, |ui| {
                    let mut on = active;
                    let cb = ui.checkbox(&mut on, "");
                    let toggle_name = self
                        .text
                        .with("effects-toggle-name", &[("name", &bundled.name)]);
                    ui.ctx()
                        .accesskit_node_builder(cb.id, |node| node.set_label(toggle_name));
                    if cb.changed() {
                        toggled = Some(on);
                    }
                });

                ui.label(RichText::new(&bundled.name).strong());
                ui.weak(kind_label);
                if state == BundledState::Customized {
                    ui.weak(self.text.get("effects-customized"));
                }

                if active {
                    let (btn_text, btn_acc) = if expanded {
                        (
                            self.text.get("list-collapse"),
                            self.text
                                .with("effects-hide-name", &[("name", &bundled.name)]),
                        )
                    } else {
                        (
                            self.text.get("list-expand"),
                            self.text
                                .with("effects-edit-name", &[("name", &bundled.name)]),
                        )
                    };
                    let btn = ui.small_button(btn_text);
                    ui.ctx()
                        .accesskit_node_builder(btn.id, |node| node.set_label(btn_acc));
                    if btn.clicked() {
                        toggle_expand = true;
                    }
                }

                if state == BundledState::Customized {
                    ui.add_enabled_ui(editable, |ui| {
                        let btn = ui.small_button(self.text.get("effects-reset-defaults"));
                        let acc = self
                            .text
                            .with("effects-reset-name", &[("name", &bundled.name)]);
                        ui.ctx()
                            .accesskit_node_builder(btn.id, |node| node.set_label(acc));
                        if btn.clicked() {
                            reset_defaults = true;
                        }
                    });
                }
            });
        });

        if let Some(on) = toggled {
            if on {
                effects::include_bundled(
                    &self.loaded.owned,
                    &mut self.loaded.effect_includes,
                    &self.loaded.external,
                    &self.loaded.external_entries,
                    bundled,
                );
            } else {
                effects::exclude_bundled(
                    &mut self.loaded.owned,
                    &mut self.loaded.effect_includes,
                    &mut self.loaded.external,
                    bundled,
                );
                self.effects.expanded_presets.remove(&bundled.name);
            }
            self.message.clear();
            return;
        }
        if reset_defaults {
            effects::reset_bundled_to_defaults(
                &mut self.loaded.owned,
                &mut self.loaded.effect_includes,
                &self.loaded.external,
                &self.loaded.external_entries,
                bundled,
            );
            self.message.clear();
            return;
        }
        if toggle_expand {
            if expanded {
                self.effects.expanded_presets.remove(&bundled.name);
            } else {
                self.effects.expanded_presets.insert(bundled.name.clone());
            }
        }

        if active && self.effects.expanded_presets.contains(&bundled.name) {
            let current = effects::owned_preset(&self.loaded.owned, &bundled.name)
                .cloned()
                .unwrap_or_else(|| bundled.defaults.clone());
            self.preset_settings_editor(
                ui,
                editable,
                &bundled.name,
                &current,
                Some(bundled),
                known,
            );
        }
    }

    fn custom_preset_row(
        &mut self,
        ui: &mut egui::Ui,
        editable: bool,
        preset_name: &str,
        table: &Table,
        known: &Known,
    ) {
        let expanded = self.effects.expanded_presets.contains(preset_name);
        let kind_label = table
            .get("kind")
            .and_then(Value::as_str)
            .map(|k| self.text.choice("effects.preset.<name>.kind", k))
            .unwrap_or_default();

        let mut toggle_expand = false;
        let mut remove = false;

        ui.push_id(("custom-preset", preset_name), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(preset_name).strong());
                if !kind_label.is_empty() {
                    ui.weak(kind_label);
                }

                let (btn_text, btn_acc) = if expanded {
                    (
                        self.text.get("list-collapse"),
                        self.text
                            .with("effects-hide-name", &[("name", preset_name)]),
                    )
                } else {
                    (
                        self.text.get("list-expand"),
                        self.text
                            .with("effects-edit-name", &[("name", preset_name)]),
                    )
                };
                let btn = ui.small_button(btn_text);
                ui.ctx()
                    .accesskit_node_builder(btn.id, |node| node.set_label(btn_acc));
                if btn.clicked() {
                    toggle_expand = true;
                }

                ui.add_enabled_ui(editable, |ui| {
                    let del = ui.small_button(self.text.get("remove"));
                    let del_acc = self
                        .text
                        .with("effects-remove-name", &[("name", preset_name)]);
                    ui.ctx()
                        .accesskit_node_builder(del.id, |node| node.set_label(del_acc));
                    if del.clicked() {
                        remove = true;
                    }
                });
            });
        });

        if remove {
            effects::remove_preset(&mut self.loaded.owned, preset_name);
            self.effects.expanded_presets.remove(preset_name);
            self.message.clear();
            return;
        }
        if toggle_expand {
            if expanded {
                self.effects.expanded_presets.remove(preset_name);
            } else {
                self.effects.expanded_presets.insert(preset_name.to_owned());
            }
        }
        if self.effects.expanded_presets.contains(preset_name) {
            self.preset_settings_editor(ui, editable, preset_name, table, None, known);
        }
    }

    fn preset_settings_editor(
        &mut self,
        ui: &mut egui::Ui,
        editable: bool,
        preset_name: &str,
        current: &Table,
        bundled: Option<&BundledEffect>,
        known: &Known,
    ) {
        let opts: Vec<Opt> = self.schema.per_effect_preset().cloned().collect();
        let kind = bundled
            .map(|b| b.kind.as_str())
            .or_else(|| current.get("kind").and_then(Value::as_str))
            .unwrap_or("");
        let mut updates: Vec<(Vec<String>, Value)> = Vec::new();
        let mut removals: Vec<Vec<String>> = Vec::new();
        let mut to_add: Option<(Vec<String>, Value)> = None;
        let mut overlay_chosen: Option<String> = None;

        ui.indent(("preset-settings", preset_name), |ui| {
            let mut available: Vec<(&Opt, Vec<String>)> = Vec::new();
            for opt in &opts {
                let rel: Vec<String> = opt.segments().into_iter().skip(3).collect();
                if bundled.is_some() && rel == ["kind"] {
                    continue;
                }
                let Some(cur_val) = value::get(current, &rel).cloned() else {
                    if self.preset_fields.allows(kind, &rel) && control::kind(opt).is_some() {
                        available.push((opt, rel));
                    }
                    continue;
                };
                let mut path = ["effects", "preset", preset_name]
                    .map(str::to_owned)
                    .to_vec();
                path.extend(rel.iter().cloned());
                let key = value::dotted(&path);
                let (label_text, desc) = self.text.setting(&opt.path);
                let removable = rel != ["kind"] && rel != ["shader"];

                ui.horizontal_wrapped(|ui| {
                    let width =
                        control::name_width(ui, &self.text.get("remove")).clamp(160.0, 440.0);
                    let label = ui
                        .vertical(|ui| {
                            ui.set_width(width);
                            ui.spacing_mut().item_spacing.y = 2.0;
                            let title = RichText::new(&label_text).strong();
                            let l = config_path::name(ui, title, &key);
                            if !desc.is_empty() {
                                ui.label(desc);
                            }
                            config_path::if_unnamed(ui, &self.text, &opt.path, &key);
                            l.id
                        })
                        .inner;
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
                    ui.add_enabled_ui(editable, |ui| {
                        ui.spacing_mut().slider_width = 150.0;
                        if control::kind(opt).is_none() {
                            ui.weak(self.text.get("no-editor"));
                        } else if let Some(new_val) = field.show(ui, &cur_val) {
                            if opt.path == "effects.preset.<name>.overlay"
                                && let Some(s) = new_val.as_str()
                                && !s.is_empty()
                            {
                                overlay_chosen = Some(s.to_owned());
                            }
                            updates.push((rel.clone(), new_val));
                        }
                        if removable {
                            let rem = ui.small_button(self.text.get("remove"));
                            let rem_acc = self.text.with(
                                "effects-setting-remove-name",
                                &[("setting", &label_text), ("name", preset_name)],
                            );
                            ui.ctx()
                                .accesskit_node_builder(rem.id, |node| node.set_label(rem_acc));
                            if rem.clicked() {
                                removals.push(rel.clone());
                            }
                        }
                    });
                });
            }

            if !available.is_empty() {
                ui.add_enabled_ui(editable, |ui| {
                    let add_text = self.text.get("effects-preset-add-setting");
                    let add_acc = self
                        .text
                        .with("effects-preset-add-setting-name", &[("name", preset_name)]);
                    let resp = egui::ComboBox::from_id_salt(("preset-add-setting", preset_name))
                        .selected_text(add_text)
                        .show_ui(ui, |ui| {
                            for (opt, rel) in &available {
                                let (setting_name, _) = self.text.setting(&opt.path);
                                if ui.selectable_label(false, setting_name).clicked() {
                                    to_add = Some((rel.clone(), control::initial(opt)));
                                }
                            }
                        })
                        .response;
                    ui.ctx()
                        .accesskit_node_builder(resp.id, |node| node.set_label(add_acc));
                });
            }
        });

        if let Some(overlay) = overlay_chosen {
            effects::ensure_bundled_included(
                &self.loaded.owned,
                &mut self.loaded.effect_includes,
                &self.loaded.external,
                &self.loaded.external_entries,
                &self.bundled_effects,
                &overlay,
            );
        }

        for (rel, val) in updates.into_iter().chain(to_add) {
            let refs: Vec<&str> = rel.iter().map(String::as_str).collect();
            if let Some(bundled) = bundled {
                effects::set_bundled_field(
                    &mut self.loaded.owned,
                    &mut self.loaded.effect_includes,
                    &mut self.loaded.external,
                    &self.loaded.external_entries,
                    bundled,
                    &refs,
                    val,
                );
            } else {
                let new_kind = (rel == ["kind"])
                    .then(|| val.as_str().map(str::to_owned))
                    .flatten();
                effects::set_preset_field(&mut self.loaded.owned, preset_name, &refs, val);
                if let Some(new_kind) = new_kind {
                    effects::prune_preset_fields(
                        &mut self.loaded.owned,
                        preset_name,
                        &new_kind,
                        &self.schema,
                        &self.preset_fields,
                    );
                }
            }
            self.message.clear();
        }
        for rel in removals {
            let refs: Vec<&str> = rel.iter().map(String::as_str).collect();
            if let Some(bundled) = bundled {
                effects::unset_bundled_field(
                    &mut self.loaded.owned,
                    &mut self.loaded.effect_includes,
                    &mut self.loaded.external,
                    &self.loaded.external_entries,
                    bundled,
                    &refs,
                );
            } else {
                effects::unset_preset_field(&mut self.loaded.owned, preset_name, &refs);
            }
            self.message.clear();
        }
    }

    fn new_preset_form(&mut self, ui: &mut egui::Ui, schema_opts: &SchemaOptions) {
        let mut commit: Option<(String, String, String)> = None;
        let mut cancel = false;

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(self.text.get("effects-custom-new-title")).strong());
            let Some(draft) = self.effects.adding_preset.as_mut() else {
                return;
            };
            ui.horizontal_wrapped(|ui| {
                let name_label = ui.label(self.text.get("effects-name")).id;
                ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(180.0))
                    .labelled_by(name_label);

                let kind_label = ui.label(self.text.get("effects-kind")).id;
                let shown = self.text.choice("effects.preset.<name>.kind", &draft.kind);
                egui::ComboBox::from_id_salt("new-preset-kind")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for k in &schema_opts.preset_kinds {
                            let label = self.text.choice("effects.preset.<name>.kind", k);
                            ui.selectable_value(&mut draft.kind, k.clone(), label);
                        }
                    })
                    .response
                    .labelled_by(kind_label);

                let shader_label = ui.label(self.text.get("effects-shader")).id;
                ui.add(egui::TextEdit::singleline(&mut draft.shader).desired_width(240.0))
                    .labelled_by(shader_label);
            });

            let name_check = effects::validate_new_name(
                &self.loaded.owned,
                &self.saved,
                &self.loaded.effective,
                &self.loaded.effect_includes,
                &self.loaded.external,
                &self.loaded.external_entries,
                &self.bundled_effects,
                &draft.name,
            );
            if let Err(err) = name_check
                && !matches!(err, NameError::Empty)
            {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    name_error_text(&self.text, &draft.name, err),
                );
            }
            let can_add = name_check.is_ok() && !draft.shader.trim().is_empty();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(can_add, egui::Button::new(self.text.get("add")))
                    .clicked()
                {
                    commit = Some((
                        draft.name.trim().to_owned(),
                        draft.kind.clone(),
                        draft.shader.trim().to_owned(),
                    ));
                }
                if ui.button(self.text.get("cancel")).clicked() {
                    cancel = true;
                }
            });
        });

        if let Some((name, kind, shader)) = commit {
            effects::add_preset(&mut self.loaded.owned, &name, &kind, &shader);
            self.effects.expanded_presets.insert(name);
            self.effects.adding_preset = None;
            self.message.clear();
        } else if cancel {
            self.effects.adding_preset = None;
        }
    }

    /// Editor for `effects.pool`: effect groups.
    pub(super) fn effects_pools(&mut self, ui: &mut egui::Ui, opt: &Opt, known: &Known) {
        let editable = self.editable();
        let (name, description) = self.text.setting(&opt.path);
        config_path::name(ui, RichText::new(name).strong().size(15.0), &opt.path);
        if !description.is_empty() {
            ui.label(description);
        }
        config_path::if_unnamed(ui, &self.text, &opt.path, &opt.path);
        ui.add_space(4.0);

        let schema_opts = SchemaOptions::from_schema(&self.schema);
        ui.add_enabled_ui(editable && self.effects.adding_pool.is_none(), |ui| {
            if ui.button(self.text.get("effects-pool-add")).clicked() {
                self.effects.adding_pool = Some(NewPool {
                    name: String::new(),
                    kind: schema_opts.default_pool_kind().to_owned(),
                });
            }
        });

        if editable && self.effects.adding_pool.is_some() {
            self.new_pool_form(ui, &schema_opts);
        }

        let owned_pools = effects::pools(&self.loaded.owned);
        let ext_pools =
            effects::external_pools(&self.loaded.owned, &self.saved, &self.loaded.effective);

        if owned_pools.is_empty() && ext_pools.is_empty() {
            ui.weak(self.text.get("effects-pool-empty"));
            ui.separator();
            return;
        }

        for (pool_name, table) in owned_pools {
            self.pool_row(ui, editable, &pool_name, &table, known, &schema_opts);
            ui.separator();
        }

        for (pool_name, table) in ext_pools {
            let kind = table
                .get("kind")
                .and_then(Value::as_str)
                .map(|k| self.text.choice("effects.pool.<name>.kind", k))
                .unwrap_or_default();
            let members = effects::pool_members(&table);
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(&pool_name).strong());
                if !kind.is_empty() {
                    ui.weak(kind);
                }
                if !members.is_empty() {
                    ui.label(self.text.list(&members));
                }
                ui.weak(self.text.get("set-elsewhere"));
            });
            ui.separator();
        }
    }

    fn new_pool_form(&mut self, ui: &mut egui::Ui, schema_opts: &SchemaOptions) {
        let mut commit: Option<(String, String)> = None;
        let mut cancel = false;

        egui::Frame::group(ui.style()).show(ui, |ui| {
            ui.label(RichText::new(self.text.get("effects-pool-new-title")).strong());
            let Some(draft) = self.effects.adding_pool.as_mut() else {
                return;
            };
            ui.horizontal_wrapped(|ui| {
                let name_label = ui.label(self.text.get("effects-pool-name")).id;
                ui.add(egui::TextEdit::singleline(&mut draft.name).desired_width(180.0))
                    .labelled_by(name_label);

                let kind_label = ui.label(self.text.get("effects-kind")).id;
                let shown = self.text.choice("effects.pool.<name>.kind", &draft.kind);
                egui::ComboBox::from_id_salt("new-pool-kind")
                    .selected_text(shown)
                    .show_ui(ui, |ui| {
                        for k in &schema_opts.pool_kinds {
                            let label = self.text.choice("effects.pool.<name>.kind", k);
                            ui.selectable_value(&mut draft.kind, k.clone(), label);
                        }
                    })
                    .response
                    .labelled_by(kind_label);
            });

            let name_check = effects::validate_new_name(
                &self.loaded.owned,
                &self.saved,
                &self.loaded.effective,
                &self.loaded.effect_includes,
                &self.loaded.external,
                &self.loaded.external_entries,
                &self.bundled_effects,
                &draft.name,
            );
            if let Err(err) = name_check
                && !matches!(err, NameError::Empty)
            {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    name_error_text(&self.text, &draft.name, err),
                );
            }
            let can_add = name_check.is_ok();
            ui.horizontal(|ui| {
                if ui
                    .add_enabled(
                        can_add,
                        egui::Button::new(self.text.get("effects-pool-create")),
                    )
                    .clicked()
                {
                    commit = Some((draft.name.trim().to_owned(), draft.kind.clone()));
                }
                if ui.button(self.text.get("cancel")).clicked() {
                    cancel = true;
                }
            });
        });

        if let Some((name, kind)) = commit {
            effects::add_pool(
                &mut self.loaded.owned,
                &name,
                &kind,
                schema_opts.default_pool_selection.as_deref(),
            );
            self.effects.expanded_pools.insert(name);
            self.effects.adding_pool = None;
            self.message.clear();
        } else if cancel {
            self.effects.adding_pool = None;
        }
    }

    fn pool_row(
        &mut self,
        ui: &mut egui::Ui,
        editable: bool,
        pool_name: &str,
        table: &Table,
        known: &Known,
        schema_opts: &SchemaOptions,
    ) {
        let expanded = self.effects.expanded_pools.contains(pool_name);
        let kind = table
            .get("kind")
            .and_then(Value::as_str)
            .unwrap_or(schema_opts.default_pool_kind())
            .to_owned();
        let selection = table
            .get("selection")
            .and_then(Value::as_str)
            .unwrap_or(schema_opts.default_pool_selection())
            .to_owned();
        let members = effects::pool_members(table);
        let kind_label = self.text.choice("effects.pool.<name>.kind", &kind);

        let mut toggle_expand = false;
        let mut remove_pool = false;

        ui.push_id(("effect-pool", pool_name), |ui| {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(pool_name).strong());
                ui.weak(&kind_label);
                if members.is_empty() {
                    ui.colored_label(
                        ui.visuals().warn_fg_color,
                        self.text.get("effects-pool-empty-badge"),
                    );
                } else {
                    ui.label(self.text.list(&members));
                }

                let (btn_text, btn_acc) = if expanded {
                    (
                        self.text.get("list-collapse"),
                        self.text
                            .with("effects-pool-hide-name", &[("name", pool_name)]),
                    )
                } else {
                    (
                        self.text.get("list-expand"),
                        self.text
                            .with("effects-pool-edit-name", &[("name", pool_name)]),
                    )
                };
                let btn = ui.small_button(btn_text);
                ui.ctx()
                    .accesskit_node_builder(btn.id, |node| node.set_label(btn_acc));
                if btn.clicked() {
                    toggle_expand = true;
                }

                ui.add_enabled_ui(editable, |ui| {
                    let del = ui.small_button(self.text.get("remove"));
                    let del_acc = self
                        .text
                        .with("effects-pool-remove-name", &[("name", pool_name)]);
                    ui.ctx()
                        .accesskit_node_builder(del.id, |node| node.set_label(del_acc));
                    if del.clicked() {
                        remove_pool = true;
                    }
                });
            });
        });

        if remove_pool {
            effects::remove_pool(&mut self.loaded.owned, pool_name);
            self.effects.expanded_pools.remove(pool_name);
            self.message.clear();
            return;
        }
        if toggle_expand {
            if expanded {
                self.effects.expanded_pools.remove(pool_name);
            } else {
                self.effects.expanded_pools.insert(pool_name.to_owned());
            }
        }
        if !self.effects.expanded_pools.contains(pool_name) {
            return;
        }

        let mut new_kind: Option<String> = None;
        let mut new_selection: Option<String> = None;
        let mut add_member: Option<String> = None;
        let mut remove_member: Option<usize> = None;

        let path =
            |key: &str| value::dotted(&["effects", "pool", pool_name, key].map(str::to_owned));
        ui.indent(("pool-details", pool_name), |ui| {
            ui.add_enabled_ui(editable, |ui| {
                // Kind selector.
                ui.horizontal_wrapped(|ui| {
                    let (label, _) = self.text.setting("effects.pool.<name>.kind");
                    config_path::name(ui, RichText::new(&label).strong(), &path("kind"));
                    let mut chosen = kind.clone();
                    let resp = egui::ComboBox::from_id_salt(("pool-kind", pool_name))
                        .selected_text(self.text.choice("effects.pool.<name>.kind", &chosen))
                        .show_ui(ui, |ui| {
                            for k in &schema_opts.pool_kinds {
                                let text = self.text.choice("effects.pool.<name>.kind", k);
                                ui.selectable_value(&mut chosen, k.clone(), text);
                            }
                        })
                        .response;
                    let acc = self
                        .text
                        .with("effects-pool-kind-name", &[("name", pool_name)]);
                    ui.ctx()
                        .accesskit_node_builder(resp.id, |node| node.set_label(acc));
                    if chosen != kind {
                        new_kind = Some(chosen);
                    }
                });

                // Selection strategy selector.
                ui.horizontal_wrapped(|ui| {
                    let (label, _) = self.text.setting("effects.pool.<name>.selection");
                    config_path::name(ui, RichText::new(&label).strong(), &path("selection"));
                    let mut chosen = selection.clone();
                    let resp = egui::ComboBox::from_id_salt(("pool-selection", pool_name))
                        .selected_text(self.text.choice("effects.pool.<name>.selection", &chosen))
                        .show_ui(ui, |ui| {
                            for s in &schema_opts.pool_selections {
                                let text = self.text.choice("effects.pool.<name>.selection", s);
                                ui.selectable_value(&mut chosen, s.clone(), text);
                            }
                        })
                        .response;
                    let acc = self
                        .text
                        .with("effects-pool-selection-name", &[("name", pool_name)]);
                    ui.ctx()
                        .accesskit_node_builder(resp.id, |node| node.set_label(acc));
                    if chosen != selection {
                        new_selection = Some(chosen);
                    }
                });

                // Members list.
                let (choose_label, _) = self.text.setting("effects.pool.<name>.choose");
                config_path::name(ui, RichText::new(choose_label).strong(), &path("choose"));
                for (i, member) in members.iter().enumerate() {
                    ui.horizontal(|ui| {
                        ui.label(member);
                        let del = ui.small_button(self.text.get("remove"));
                        let acc = self.text.with(
                            "effects-pool-member-remove-name",
                            &[("effect", member), ("name", pool_name)],
                        );
                        ui.ctx()
                            .accesskit_node_builder(del.id, |node| node.set_label(acc));
                        if del.clicked() {
                            remove_member = Some(i);
                        }
                    });
                }

                // Offer presets (never pools) of the matching kind not already in `members`.
                let candidates: Vec<String> = known
                    .presets_of_kind(&kind)
                    .into_iter()
                    .filter(|p| !members.iter().any(|m| m == p))
                    .collect();
                if !candidates.is_empty() {
                    let add_label = self.text.get("effects-pool-add-member");
                    let add_acc = self
                        .text
                        .with("effects-pool-add-member-name", &[("name", pool_name)]);
                    let resp = egui::ComboBox::from_id_salt(("pool-add-member", pool_name))
                        .selected_text(add_label)
                        .show_ui(ui, |ui| {
                            for candidate in &candidates {
                                if ui.selectable_label(false, candidate).clicked() {
                                    add_member = Some(candidate.clone());
                                }
                            }
                        })
                        .response;
                    ui.ctx()
                        .accesskit_node_builder(resp.id, |node| node.set_label(add_acc));
                }
            });

            if members.is_empty() {
                ui.colored_label(
                    ui.visuals().warn_fg_color,
                    self.text.get("effects-pool-empty-warning"),
                );
            }
        });

        if let Some(k) = new_kind {
            effects::set_pool_kind(&mut self.loaded.owned, pool_name, &k);
            let allowed = known.presets_of_kind(&k);
            let current_members = effects::owned_pool(&self.loaded.owned, pool_name)
                .map(effects::pool_members)
                .unwrap_or_default();
            for (i, member) in current_members.iter().enumerate().rev() {
                if !allowed.iter().any(|a| a == member) {
                    effects::remove_pool_member(&mut self.loaded.owned, pool_name, i);
                }
            }
            self.message.clear();
        }
        if let Some(s) = new_selection {
            effects::set_pool_selection(&mut self.loaded.owned, pool_name, &s);
            self.message.clear();
        }
        if let Some(member) = add_member {
            effects::add_pool_member(
                &mut self.loaded.owned,
                &mut self.loaded.effect_includes,
                &self.loaded.external,
                &self.loaded.external_entries,
                &self.bundled_effects,
                pool_name,
                &member,
            );
            self.message.clear();
        }
        if let Some(index) = remove_member {
            effects::remove_pool_member(&mut self.loaded.owned, pool_name, index);
            self.message.clear();
        }
    }
}

fn name_error_text(text: &Text, name: &str, err: NameError) -> String {
    match err {
        NameError::Empty => text.get("effects-error-empty"),
        NameError::Duplicate => text.with("effects-error-duplicate", &[("name", name.trim())]),
    }
}

#[cfg(test)]
mod tests {
    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::{By, NodeT, Queryable};
    use umbriel_config_core::Value;
    use umbriel_config_core::effects;
    use umbriel_config_core::store::Store;
    use umbriel_config_core::umbriel::Umbriel;

    use super::*;
    use crate::app::tests::{managed_with, settle};

    type Window = Harness<'static, App>;

    fn open_effects(config: &str) -> (tempfile::TempDir, Store, Window) {
        let temp = tempfile::tempdir().unwrap();
        let (store, mut ui) = managed_with(&temp, config, Umbriel::default(), false);
        ui.get_by_label("Effects").click();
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

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_bundled_effects_are_offered_without_editing_files() {
        let (_temp, _store, mut ui) = open_effects("[appearance]\nprefer_no_csd = false\n");

        // Built-in effects section lists bundled effects without editing any file.
        assert!(ui.query_by_label("Built-in effects").is_some());
        assert!(ui.query_by_label("Enable pulse").is_some());
        assert!(ui.query_by_label("Enable reveal").is_some());

        // Top-level Border effect menu offers `pulse` and `audio` right away.
        ui.get(By::new().label("Border effect").role(Role::ComboBox))
            .click();
        ui.run();
        assert!(
            ui.query(By::new().label("pulse").role(Role::Button))
                .is_some()
        );
        assert!(
            ui.query(By::new().label("audio").role(Role::Button))
                .is_some()
        );

        // Animations section also offers bundled animation effects such as `reveal`.
        ui.get_by_label("Animations").click();
        ui.run();
        ui.get_by_label("Edit Window opening animation").click();
        ui.run();
        ui.get(
            By::new()
                .label("Window opening effect")
                .role(Role::ComboBox),
        )
        .click();
        ui.run();
        assert!(
            ui.query(By::new().label("reveal").role(Role::Button))
                .is_some()
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_choosing_bundled_effect_includes_it_and_settings_can_be_changed() {
        let (_temp, store, mut ui) = open_effects("[appearance]\nprefer_no_csd = false\n");

        // Choosing `pulse` from the Border effect menu automatically includes it.
        ui.get(By::new().label("Border effect").role(Role::ComboBox))
            .click();
        ui.run();
        ui.get(By::new().label("pulse").role(Role::Button)).click();
        ui.run();

        assert!(
            ui.state()
                .loaded
                .effect_includes
                .iter()
                .any(|p| { p.to_string_lossy().ends_with("border/pulse/effect.toml") })
        );
        assert!(ui.state().dirty());

        // Save and verify sections/effects.toml has the include and passes Umbriel validation.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());
        let effects_toml =
            std::fs::read_to_string(store.config_dir.join("sections/effects.toml")).unwrap();
        assert!(effects_toml.contains("[include]"));
        assert!(effects_toml.contains("border/pulse/effect.toml"));

        // Expand `pulse` and change one of its own settings ("Use theme colors").
        ui.get_by_label("Edit pulse").click();
        ui.run();
        ui.get(By::new().label("Use theme colors").role(Role::CheckBox))
            .click();
        ui.run();

        // Editing replaces the include with an owned `[effects.preset.pulse]` table.
        assert!(ui.state().loaded.effect_includes.is_empty());
        assert_eq!(
            effects::owned_preset(&ui.state().loaded.owned, "pulse")
                .and_then(|p| p.get("palette"))
                .and_then(Value::as_bool),
            Some(false)
        );
        assert!(ui.query_by_label("Customized").is_some());

        // Save customized preset and verify Umbriel accepts it cleanly.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());

        // Reset to defaults restores the clean include and removes the owned preset.
        ui.get_by_label("Reset pulse to defaults").click();
        ui.run();
        assert!(effects::owned_preset(&ui.state().loaded.owned, "pulse").is_none());
        assert!(
            ui.state()
                .loaded
                .effect_includes
                .iter()
                .any(|p| { p.to_string_lossy().ends_with("border/pulse/effect.toml") })
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_effect_groups_can_be_made_and_saved() {
        let (_temp, store, mut ui) = open_effects("[appearance]\nprefer_no_csd = false\n");

        assert!(ui.query_by_label("No effect groups yet.").is_some());

        // Create a border effect group.
        ui.get_by_label("Add group").click();
        ui.run();
        type_into(&mut ui, "Group name", "my_borders");
        ui.get_by_label("Create group").click();
        ui.run();

        // Empty group shows warning before members are added.
        assert!(
            ui.query_by_label(
                "Add at least one effect before saving, or Umbriel will warn that this group is empty."
            )
            .is_some()
        );

        // Add `pulse` and `audio` to the group (auto-including both bundled effects).
        ui.get_by_label("Add effect to group my_borders").click();
        ui.run();
        ui.get(By::new().label("pulse").role(Role::Button)).click();
        ui.run();

        ui.get_by_label("Add effect to group my_borders").click();
        ui.run();
        ui.get(By::new().label("audio").role(Role::Button)).click();
        ui.run();

        // Change picking order to "In order" (`round_robin`).
        ui.get_by_label("Picking order for group my_borders")
            .click();
        ui.run();
        ui.get_by_label("In order").click();
        ui.run();

        // Select the new group in the Border effect menu.
        ui.get(By::new().label("Border effect").role(Role::ComboBox))
            .click();
        ui.run();
        ui.get(By::new().label("my_borders").role(Role::Button))
            .click();
        ui.run();

        // Save and verify persistence + Umbriel validation.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(ui.query_by_label("Saved.").is_some());

        let reloaded = store.load().unwrap();
        let pool = effects::owned_pool(&reloaded.owned, "my_borders").expect("saved pool");
        assert_eq!(effects::pool_members(pool), vec!["pulse", "audio"]);
        assert_eq!(
            pool.get("selection").and_then(Value::as_str),
            Some("round_robin")
        );
        assert_eq!(reloaded.effect_includes.len(), 2);

        // Remove the group.
        ui.get_by_label("Remove group my_borders").click();
        ui.run();
        assert!(effects::owned_pool(&ui.state().loaded.owned, "my_borders").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_discard_reverts_bundled_includes_and_duplicate_group_is_refused() {
        let (_temp, _store, mut ui) = open_effects("[appearance]\nprefer_no_csd = false\n");

        // Duplicate name colliding with bundled effect `pulse` is refused.
        ui.get_by_label("Add group").click();
        ui.run();
        type_into(&mut ui, "Group name", "pulse");
        assert!(
            ui.query_by_label("“pulse” is already used by another effect or group.")
                .is_some()
        );
        assert!(
            ui.get_by_label("Create group")
                .accesskit_node()
                .is_disabled()
        );
        ui.get_by_label("Cancel").click();
        ui.run();

        // Enable a bundled effect and discard -> reverts includes cleanly.
        ui.get_by_label("Enable pulse").click();
        ui.run();
        assert!(ui.state().dirty());
        assert_eq!(ui.state().loaded.effect_includes.len(), 1);

        ui.get_by_label("Discard").click();
        ui.run();
        assert!(!ui.state().dirty());
        assert!(ui.state().loaded.effect_includes.is_empty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_choosing_bundled_effect_in_action_picker_for_corner_includes_and_saves() {
        let temp = tempfile::tempdir().unwrap();
        let config = "[hot_corners.top_left]\nenabled = true\naction = \"effect-border-set off\"\n";
        // Enable live preview so we also verify that picking an unsaved bundled effect skips
        // live preview instead of sending an unknown effect and reverting the choice.
        let (store, mut ui) = managed_with(&temp, config, Umbriel::default(), true);
        ui.state_mut().search = "hot_corners.top_left.action".into();
        ui.run();

        ui.get(
            By::new()
                .label("Top left corner action: Effect")
                .role(Role::ComboBox),
        )
        .click();
        ui.run();
        ui.get(By::new().label("pulse").role(Role::Button)).click();
        settle(&mut ui);

        assert_eq!(
            value::get(
                &ui.state().loaded.owned,
                &["hot_corners".into(), "top_left".into(), "action".into(),]
            )
            .and_then(Value::as_str),
            Some("effect-border-set pulse")
        );
        assert!(
            ui.state().message.is_empty(),
            "unexpected preview error: {}",
            ui.state().message
        );
        assert!(
            ui.state()
                .loaded
                .effect_includes
                .iter()
                .any(|p| p.to_string_lossy().ends_with("border/pulse/effect.toml"))
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(
            ui.query_by_label("Saved.").is_some(),
            "save failed: {}",
            ui.state().message
        );
        assert!(!ui.state().dirty());
        let effects_toml =
            std::fs::read_to_string(store.config_dir.join("sections/effects.toml")).unwrap();
        assert!(effects_toml.contains("border/pulse/effect.toml"));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_choosing_bundled_effect_in_action_picker_for_shortcut_includes_and_saves() {
        let temp = tempfile::tempdir().unwrap();
        let config = "[keybinds]\n\"Mod+E\" = \"effect-border-set off\"\n\n[keybinds.\"Mod+R\"]\naction = \"overview-open\"\nrelease = \"effect-border-set off\"\n";
        let (store, mut ui) = managed_with(&temp, config, Umbriel::default(), false);
        ui.state_mut().section = "keybinds".into();
        ui.run();

        // Pick `pulse` for Mod+E press action.
        ui.get_by_label_contains("Mod+E: ").click();
        ui.run();
        ui.get(By::new().label("Effect").role(Role::ComboBox))
            .click();
        ui.run();
        ui.get(By::new().label("pulse").role(Role::Button)).click();
        ui.run();
        assert!(
            ui.state()
                .loaded
                .effect_includes
                .iter()
                .any(|p| p.to_string_lossy().ends_with("border/pulse/effect.toml"))
        );

        // Expand Mod+R options and pick `audio` for its release action.
        ui.get_by_label_contains("Mod+R: ").click();
        ui.run();
        ui.get_by_label("More options").click();
        ui.run();
        ui.get(By::new().label("Effect").role(Role::ComboBox))
            .click();
        ui.run();
        ui.get(By::new().label("audio").role(Role::Button)).click();
        ui.run();
        assert!(
            ui.state()
                .loaded
                .effect_includes
                .iter()
                .any(|p| p.to_string_lossy().ends_with("border/audio/effect.toml"))
        );

        // Save and confirm Umbriel validates both shortcuts cleanly.
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(
            ui.query_by_label("Saved.").is_some(),
            "save failed: {}",
            ui.state().message
        );
        let reloaded = store.load().unwrap();
        assert_eq!(reloaded.effect_includes.len(), 2);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_effect_menus_use_schema_kinds_and_selections() {
        let (_temp, _store, mut ui) = open_effects("[appearance]\nprefer_no_csd = false\n");

        // Extend the loaded schema with synthetic values from a hypothetical newer Umbriel.
        for opt in &mut ui.state_mut().schema.options {
            match opt.path.as_str() {
                "effects.preset.<name>.kind" => opt.values.push("future_preset".into()),
                "effects.pool.<name>.kind" => opt.values.push("future_pool".into()),
                "effects.pool.<name>.selection" => {
                    opt.values.push("future_order".into());
                    opt.default = Some(serde_json::Value::String("future_order".into()));
                }
                _ => {}
            }
        }
        ui.run();

        // Custom preset kind menu shows the schema-provided kind.
        ui.get_by_label("Add custom effect").click();
        ui.run();
        ui.get(By::new().label("Kind").role(Role::ComboBox)).click();
        ui.run();
        assert!(ui.query_by_label("Future preset").is_some());
        ui.get_by_label("Cancel").click();
        ui.run();

        // Pool kind menu shows the schema-provided kind, and creating a pool uses the schema's
        // default picking order and offers it in the picking order menu.
        ui.get_by_label("Add group").click();
        ui.run();
        ui.get(By::new().label("Kind").role(Role::ComboBox)).click();
        ui.run();
        assert!(ui.query_by_label("Future pool").is_some());
        ui.get_by_label("Future pool").click();
        ui.run();
        type_into(&mut ui, "Group name", "schema_group");
        ui.get_by_label("Create group").click();
        ui.run();

        let pool = effects::owned_pool(&ui.state().loaded.owned, "schema_group").unwrap();
        assert_eq!(
            pool.get("kind").and_then(Value::as_str),
            Some("future_pool")
        );
        assert_eq!(
            pool.get("selection").and_then(Value::as_str),
            Some("future_order")
        );

        ui.get_by_label("Picking order for group schema_group")
            .click();
        ui.run();
        assert!(ui.query_by_label("Future order").is_some());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_external_bundled_effect_is_shown_as_external_and_saves_without_duplicate() {
        let external_dir = tempfile::tempdir().unwrap();
        let shader = external_dir.path().join("theme.glsl");
        std::fs::write(&shader, "// theme shader\n").unwrap();
        let theme = external_dir.path().join("theme.toml");
        std::fs::write(
            &theme,
            format!(
                "[effects.preset.pulse]\nkind = \"border\"\nshader = \"{}\"\n",
                shader.display()
            ),
        )
        .unwrap();

        let bundled_pulse = effects::discover()
            .into_iter()
            .find(|b| b.name == "pulse")
            .expect("bundled pulse")
            .include_path;

        let cases = [
            format!(
                "[include.optional]\nfiles = [\"{}\"]\n\n[appearance]\nprefer_no_csd = false\n",
                bundled_pulse.display()
            ),
            format!(
                "[include.optional]\nfiles = [\"{}\"]\n\n[appearance]\nprefer_no_csd = false\n",
                theme.display()
            ),
            format!(
                "[include]\nfiles = [\"{}\"]\n\n[appearance]\nprefer_no_csd = false\n",
                theme.display()
            ),
        ];

        for config in cases {
            let (_temp, _store, mut ui) = open_effects(&config);

            // Shown as "Set by another file", not as an off built-in toggle.
            assert!(ui.query_by_label("Set by another file").is_some());
            assert!(ui.query_by_label("Enable pulse").is_none());

            // Choosing `pulse` under Border effect does not add a duplicate include and saves.
            ui.get(By::new().label("Border effect").role(Role::ComboBox))
                .click();
            ui.run();
            ui.get(By::new().label("pulse").role(Role::Button)).click();
            ui.run();
            assert!(
                ui.state().loaded.effect_includes.is_empty(),
                "expected no duplicate include for external pulse"
            );

            ui.get_by_label("Save").click();
            settle(&mut ui);
            assert!(
                ui.query_by_label("Saved.").is_some(),
                "save failed: {}",
                ui.state().message
            );
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn look01_add_setting_offers_only_kind_supported_keys_and_saves_non_border_effect() {
        let (_temp, store, mut ui) = open_effects("[appearance]\nprefer_no_csd = false\n");

        // Enable `reveal` (an animation effect) and expand it.
        ui.get_by_label("Enable reveal").click();
        ui.run();
        ui.get_by_label("Edit reveal").click();
        ui.run();

        // Open "Add setting…": border-only settings like Speed must not be offered, while
        // Use theme colors (`palette`) is accepted for animation effects.
        ui.get_by_label("Add setting to reveal").click();
        ui.run();
        assert!(
            ui.query(By::new().label("Speed").role(Role::Button))
                .is_none()
        );
        assert!(
            ui.query(By::new().label("Light intensity").role(Role::Button))
                .is_none()
        );
        ui.get(By::new().label("Use theme colors").role(Role::Button))
            .click();
        ui.run();

        assert_eq!(
            effects::owned_preset(&ui.state().loaded.owned, "reveal")
                .and_then(|p| p.get("palette"))
                .and_then(Value::as_bool),
            Some(false)
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(
            ui.query_by_label("Saved.").is_some(),
            "save failed: {}",
            ui.state().message
        );
        let reloaded = store.load().unwrap();
        assert_eq!(
            effects::owned_preset(&reloaded.owned, "reveal")
                .and_then(|p| p.get("palette"))
                .and_then(Value::as_bool),
            Some(false)
        );

        // Changing a custom border preset's kind to animation prunes border-only settings so Save
        // still succeeds.
        let shader_file = store.config_dir.join("custom.glsl");
        std::fs::write(&shader_file, "// custom\n").unwrap();
        ui.get_by_label("Add custom effect").click();
        ui.run();
        type_into(&mut ui, "Name", "my_custom");
        ui.get(By::new().label("Kind").role(Role::ComboBox)).click();
        ui.run();
        ui.get(By::new().label("Border").role(Role::Button)).click();
        ui.run();
        type_into(&mut ui, "Shader file", &shader_file.to_string_lossy());
        ui.get(By::new().label("Add").role(Role::Button)).click();
        ui.run();

        ui.get_by_label("Add setting to my_custom").click();
        ui.run();
        ui.get(By::new().label("Speed").role(Role::Button)).click();
        ui.run();
        assert!(
            effects::owned_preset(&ui.state().loaded.owned, "my_custom")
                .and_then(|p| p.get("speed"))
                .is_some()
        );

        // Switch my_custom from Border to Animation -> Speed is pruned and Save succeeds.
        ui.get(By::new().label("Effect kind").role(Role::ComboBox))
            .click();
        ui.run();
        ui.get(By::new().label("Animation").role(Role::Button))
            .click();
        ui.run();
        assert!(
            effects::owned_preset(&ui.state().loaded.owned, "my_custom")
                .and_then(|p| p.get("speed"))
                .is_none()
        );

        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(
            ui.query_by_label("Saved.").is_some(),
            "save failed after kind change: {}",
            ui.state().message
        );
    }
}
