//! Picks and draws the control that fits an option's type.

use std::cell::{Cell, RefCell};
use std::collections::BTreeSet;
use std::ops::RangeInclusive;
use std::path::PathBuf;
use std::rc::Rc;

use eframe::egui;
use umbriel_config_core::action::Action;
use umbriel_config_core::curves::ActiveCurves;
use umbriel_config_core::effects::{self, BundledEffect};
use umbriel_config_core::installed::Installed;
use umbriel_config_core::merge::External;
use umbriel_config_core::monitors::{self, Mode, Monitor};
use umbriel_config_core::schema::Opt;
use umbriel_config_core::{Table, Value};

use crate::text::Text;

mod acceleration;
pub mod action;
mod color;
mod curve;
mod graphics;
mod installed;

pub use curve::{NewCurve, curve_name};
pub use graphics::Cards;
pub use installed::Keyboard;

/// The menu entry for typing. Not a value Umbriel could accept, so it cannot collide with one.
const CUSTOM: &str = "\n";

/// Menus with more values than this get a field to narrow them down.
const LONG_MENU: usize = 12;

/// Sizes whose documentation starts at 1, although the schema's lower limit is only -1.
const NEVER_ZERO: &[&str] = &[
    "appearance.title_bar.button_size",
    "appearance.title_bar.button_glyph_size",
    "appearance.title_bar.button_glyph_stroke",
    "window_rule[].title_bar_button_size",
    "window_rule[].title_bar_button_glyph_size",
    "window_rule[].title_bar_button_glyph_stroke",
];

/// Values that exist on this system or in this configuration, offered in menus.
#[derive(Default)]
pub struct Known {
    pub monitors: Vec<Monitor>,
    /// Active custom curves and springs (owned and external).
    pub curves: ActiveCurves,
    /// Set by the menu of a curve setting when the user wants to make a new one.
    pub new_curve: Cell<Option<NewCurve>>,
    /// Kind and name of each effect preset and pool.
    effects: Vec<(String, String)>,
    /// Those of them that are pools.
    pools: Vec<(String, String)>,
    workspaces: Vec<String>,
    scratchpads: Vec<String>,
    /// Sets of shortcuts that are only active at times.
    pub submaps: BTreeSet<String>,
    actions: Rc<Vec<Action>>,
    pub installed: Rc<Installed>,
}

impl Known {
    #[allow(clippy::too_many_arguments)]
    pub fn read(
        config: &Table,
        owned: &Table,
        saved: &Table,
        effect_includes: &[PathBuf],
        external: &[External],
        external_entries: &[(External, Table)],
        bundled_effects: &[BundledEffect],
        monitors: Vec<Monitor>,
        actions: Rc<Vec<Action>>,
        installed: Rc<Installed>,
    ) -> Self {
        let list = |section: &str| {
            let items = config.get(section).and_then(Value::as_array);
            let name = |item: &Value| Some(item.get("name")?.as_str()?.to_owned());
            items.into_iter().flatten().filter_map(name).collect()
        };
        let binds = config
            .get("keybinds")
            .and_then(Value::as_table)
            .into_iter()
            .flatten()
            .chain(
                owned
                    .get("keybinds")
                    .and_then(Value::as_table)
                    .into_iter()
                    .flatten(),
            );
        // A set exists through the shortcuts in it, written as `submap[name],chord`. The field
        // `submap` of a shortcut only switches to one.
        let submap = |(chord, _): (&String, _)| {
            let (name, _) = chord.strip_prefix("submap[")?.split_once(']')?;
            // Not a set one can switch to: this name leaves the current one.
            (!name.is_empty() && name != "reset").then(|| name.to_owned())
        };
        let pools = effects::active_pools(owned, saved, config);
        let mut seen_effects = BTreeSet::new();
        let mut all_effects = Vec::new();
        for (kind, name) in effects::active_presets(
            owned,
            saved,
            config,
            effect_includes,
            external,
            external_entries,
            bundled_effects,
        )
        .into_iter()
        .chain(pools.iter().cloned())
        .chain(
            bundled_effects
                .iter()
                .map(|b| (b.kind.clone(), b.name.clone())),
        ) {
            if seen_effects.insert(name.clone()) {
                all_effects.push((kind, name));
            }
        }
        Self {
            actions,
            installed,
            workspaces: list("workspace"),
            scratchpads: list("scratchpad"),
            submaps: binds.filter_map(submap).collect(),
            monitors,
            curves: ActiveCurves::read(owned, saved, config),
            new_curve: Cell::new(None),
            effects: all_effects,
            pools,
        }
    }

    /// Umbriel's names of the groups of actions, in its order.
    pub fn action_groups(&self) -> Vec<&str> {
        let mut groups: Vec<&str> = Vec::new();
        for action in self.actions.iter() {
            if !groups.contains(&action.group.as_str()) {
                groups.push(&action.group);
            }
        }
        groups
    }

    /// Preset names (excluding pools) of the given kind.
    pub fn presets_of_kind(&self, kind: &str) -> Vec<String> {
        self.effects
            .iter()
            .filter(|(k, name)| k == kind && !self.pools.iter().any(|(_, pool)| pool == name))
            .map(|(_, name)| name.clone())
            .collect()
    }
}

/// One setting on screen.
#[derive(Clone, Copy)]
pub struct Field<'a> {
    pub opt: &'a Opt,
    /// The setting's place in the configuration. Unlike `opt.path`, it names the monitor.
    pub key: &'a str,
    /// The widget holding the setting's name, for screen readers.
    pub label: egui::Id,
    pub text: &'a Text,
    pub known: &'a Known,
    pub monitor: Option<&'a Monitor>,
    /// Take edits as they are now, even if the user has not let go of the control.
    pub finish: bool,
    /// Set when an edit is still waiting to be finished.
    pub unfinished: &'a Cell<bool>,
    /// The name of the setting, where the accessible names of all its controls include it.
    pub full_name: Option<&'a str>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Kind {
    Checkbox,
    /// A number with limits. `auto` means -1 lets Umbriel decide.
    Slider {
        auto: bool,
        logarithmic: bool,
    },
    Number,
    Menu,
    BitDepth,
    Color,
    /// A curve graph preview beside a menu of built-in and custom curves.
    Curve,
    /// A menu of acceleration profiles, and a graph for one of the user's own.
    Acceleration,
    /// A menu of known values that also takes others.
    Suggest,
    /// A menu of installed fonts, and a size.
    Font,
    /// Menus of keyboard layouts or their variants. The value is a table with both settings.
    Keyboard(Keyboard),
    /// Menus of graphics cards.
    Cards(Cards),
    Text,
    /// What a shortcut or a screen corner does.
    Action,
    /// Several of a fixed set, in the user's order.
    Choices,
    /// Any number of texts.
    Texts,
    /// One text or a list of texts (such as regex match patterns).
    TextOrTexts,
    /// Either a whole number or a text (such as a workspace index or name).
    IntOrString,
    /// Any number of numbers with limits.
    Sliders,
    /// A fixed number of plain numbers.
    Numbers,
    Workspaces,
}

/// `None` for collections that need an editor of their own, and for what a newer Umbriel describes in
/// a way this app does not know.
pub fn kind(opt: &Opt) -> Option<Kind> {
    Some(match (opt.kind.as_str(), opt.format.as_deref()) {
        ("bool", _) => Kind::Checkbox,
        ("int", _) if opt.path.ends_with(".bit_depth") => Kind::BitDepth,
        ("int" | "float" | "float_or_table", _) => match (opt.min, opt.max) {
            (Some(min), Some(max)) => {
                // Rule overrides omit `default` because unset inherits the global value; a
                // `-1..=max` range with `max > 1` still uses `-1` for automatic (unlike
                // symmetric `-1..=1` ranges such as pointer sensitivity).
                let auto = min == -1.0
                    && max > 0.0
                    && (opt.default.as_ref().and_then(|d| d.as_f64()) == Some(-1.0)
                        || (opt.default.is_none() && max > 1.0));
                let logarithmic = max - min >= 999.0;
                if logarithmic && min < 0.0 {
                    Kind::Number
                } else {
                    Kind::Slider { auto, logarithmic }
                }
            }
            _ => Kind::Number,
        },
        ("enum", _) if !opt.values.is_empty() => Kind::Menu,
        ("color", _) => Kind::Color,
        ("string", Some("curve")) => Kind::Curve,
        ("string", Some("accel_profile")) => Kind::Acceleration,
        ("string", Some("effect" | "output_mode" | "path")) => Kind::Suggest,
        ("string", _) if names_monitor(opt) => Kind::Suggest,
        ("string", _) if names_font(opt) => Kind::Font,
        ("string", _) if opt.path == POINTER_THEME => Kind::Suggest,
        ("string", None) if let Some(part) = Keyboard::of(&opt.path) => Kind::Keyboard(part),
        ("string", Some("action")) => Kind::Action,
        ("string", _) => Kind::Text,
        ("string_array" | "enum_or_array", _) if !opt.values.is_empty() => Kind::Choices,
        ("string_array", _) if let Some(by) = Cards::of(&opt.path) => Kind::Cards(by),
        ("string_array", _) => Kind::Texts,
        ("string_or_string_array", _) => Kind::TextOrTexts,
        ("int_or_string", _) => Kind::IntOrString,
        ("float_array", _) if opt.min.is_some() && opt.max.is_some() => Kind::Sliders,
        ("float_array", _) if opt.path.ends_with(".calibration_matrix") => Kind::Numbers,
        ("int_or_string_array", _) if opt.path.ends_with(".workspaces") => Kind::Workspaces,
        _ => return None,
    })
}

/// The schema only says that these are texts.
const POINTER_THEME: &str = "input.cursor.theme";

fn names_font(opt: &Opt) -> bool {
    opt.path.ends_with(".font") || opt.path.ends_with("_font")
}

fn names_monitor(opt: &Opt) -> bool {
    opt.path.ends_with(".map_to_output")
        || opt.path.ends_with(".xwayland_primary_output")
        || opt.path.ends_with(".default_output")
        || opt.path.ends_with(".home_output")
        || opt.path == "workspace[].output"
}

/// A sensible value to start from when a setting has none.
pub fn initial(opt: &Opt) -> Value {
    if let Some(value) = default(opt) {
        return value;
    }
    if matches!(kind(opt), Some(Kind::Slider { auto: true, .. })) {
        return if opt.kind.starts_with("float") {
            Value::Float(-1.0)
        } else {
            Value::Integer(-1)
        };
    }
    let near = |n: f64| n.clamp(opt.min.unwrap_or(f64::MIN), opt.max.unwrap_or(f64::MAX));
    match opt.kind.as_str() {
        "bool" => Value::Boolean(false),
        "int" if opt.path.starts_with("workspace[].") || opt.path.starts_with("scratchpad[].") => {
            let start = if opt.min.is_some_and(|min| min >= 1.0) {
                opt.min.unwrap_or(1.0)
            } else {
                0.0
            };
            Value::Integer(near(start) as i64)
        }
        // Other whole numbers without a default fall back to 250 clamped to their range.
        "int" => Value::Integer(near(250.0) as i64),
        // The others are factors and parts of the screen, where 1 changes nothing.
        "float" | "float_or_table" => Value::Float(near(1.0)),
        "enum" => Value::String(opt.values.first().cloned().unwrap_or_default()),
        "color" => Value::String("#FFFFFFFF".into()),
        "float_array" if opt.min.is_some() => {
            vec![Value::Float(near(0.5)), Value::Float(near(1.0))].into()
        }
        "float_array" => [1.0, 0.0, 0.0, 0.0, 1.0, 0.0]
            .map(Value::Float)
            .to_vec()
            .into(),
        "string_array" | "enum_or_array" => Value::Array(Vec::new()),
        "int_or_string" => Value::Integer(1),
        _ => Value::String(match opt.format.as_deref() {
            Some("curve") => "easeout".into(),
            Some("action") => "overview-open".into(),
            _ => opt.values.first().cloned().unwrap_or_default(),
        }),
    }
}

/// The schema's default, if the control for this type could show it.
pub fn default(opt: &Opt) -> Option<Value> {
    fn convert(value: &serde_json::Value, float: bool) -> Option<Value> {
        Some(match value {
            serde_json::Value::Bool(on) => Value::Boolean(*on),
            serde_json::Value::Number(n) if float => Value::Float(n.as_f64()?),
            serde_json::Value::Number(n) => Value::Integer(n.as_i64()?),
            serde_json::Value::String(s) => Value::String(s.clone()),
            serde_json::Value::Array(items) => Value::Array(
                items
                    .iter()
                    .map(|v| convert(v, float))
                    .collect::<Option<_>>()?,
            ),
            _ => return None,
        })
    }
    let value = convert(opt.default.as_ref()?, opt.kind.starts_with("float"))?;
    let fits = match opt.kind.as_str() {
        "bool" => value.is_bool(),
        "int" => value.is_integer(),
        "float" => value.is_float(),
        "string" | "enum" | "color" => value.is_str(),
        "string_array" | "float_array" | "int_array" => value.is_array(),
        _ => true,
    };
    fits.then_some(value)
}

/// How wide the name of a setting may be. Leaves room for its control.
pub(crate) fn name_width(ui: &egui::Ui, button: &str) -> f32 {
    ui.available_width() - control_width(ui, button)
}

/// Room for the widest control and the button after it, whose text is longer in some languages.
pub(crate) fn control_width(ui: &egui::Ui, button: &str) -> f32 {
    const CONTROL: f32 = 316.0;
    let font = egui::TextStyle::Button.resolve(ui.style());
    let text = ui
        .painter()
        .layout_no_wrap(button.to_owned(), font, egui::Color32::PLACEHOLDER);
    CONTROL + text.size().x + 2.0 * ui.spacing().button_padding.x
}

impl Field<'_> {
    /// Adds the name of the setting to the accessible name of one of its controls, where needed.
    pub fn name_in_full(&self, response: &egui::Response, control: &str) {
        let Some(setting) = self.full_name else {
            return;
        };
        let variables = [("setting", setting), ("control", control)];
        let name = self.text.with("control-name", &variables);
        response
            .ctx
            .accesskit_node_builder(response.id, |node| node.set_label(name));
    }

    /// Shows the control. Returns the new value once the user finishes changing it, so that
    /// dragging or typing does not send every intermediate value.
    pub fn show(&self, ui: &mut egui::Ui, current: &Value) -> Option<Value> {
        let opt = self.opt;
        match kind(opt)? {
            Kind::Checkbox => {
                let mut on = current.as_bool()?;
                let response = ui.checkbox(&mut on, "").labelled_by(self.label);
                response.changed().then_some(Value::Boolean(on))
            }
            Kind::Slider { auto, logarithmic } => {
                let Some(number) = monitors::number(current) else {
                    ui.weak(self.text.get("set-separately"));
                    return None;
                };
                self.slider(ui, number, auto, logarithmic)
            }
            Kind::Number => {
                let number = monitors::number(current)?;
                self.draft(ui, "", number, |ui, n| self.number_box(ui, n))
                    .map(|n| self.number(n))
            }
            Kind::Menu => {
                let values: Vec<_> = opt
                    .values
                    .iter()
                    .map(|v| (v.clone(), self.choice(v)))
                    .collect();
                self.menu(ui, current.as_str()?, &values).map(Value::String)
            }
            Kind::BitDepth => {
                let values = ["8", "10"].map(|bits| (bits.to_owned(), bits.to_owned()));
                let chosen = self.menu(ui, &current.as_integer()?.to_string(), &values)?;
                chosen.parse().ok().map(Value::Integer)
            }
            Kind::Color => self.color(ui, current.as_str()?).map(Value::String),
            Kind::Curve => self.curve(ui, current.as_str()?).map(Value::String),
            Kind::Acceleration => self.acceleration(ui, current.as_str()?).map(Value::String),
            Kind::Suggest => self.suggest(ui, current.as_str()?).map(Value::String),
            Kind::Font => self.font(ui, current.as_str()?).map(Value::String),
            Kind::Keyboard(part) => self.keyboard(ui, part, current),
            Kind::Cards(by) => self.cards(ui, by, current.as_array()?).map(Value::Array),
            Kind::Action => self.action(ui, current.as_str()?).map(Value::String),
            Kind::Text => self.line(ui, "", current.as_str()?).map(Value::String),
            Kind::Choices => self.choices(ui, current),
            Kind::Texts => self.texts(ui, current.as_array()?).map(Value::Array),
            Kind::TextOrTexts => self.text_or_texts(ui, current),
            Kind::IntOrString => self.int_or_string(ui, current),
            Kind::Sliders => self.sliders(ui, current.as_array()?).map(Value::Array),
            Kind::Numbers => {
                let mut items = current.as_array()?.clone();
                let mut changed = false;
                ui.horizontal_wrapped(|ui| {
                    for (i, item) in items.iter_mut().enumerate() {
                        let number = monitors::number(item).unwrap_or_default();
                        let edit = self.draft(ui, &i.to_string(), number, |ui, n| {
                            number_box(ui, n, f64::MIN..=f64::MAX, |number| {
                                number.speed(0.01).max_decimals(4)
                            })
                        });
                        if let Some(new) = edit {
                            *item = Value::Float(new);
                            changed = true;
                        }
                    }
                });
                changed.then_some(Value::Array(items))
            }
            Kind::Workspaces => self.workspaces(ui, current),
        }
    }

    fn choice(&self, value: &str) -> String {
        self.text.choice(&self.opt.path, value)
    }

    fn whole(&self) -> bool {
        self.opt.kind.starts_with("int")
    }

    fn number(&self, n: f64) -> Value {
        if self.whole() {
            Value::Integer(n.round() as i64)
        } else {
            // Sliders land on long fractions that nobody chose.
            Value::Float((n * 1000.0).round() / 1000.0)
        }
    }

    fn number_box(&self, ui: &mut egui::Ui, n: &mut f64) -> egui::Response {
        let range = self.opt.min.unwrap_or(f64::MIN)..=self.opt.max.unwrap_or(f64::MAX);
        let (speed, decimals) = if self.whole() { (1.0, 0) } else { (0.01, 3) };
        number_box(ui, n, range, |number| {
            number.speed(speed).max_decimals(decimals)
        })
    }

    fn slider(
        &self,
        ui: &mut egui::Ui,
        current: f64,
        auto: bool,
        logarithmic: bool,
    ) -> Option<Value> {
        let max = self.opt.max?;
        let min = match (auto, NEVER_ZERO.contains(&self.opt.path.as_str())) {
            (true, true) => max.min(1.0),
            (true, false) => 0.0,
            _ => self.opt.min?,
        };
        if auto {
            let mut on = current < 0.0;
            if ui.checkbox(&mut on, self.text.get("automatic")).changed() {
                return Some(self.number(if on { -1.0 } else { 8.0_f64.clamp(min, max) }));
            }
            if on {
                return None;
            }
        }
        self.bar(ui, "", current, min, max, logarithmic)
            .map(|n| self.number(n))
    }

    /// A slider with a box for typing an exact number.
    fn bar(
        &self,
        ui: &mut egui::Ui,
        part: &str,
        current: f64,
        min: f64,
        max: f64,
        logarithmic: bool,
    ) -> Option<f64> {
        let whole = self.whole();
        let add = |ui: &mut egui::Ui, n: &mut f64| {
            let mut slider = egui::Slider::new(n, min..=max)
                .logarithmic(logarithmic)
                .clamping(egui::SliderClamping::Edits)
                .show_value(false)
                .trailing_fill(true);
            if whole {
                slider = slider.step_by(1.0);
            }
            ui.add(slider)
        };
        let dragged = self.draft(ui, &format!("{part} bar"), current, add);
        let typed = self.draft(ui, &format!("{part} box"), current, |ui, n| {
            self.number_box(ui, n)
        });
        dragged.or(typed)
    }

    pub(crate) fn menu(
        &self,
        ui: &mut egui::Ui,
        current: &str,
        values: &[(String, String)],
    ) -> Option<String> {
        let shown = values.iter().find(|(value, _)| value == current);
        let shown = shown.map_or_else(|| current.to_owned(), |(_, name)| name.clone());
        if values.len() > LONG_MENU && self.names_installed() {
            return self.long_menu(ui, current, shown, values);
        }
        let mut chosen = current.to_owned();
        // The end of a card's name tells equal cards apart, so it must not be cut off.
        let wrap = if matches!(kind(self.opt), Some(Kind::Cards(_))) {
            egui::TextWrapMode::Wrap
        } else {
            egui::TextWrapMode::Truncate
        };
        egui::ComboBox::from_id_salt(self.key)
            .selected_text(shown)
            .width(190.0)
            .wrap_mode(wrap)
            .show_ui(ui, |ui| {
                for (value, name) in values {
                    ui.selectable_value(&mut chosen, value.clone(), name);
                }
            })
            .response
            .labelled_by(self.label);
        (chosen != current).then_some(chosen)
    }

    fn names_installed(&self) -> bool {
        matches!(kind(self.opt), Some(Kind::Font | Kind::Keyboard(_)))
            || self.opt.path == POINTER_THEME
    }

    /// A menu with a field that narrows down its many values.
    fn long_menu(
        &self,
        ui: &mut egui::Ui,
        current: &str,
        shown: String,
        values: &[(String, String)],
    ) -> Option<String> {
        let id = egui::Id::unique(("filter", self.key));
        let menu = egui::ComboBox::from_id_salt(self.key)
            .selected_text(shown)
            .width(190.0)
            .height(360.0)
            .truncate()
            .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            .show_ui(ui, |ui| {
                ui.set_width(320.0);
                ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Wrap);
                let query = ui.data(|d| d.get_temp::<String>(id));
                let opened = query.is_none();
                let mut query = query.unwrap_or_default();
                let label = self.text.get("menu-filter");
                let filter = ui.add(
                    egui::TextEdit::singleline(&mut query)
                        .hint_text(label.clone())
                        .desired_width(f32::INFINITY),
                );
                ui.ctx()
                    .accesskit_node_builder(filter.id, |node| node.set_label(label));
                if opened {
                    filter.request_focus();
                }
                let needle = query.to_lowercase();
                let words: Vec<&str> = needle.split_whitespace().collect();
                let mut chosen = None;
                egui::ScrollArea::vertical()
                    .max_height(280.0)
                    .auto_shrink([false, true])
                    .show(ui, |ui| {
                        for (value, name) in values {
                            let text = format!("{name} {value}").to_lowercase();
                            // Typing another value is the way out when nothing fits.
                            if value != CUSTOM && !words.iter().all(|word| text.contains(word)) {
                                continue;
                            }
                            let item = ui.selectable_label(value == current, name);
                            if opened && value == current {
                                item.scroll_to_me(Some(egui::Align::Center));
                            }
                            if item.clicked() {
                                chosen = Some(value.clone());
                            }
                        }
                    });
                ui.data_mut(|d| d.insert_temp(id, query));
                if chosen.is_some() {
                    ui.close();
                }
                chosen
            });
        menu.response.labelled_by(self.label);
        if menu.inner.is_none() {
            ui.data_mut(|d| d.remove::<String>(id));
        }
        menu.inner.flatten().filter(|chosen| chosen != current)
    }

    pub(crate) fn line(&self, ui: &mut egui::Ui, part: &str, current: &str) -> Option<String> {
        self.draft(ui, part, current.to_owned(), |ui, line| {
            ui.add(egui::TextEdit::singleline(line).desired_width(210.0))
        })
    }

    fn suggestions(&self) -> Vec<(String, String)> {
        let worded = |v: &str| (v.to_owned(), self.choice(v));
        let raw = |v: &String| (v.clone(), v.clone());
        let none = || (String::new(), self.text.get("none"));
        match self.opt.format.as_deref() {
            Some("effect") => {
                let is_overlay = self.opt.path == "effects.preset.<name>.overlay";
                let wanted = match self.opt.path.rsplit('.').next() {
                    _ if self.opt.path.starts_with("animation.") => "animation",
                    Some("screen" | "screen_cast" | "screen_effect" | "screen_cast_effect") => {
                        "screen"
                    }
                    Some("backdrop_effect") => "backdrop",
                    Some("border_effect") => "border",
                    Some("window_effect" | "overlay") => "window",
                    Some(kind) => kind,
                    None => "",
                };
                let effects = self.known.effects.iter().filter(|(kind, name)| {
                    kind == wanted
                        && (!is_overlay || !self.known.pools.iter().any(|(_, pool)| pool == name))
                });
                let first = if self.monitor.is_some() {
                    worded("off")
                } else {
                    none()
                };
                [first]
                    .into_iter()
                    .chain(effects.map(|(_, name)| raw(name)))
                    .collect()
            }
            Some("output_mode") => {
                let mut modes = self.monitor.map_or_else(Vec::new, |m| m.modes.clone());
                modes.sort_by_key(|m| {
                    std::cmp::Reverse((m.width * m.height, m.width, m.refresh_mhz))
                });
                modes.dedup_by_key(|m| (m.width, m.height, m.refresh_mhz));
                ["highest_resolution", "highest_refresh"]
                    .into_iter()
                    .map(worded)
                    .chain(
                        modes
                            .iter()
                            .map(|m| (m.to_string(), mode_name(self.text, m))),
                    )
                    .collect()
            }
            _ if self.opt.path == POINTER_THEME => {
                [(String::new(), self.text.get("system-default"))]
                    .into_iter()
                    .chain(self.known.installed.pointer_themes.iter().cloned())
                    .collect()
            }
            _ if names_monitor(self.opt) => [none()].into_iter().chain(self.monitors()).collect(),
            _ => self.opt.values.iter().map(|v| worded(v)).collect(),
        }
    }

    fn monitors(&self) -> Vec<(String, String)> {
        let monitors = self.known.monitors.iter();
        monitors
            .map(|m| (m.name.clone(), monitor_name(m)))
            .collect()
    }

    fn suggest(&self, ui: &mut egui::Ui, current: &str) -> Option<String> {
        let mut values = self.suggestions();
        let known = values.iter().any(|(value, _)| value == current);
        if !known {
            let mode = (self.opt.format.as_deref() == Some("output_mode"))
                .then(|| Mode::parse(current))
                .flatten();
            let name = mode.map_or_else(|| current.to_owned(), |m| mode_name(self.text, &m));
            values.push((current.to_owned(), name));
        }
        self.suggest_from(ui, current, values)
    }

    /// A menu of these values that also takes others.
    pub(crate) fn suggest_from(
        &self,
        ui: &mut egui::Ui,
        current: &str,
        mut values: Vec<(String, String)>,
    ) -> Option<String> {
        if !values.iter().any(|(value, _)| value == current) {
            values.push((current.to_owned(), current.to_owned()));
        }
        values.push((CUSTOM.into(), self.text.get("custom")));

        let id = typing_id(self.key);
        let mut typing = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
        let mut result = None;
        let mut add = |ui: &mut egui::Ui| {
            let shown = if typing { CUSTOM } else { current };
            if let Some(chosen) = self.menu(ui, shown, &values) {
                typing = chosen == CUSTOM;
                result = (!typing).then_some(chosen);
            }
            if typing && let Some(typed) = self.line(ui, "custom", current) {
                typing = false;
                result = Some(typed);
            }
        };
        if ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default() {
            ui.vertical(add);
        } else {
            // Without a second line, stay level with the Reset button.
            add(ui);
        }
        ui.data_mut(|d| d.insert_temp(id, typing));
        result
    }

    fn choices(&self, ui: &mut egui::Ui, current: &Value) -> Option<Value> {
        // One value may be written without a list.
        let chosen: Vec<String> = match current {
            Value::String(one) => vec![one.clone()],
            other => other
                .as_array()?
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
        };
        let ordered = self.opt.kind == "string_array";
        let new = self.pick_several(ui, &chosen, &self.opt.values, ordered);
        (new != chosen).then(|| new.into())
    }

    fn pick_several(
        &self,
        ui: &mut egui::Ui,
        chosen: &[String],
        values: &[String],
        ordered: bool,
    ) -> Vec<String> {
        let mut new = chosen.to_vec();
        ui.vertical(|ui| {
            let rest = values.iter().filter(|v| !chosen.contains(v));
            for value in chosen.iter().chain(rest) {
                ui.horizontal(|ui| {
                    let place = chosen.iter().position(|v| v == value);
                    let mut on = place.is_some();
                    let name = self.choice(value);
                    let choice = ui.checkbox(&mut on, &name);
                    self.name_in_full(&choice, &name);
                    if choice.changed() {
                        if on {
                            new.push(value.clone());
                        } else {
                            new.retain(|v| v != value);
                        }
                    }
                    if let Some(place) = place.filter(|place| ordered && *place > 0) {
                        let name = self.text.get("move-earlier");
                        let earlier = ui.small_button(&name);
                        self.name_in_full(&earlier, &name);
                        if earlier.clicked() {
                            new.swap(place, place - 1);
                        }
                    }
                });
            }
        });
        new
    }

    fn texts(&self, ui: &mut egui::Ui, current: &[Value]) -> Option<Vec<Value>> {
        let mut new = current.to_vec();
        // An empty text is not worth saving, so a new row lives here until it is filled in.
        let id = egui::Id::unique(("adding", self.key));
        let mut adding = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
        ui.vertical(|ui| {
            for (i, item) in current.iter().enumerate() {
                ui.horizontal(|ui| {
                    if let Some(text) =
                        self.line(ui, &i.to_string(), item.as_str().unwrap_or_default())
                    {
                        new[i] = text.into();
                    }
                    if ui.small_button(self.text.get("remove")).clicked() {
                        new.remove(i);
                    }
                });
            }
            if adding {
                if let Some(text) = self.line(ui, "new", "") {
                    new.push(text.into());
                    adding = false;
                }
            } else if ui.small_button(self.text.get("add")).clicked() {
                adding = true;
            }
        });
        ui.data_mut(|d| d.insert_temp(id, adding));
        new.retain(|item| item.as_str() != Some(""));
        (new != current).then_some(new)
    }

    fn text_or_texts(&self, ui: &mut egui::Ui, current: &Value) -> Option<Value> {
        let items: Vec<String> = match current {
            Value::String(one) => vec![one.clone()],
            Value::Array(list) => list
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect(),
            _ => return None,
        };
        let mut new = items.clone();
        let id = egui::Id::unique(("adding", self.key));
        let mut adding = ui.data(|d| d.get_temp::<bool>(id)).unwrap_or_default();
        ui.vertical(|ui| {
            if new.is_empty() {
                if let Some(text) = self.line(ui, "0", "") {
                    new.push(text);
                }
            } else {
                for (i, item) in items.iter().enumerate() {
                    ui.horizontal(|ui| {
                        if let Some(text) = self.line(ui, &i.to_string(), item) {
                            new[i] = text;
                        }
                        if items.len() > 1 && ui.small_button(self.text.get("remove")).clicked() {
                            new.remove(i);
                        }
                    });
                }
            }
            if adding {
                if let Some(text) = self.line(ui, "new", "") {
                    if !text.is_empty() {
                        new.push(text);
                    }
                    adding = false;
                }
            } else if ui.small_button(self.text.get("add")).clicked() {
                adding = true;
            }
        });
        ui.data_mut(|d| d.insert_temp(id, adding));
        if new == items {
            return None;
        }
        // Drop extra empty entries, but allow a single empty string while editing.
        if new.len() > 1 {
            new.retain(|item| !item.is_empty());
        }
        Some(match new.len() {
            0 => Value::String(String::new()),
            1 => Value::String(new.remove(0)),
            _ => Value::Array(new.into_iter().map(Value::String).collect()),
        })
    }

    fn int_or_string(&self, ui: &mut egui::Ui, current: &Value) -> Option<Value> {
        let shown = match current {
            Value::Integer(n) => n.to_string(),
            Value::String(s) => s.clone(),
            _ => return None,
        };
        let typed = self.line(ui, "", &shown)?;
        let trimmed = typed.trim();
        Some(match trimmed.parse::<i64>() {
            Ok(n) => Value::Integer(n),
            Err(_) => Value::String(typed),
        })
    }

    fn sliders(&self, ui: &mut egui::Ui, current: &[Value]) -> Option<Vec<Value>> {
        let (min, max) = (self.opt.min?, self.opt.max?);
        let mut new = current.to_vec();
        ui.vertical(|ui| {
            for (i, item) in current.iter().enumerate() {
                ui.horizontal(|ui| {
                    let number = monitors::number(item).unwrap_or(min);
                    if let Some(number) = self.bar(ui, &i.to_string(), number, min, max, false) {
                        new[i] = self.number(number);
                    }
                    // The last one stays, because an empty list means nothing here.
                    if current.len() > 1 && ui.small_button(self.text.get("remove")).clicked() {
                        new.remove(i);
                    }
                });
            }
            if ui.small_button(self.text.get("add")).clicked() {
                new.push(self.number(1.0_f64.clamp(min, max)));
            }
        });
        (new != current).then_some(new)
    }

    /// Automatic, only named ones, a fixed number, or a list of names.
    fn workspaces(&self, ui: &mut egui::Ui, current: &Value) -> Option<Value> {
        let now = match current {
            Value::Integer(_) => "fixed",
            Value::Array(_) => "named",
            other => other.as_str()?,
        };
        let values: Vec<_> = ["dynamic", "global", "fixed", "named"]
            .map(|v| (v.to_owned(), self.choice(v)))
            .to_vec();
        let mut result = None;
        ui.vertical(|ui| {
            result = self
                .menu(ui, now, &values)
                .map(|chosen| match chosen.as_str() {
                    "fixed" => Value::Integer(4),
                    "named" => Value::Array(vec!["1".into()]),
                    other => other.into(),
                });
            let inner = match current {
                Value::Integer(n) => {
                    let (min, max) = (self.opt.min.unwrap_or(1.0), self.opt.max.unwrap_or(64.0));
                    ui.horizontal(|ui| self.bar(ui, "", *n as f64, min, max, false))
                        .inner
                        .map(|n| self.number(n))
                }
                Value::Array(names) => self.texts(ui, names).map(Value::Array),
                _ => None,
            };
            result = result.take().or(inner);
        });
        result
    }

    /// Discards any unfinished edit stored in egui's memory for `(key, part)`.
    pub(crate) fn clear_draft<T: Send + Sync + 'static>(ui: &mut egui::Ui, key: &str, part: &str) {
        let id = egui::Id::unique(("draft", key, part));
        ui.data_mut(|d| d.remove::<T>(id));
    }

    /// Keeps an unfinished edit in egui's memory until the user lets go of the control. `part`
    /// tells the controls of one setting apart.
    pub fn draft<T: Clone + PartialEq + Send + Sync + 'static>(
        &self,
        ui: &mut egui::Ui,
        part: &str,
        current: T,
        add: impl FnOnce(&mut egui::Ui, &mut T) -> egui::Response,
    ) -> Option<T> {
        self.hold(ui, part, current, |ui, value| {
            let response = add(ui, value).labelled_by(self.label);
            response.has_focus() || response.dragged()
        })
    }

    /// Like `draft`, for several controls that edit one value. `add` tells whether the user is
    /// still busy with any of them.
    fn hold<T: Clone + PartialEq + Send + Sync + 'static>(
        &self,
        ui: &mut egui::Ui,
        part: &str,
        current: T,
        add: impl FnOnce(&mut egui::Ui, &mut T) -> bool,
    ) -> Option<T> {
        let id = egui::Id::unique(("draft", self.key, part));
        let mut value = ui
            .data(|d| d.get_temp::<T>(id))
            .unwrap_or_else(|| current.clone());
        let busy = add(ui, &mut value);
        let held = ui.input(|i| i.pointer.any_down()) && value != current;
        if !self.finish && (busy || held) {
            if value != current {
                self.unfinished.set(true);
            }
            ui.data_mut(|d| d.insert_temp(id, value));
            return None;
        }
        ui.data_mut(|d| d.remove::<T>(id));
        (value != current).then_some(value)
    }
}

/// A box for an exact number, in which only an edit changes the number. egui's own reads its text
/// again when the focus leaves it, which would round the number and pull it inside the limits.
pub(crate) fn number_box<N: egui::emath::Numeric>(
    ui: &mut egui::Ui,
    n: &mut N,
    range: RangeInclusive<f64>,
    style: impl for<'a> FnOnce(egui::DragValue<'a>) -> egui::DragValue<'a>,
) -> egui::Response {
    let before = *n;
    let (min, max) = (*range.start(), *range.end());
    let formatter = ui.style().number_formatter.clone();
    let shown = RefCell::new(String::new());
    let number = egui::DragValue::new(n)
        .range(range)
        .clamp_existing_to_range(false)
        .custom_formatter(|value, decimals| {
            let text = formatter.format(value, decimals);
            shown.replace(text.clone());
            text
        })
        // Without a result, the number stays as it is.
        .custom_parser(|text| {
            if *shown.borrow() == text {
                return None;
            }
            let text: String = text.chars().filter(|c| !c.is_whitespace()).collect();
            text.replace('−', "-").parse().ok()
        });
    let response = ui.add(style(number));
    // The arrow keys and screen readers can step over the limits.
    if *n != before {
        *n = N::from_f64(n.to_f64().max(min.min(max)).min(max.max(min)));
    }
    response
}

/// Remembers that the user chose "Custom…" for this setting and is typing.
fn typing_id(key: &str) -> egui::Id {
    egui::Id::unique(("custom", key))
}

pub fn mode_name(text: &Text, mode: &Mode) -> String {
    let (width, height) = (mode.width.to_string(), mode.height.to_string());
    if mode.refresh_mhz == 0 {
        return text.with("mode-size", &[("width", &width), ("height", &height)]);
    }
    let rate = ((mode.refresh() * 100.0).round() / 100.0).to_string();
    text.with(
        "mode-rate",
        &[("width", &width), ("height", &height), ("rate", &rate)],
    )
}

pub fn monitor_name(monitor: &Monitor) -> String {
    let product = format!("{} {}", monitor.make, monitor.model);
    match product.trim() {
        "" => monitor.name.clone(),
        product => format!("{product} ({})", monitor.name),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn int_opt(path: &str, min: Option<f64>, max: Option<f64>) -> Opt {
        Opt {
            path: path.into(),
            kind: "int".into(),
            format: None,
            min,
            max,
            values: Vec::new(),
            default: None,
        }
    }

    #[test]
    fn list05_initial_preserves_window_rule_and_input_device_int_defaults() {
        // Window rules keep their 250 (clamped to range) starting values.
        assert_eq!(
            initial(&int_opt(
                "window_rule[].default_floating_size_px.width",
                Some(1.0),
                Some(100000.0),
            )),
            Value::Integer(250)
        );
        assert_eq!(
            initial(&int_opt(
                "window_rule[].default_floating_size_px.height",
                Some(1.0),
                Some(100000.0),
            )),
            Value::Integer(250)
        );
        assert_eq!(
            initial(&int_opt(
                "window_rule[].default_scrolling_extent_px",
                Some(1.0),
                Some(100000.0),
            )),
            Value::Integer(250)
        );
        assert_eq!(
            initial(&int_opt(
                "window_rule[].title_bar_height",
                Some(16.0),
                Some(128.0),
            )),
            Value::Integer(128)
        );

        // Input device repeat settings keep their 250 starting values.
        assert_eq!(
            initial(&int_opt(
                "input.device[].repeat_rate",
                Some(0.0),
                Some(1000.0),
            )),
            Value::Integer(250)
        );
        assert_eq!(
            initial(&int_opt(
                "input.device[].repeat_delay",
                Some(0.0),
                Some(10000.0),
            )),
            Value::Integer(250)
        );

        // Workspace whole numbers without defaults start at their minimum (when >= 1) or 0.
        assert_eq!(
            initial(&int_opt("workspace[].index", Some(1.0), Some(64.0))),
            Value::Integer(1)
        );
        assert_eq!(
            initial(&int_opt(
                "workspace[].order",
                Some(-100000.0),
                Some(100000.0)
            )),
            Value::Integer(0)
        );
    }
}
