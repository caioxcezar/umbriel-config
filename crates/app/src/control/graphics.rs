//! The control for lists of graphics cards to ignore.

use eframe::egui;
use umbriel_config_core::Value;
use umbriel_config_core::graphics::Card;

use super::Field;

/// Room for the Reset button beside the menus.
const RESET_WIDTH: f32 = 90.0;

/// How a setting names graphics cards.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Cards {
    Paths,
    Addresses,
}

impl Cards {
    pub fn of(path: &str) -> Option<Self> {
        match path {
            "drm.ignored_devices" => Some(Self::Paths),
            "drm.ignored_pci_addresses" => Some(Self::Addresses),
            _ => None,
        }
    }

    /// What to save for a card, if this setting can name it.
    fn value(self, card: &Card) -> Option<&str> {
        match self {
            Self::Paths => card.path.as_deref(),
            Self::Addresses => card.address.as_deref(),
        }
    }

    fn names(self, card: &Card, value: &str) -> bool {
        match self {
            Self::Paths => card.has_path(value),
            Self::Addresses => card.has_address(value),
        }
    }

    fn same(self, a: &str, b: &str) -> bool {
        match self {
            Self::Paths => a == b,
            Self::Addresses => a.eq_ignore_ascii_case(b),
        }
    }
}

impl Field<'_> {
    pub(super) fn cards(
        &self,
        ui: &mut egui::Ui,
        by: Cards,
        current: &[Value],
    ) -> Option<Vec<Value>> {
        let items: Vec<&str> = current
            .iter()
            .map(|item| item.as_str().unwrap_or_default())
            .collect();
        let count = items.len();
        let key = |i: usize| format!("{} {i}", self.key);
        let adding_id = egui::Id::unique(("adding", self.key));
        let mut adding = ui
            .data(|d| d.get_temp::<bool>(adding_id))
            .unwrap_or_default();
        let is_new = |value: &str, row: usize| {
            let mut others = items.iter().enumerate().filter(|(i, _)| *i != row);
            !value.is_empty() && !others.any(|(_, other)| by.same(other, value))
        };
        let mut new = None;
        ui.vertical(|ui| {
            // Long names wrap instead of pushing the Reset button out of a narrow window.
            ui.set_max_width((ui.available_width() - RESET_WIDTH).max(190.0));
            for (i, item) in items.iter().enumerate() {
                let key = key(i);
                let label = self.position_label(ui, "graphics-card-row-name", i);
                let field = Field {
                    key: &key,
                    label,
                    ..*self
                };
                let values = self.offered(by, &items, i);
                let shown = values.iter().find(|(value, _)| value == item);
                let shown = shown.map_or_else(|| (*item).to_owned(), |(_, name)| name.clone());
                if let Some(chosen) = field.suggest_from(ui, item, values) {
                    let chosen = chosen.trim();
                    let mut list = current.to_vec();
                    if chosen.is_empty() {
                        list.remove(i);
                    } else if is_new(chosen, i) {
                        list[i] = chosen.into();
                    }
                    new = Some(list);
                }
                if self.small_button(ui, "remove", "list-remove-name", &shown) {
                    let mut list = current.to_vec();
                    list.remove(i);
                    new = Some(list);
                }
            }
            if adding {
                let key = key(count);
                let label = self.position_label(ui, "graphics-card-row-name", count);
                let field = Field {
                    key: &key,
                    label,
                    ..*self
                };
                let mut values = self.offered(by, &items, count);
                values.insert(0, (String::new(), self.text.get("graphics-card-choose")));
                if let Some(chosen) = field.suggest_from(ui, "", values) {
                    let chosen = chosen.trim();
                    let mut list = current.to_vec();
                    if is_new(chosen, count) {
                        list.push(chosen.into());
                    }
                    new = Some(list);
                    adding = false;
                }
                if ui.small_button(self.text.get("cancel")).clicked() {
                    field.stop_typing(ui);
                    adding = false;
                }
            } else {
                let setting = self.text.setting(&self.opt.path).0;
                adding = self.small_button(ui, "add", "graphics-card-add-name", &setting);
            }
        });
        if new.is_some() {
            // Rows are told apart by their place, which may now belong to another card.
            for i in 0..=count {
                let key = key(i);
                Field { key: &key, ..*self }.stop_typing(ui);
            }
        }
        ui.data_mut(|d| d.insert_temp(adding_id, adding));
        new.filter(|new| new != current)
    }

    /// The cards one row can choose: its own and those that no other row names.
    fn offered(&self, by: Cards, items: &[&str], row: usize) -> Vec<(String, String)> {
        let cards = self.known.installed.cards.iter();
        cards
            .filter_map(|card| {
                let value = by.value(card)?;
                let mut others = items.iter().enumerate().filter(|(i, _)| *i != row);
                if others.any(|(_, other)| by.names(card, other)) {
                    return None;
                }
                // The card in use keeps its spelling, so that opening the menu changes nothing.
                let own = items.get(row).filter(|own| by.same(own, value));
                let id = card.address.as_deref().unwrap_or(value);
                let name = match &card.name {
                    Some(name) => self
                        .text
                        .with("graphics-card", &[("name", name), ("address", id)]),
                    None => self.text.with("graphics-card-unknown", &[("address", id)]),
                };
                Some((own.map_or(value, |own| own).to_owned(), name))
            })
            .collect()
    }
}
