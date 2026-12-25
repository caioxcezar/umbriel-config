//! Controls for settings that name something installed: fonts, keyboard layouts and pointer themes.

use eframe::egui;
use umbriel_config_core::Value;
use umbriel_config_core::fonts::Description;
use umbriel_config_core::keyboards::{Layouts, MAX_LAYOUTS};

use super::Field;

/// Names that Pango turns into the fonts chosen for this system.
const GENERIC_FONTS: [(&str, &str); 3] = [
    ("sans", "font-sans"),
    ("serif", "font-serif"),
    ("monospace", "font-monospace"),
];

/// Used where neither the font nor its default has a size.
const FONT_SIZE: f64 = 10.0;

/// The two settings of keyboard layouts, which are always changed together.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Keyboard {
    Layouts,
    Variants,
}

impl Keyboard {
    pub fn of(path: &str) -> Option<Self> {
        match path {
            "input.keyboard.layout" | "input.device[].layout" => Some(Self::Layouts),
            "input.keyboard.variant" | "input.device[].variant" => Some(Self::Variants),
            _ => None,
        }
    }
}

impl Field<'_> {
    pub(super) fn font(&self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let font = Description::parse(current);
        // The font in use keeps its spelling, so that opening the menu changes nothing.
        let value = |family: &str| {
            if font.is_family(family) {
                current.to_owned()
            } else {
                font.with_family(family).to_string()
            }
        };
        let generic = GENERIC_FONTS.map(|(family, name)| (value(family), self.text.get(name)));
        let installed = self.known.installed.fonts.iter();
        let families = installed.map(|family| (value(family), family.clone()));
        let families: Vec<_> = generic.into_iter().chain(families).collect();
        ui.vertical(|ui| {
            let chosen = self.suggest_from(ui, current, families);
            let size = ui.horizontal(|ui| self.font_size(ui, &font)).inner;
            chosen.or(size.map(|size| font.with_size(size).to_string()))
        })
        .inner
    }

    fn font_size(&self, ui: &mut egui::Ui, font: &Description) -> Option<f64> {
        let setting = self.text.setting(&self.opt.path).0;
        let name = self.text.with("font-size-name", &[("setting", &setting)]);
        let field = Field {
            label: named(ui, &self.text.get("font-size"), name),
            ..*self
        };
        let Some(size) = font.size else {
            let default = self.opt.default.as_ref().and_then(|d| d.as_str());
            let default = default.and_then(|d| Description::parse(d).size);
            let set = ui.button(self.text.get("set")).labelled_by(field.label);
            return set.clicked().then(|| default.unwrap_or(FONT_SIZE));
        };
        field.draft(ui, "size", size, |ui, size| {
            ui.add(
                egui::DragValue::new(size)
                    .range(1.0..=500.0)
                    .clamp_existing_to_range(false)
                    .speed(0.1)
                    .max_decimals(1),
            )
        })
    }

    /// `current` and the new value are tables with both settings, `layout` and `variant`.
    pub(super) fn keyboard(
        &self,
        ui: &mut egui::Ui,
        part: Keyboard,
        current: &Value,
    ) -> Option<Value> {
        let value = |key| current.get(key).and_then(Value::as_str).unwrap_or_default();
        let layouts = Layouts::parse(value("layout"), value("variant"));
        let new = ui
            .vertical(|ui| match part {
                Keyboard::Layouts => self.layouts(ui, &layouts),
                Keyboard::Variants => self.variants(ui, &layouts),
            })
            .inner;
        new.map(|new| Value::Table(new.to_table()))
    }

    fn layouts(&self, ui: &mut egui::Ui, current: &Layouts) -> Option<Layouts> {
        let catalog = &self.known.installed.keyboards;
        let mut new = None;
        let adding_id = egui::Id::unique(("adding", self.key));
        let mut adding = ui
            .data(|d| d.get_temp::<bool>(adding_id))
            .unwrap_or_default();
        let count = current.0.len();
        let key = |i: usize| format!("{} {i}", self.key);
        if count == 0 && !adding {
            ui.label(self.text.get("system-default"));
        }
        for (i, layout) in current.0.iter().enumerate() {
            let key = key(i);
            let mut values = catalog.layouts().to_vec();
            if layout.code.is_empty() {
                values.insert(0, (String::new(), self.text.get("none")));
            }
            ui.horizontal(|ui| {
                let field = Field {
                    key: &key,
                    label: self.position_label(ui, "keyboard-layout-name", i),
                    ..*self
                };
                if let Some(codes) = field.suggest_from(ui, &layout.code, values) {
                    let mut layouts = current.clone();
                    layouts.put(i, &codes);
                    new = Some(layouts);
                }
            });
            ui.horizontal(|ui| {
                let summary = catalog.layout_name(&layout.code);
                if i > 0 && self.small_button(ui, "move-earlier", "list-move-up-name", summary) {
                    let mut layouts = current.clone();
                    layouts.0.swap(i, i - 1);
                    new = Some(layouts);
                }
                if self.small_button(ui, "remove", "list-remove-name", summary) {
                    let mut layouts = current.clone();
                    layouts.0.remove(i);
                    new = Some(layouts);
                }
            });
        }
        if adding {
            let key = key(count);
            let mut values = catalog.layouts().to_vec();
            values.insert(0, (String::new(), self.text.get("keyboard-choose")));
            let field = |label| Field {
                key: &key,
                label,
                ..*self
            };
            let row = ui.horizontal(|ui| {
                let field = field(self.position_label(ui, "keyboard-layout-name", count));
                field.suggest_from(ui, "", values)
            });
            if let Some(codes) = row.inner {
                let mut layouts = current.clone();
                layouts.put(count, &codes);
                new = Some(layouts);
                adding = false;
            }
            if ui.small_button(self.text.get("cancel")).clicked() {
                field(self.label).stop_typing(ui);
                adding = false;
            }
        } else if count >= MAX_LAYOUTS {
            let limit = MAX_LAYOUTS.to_string();
            ui.weak(self.text.with("keyboard-full", &[("count", &limit)]));
        } else if self.small_button(ui, "add", "keyboard-add-name", "") {
            adding = true;
        }
        if new.is_some() {
            // Rows are told apart by their place, which may now belong to another layout.
            for i in 0..=count {
                let key = key(i);
                Field { key: &key, ..*self }.stop_typing(ui);
            }
        }
        ui.data_mut(|d| d.insert_temp(adding_id, adding));
        new.filter(|new| new != current)
    }

    fn variants(&self, ui: &mut egui::Ui, current: &Layouts) -> Option<Layouts> {
        if current.0.is_empty() {
            ui.label(self.text.get("keyboard-variant-no-layout"));
        }
        let catalog = &self.known.installed.keyboards;
        let mut new = None;
        for (i, layout) in current.0.iter().enumerate() {
            let shown = catalog.layout_name(&layout.code);
            let name = self
                .text
                .with("keyboard-variant-name", &[("layout", shown)]);
            // With the layout in the key, an open text field cannot pass to another layout.
            let key = format!("{} {i} {}", self.key, layout.code);
            let field = Field {
                key: &key,
                label: named(ui, shown, name),
                ..*self
            };
            let standard = (String::new(), self.text.get("keyboard-variant-standard"));
            let values = [standard]
                .into_iter()
                .chain(catalog.variants(&layout.code).iter().cloned())
                .collect();
            if let Some(variant) = field.suggest_from(ui, &layout.variant, values) {
                let mut layouts = current.clone();
                layouts.set_variant(i, &variant);
                new = Some(layouts);
            }
        }
        new.filter(|new| new != current)
    }

    /// The number of a row. `name` is the message that screen readers get.
    pub(super) fn position_label(&self, ui: &mut egui::Ui, name: &str, index: usize) -> egui::Id {
        let number = (index + 1).to_string();
        let setting = self.text.setting(&self.opt.path).0;
        let name = self
            .text
            .with(name, &[("setting", &setting), ("number", &number)]);
        named(ui, &number, name)
    }

    /// A button whose accessible name says what it acts on.
    pub(super) fn small_button(
        &self,
        ui: &mut egui::Ui,
        text: &str,
        name: &str,
        summary: &str,
    ) -> bool {
        let button = ui.small_button(self.text.get(text));
        let name = self.text.with(name, &[("summary", summary)]);
        ui.ctx()
            .accesskit_node_builder(button.id, |node| node.set_label(name));
        button.clicked()
    }

    /// Closes the text field of "Custom…".
    pub(super) fn stop_typing(&self, ui: &mut egui::Ui) {
        ui.data_mut(|d| d.remove::<bool>(super::typing_id(self.key)));
        Self::clear_draft::<String>(ui, self.key, "custom");
    }
}

/// A label that shows less than it tells screen readers, where the surroundings give the rest.
fn named(ui: &mut egui::Ui, shown: &str, name: String) -> egui::Id {
    let id = ui.label(shown).id;
    ui.ctx()
        .accesskit_node_builder(id, |node| node.set_value(name));
    id
}
