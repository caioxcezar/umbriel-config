//! Groups of settings that open and close, on the pages that have them (UI-001).

use std::collections::BTreeSet;

use eframe::egui::collapsing_header::paint_default_icon;
use eframe::egui::{self, FontId, RichText, Sense, StrokeKind, TextStyle, vec2};

use umbriel_config_core::Value;

use crate::control;
use crate::text::Text;

use super::corners::{self, Corner};
use super::{App, animations, config_path, leave_field};

/// The setting that has a group of its own.
const DEVICES: &str = "input.device";

const PADDING: f32 = 8.0;
const ARROW: f32 = 12.0;

/// In the order on their page.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Group {
    /// "Mouse and keyboard".
    General,
    Devices,
    /// "Animations".
    Windows,
    Desktop,
    Curves,
    /// "Windows", the page of `appearance`.
    Blur,
    Shadows,
    TabBar,
    TitleBar,
    /// "Colors".
    BorderColors,
    TabBarColors,
    TitleBarColors,
    OverviewColors,
    /// "Arrangement".
    Scrolling,
    Splits,
    MainWindow,
    Stacking,
    Tabs,
    ReservedSpace,
    /// "Monitors". Shared by all monitors, so choosing another one opens and closes nothing.
    MonitorColor,
    MonitorSpeed,
    MonitorWorkspaces,
    MonitorEffects,
}

/// The groups that hold everything in one table of the configuration, also what a newer Umbriel adds
/// there.
const TABLES: [(&str, Group); 14] = [
    ("appearance.blur", Group::Blur),
    ("appearance.shadow", Group::Shadows),
    ("appearance.tab_bar", Group::TabBar),
    ("appearance.title_bar", Group::TitleBar),
    ("colors.border", Group::BorderColors),
    ("colors.tab_bar", Group::TabBarColors),
    ("colors.title_bar", Group::TitleBarColors),
    ("colors.overview", Group::OverviewColors),
    ("layout.scrolling", Group::Scrolling),
    ("layout.dwindle", Group::Splits),
    ("layout.master", Group::MainWindow),
    ("layout.stacking", Group::Stacking),
    ("layout.tabs", Group::Tabs),
    ("layout.struts", Group::ReservedSpace),
];

/// Before the name of a setting that each monitor has.
const PER_MONITOR: &str = "output.<name>.";

/// The groups of each monitor's settings. Others, also those of a newer Umbriel, are always visible.
const MONITOR: [(Group, &[&str]); 4] = [
    (
        Group::MonitorColor,
        &[
            "hdr",
            "sdr_white",
            "sdr_transfer",
            "sdr_gamut",
            "color_profile",
            "bit_depth",
        ],
    ),
    (Group::MonitorSpeed, &["vrr", "tearing", "direct_scanout"]),
    (
        Group::MonitorWorkspaces,
        &[
            "workspaces",
            "min_workspaces",
            "cyclic_workspaces",
            "workspace_axis",
            "layout.mode",
            "layout.scrolling.default_extent_fraction",
        ],
    ),
    (
        Group::MonitorEffects,
        &["screen_effect", "screen_cast_effect"],
    ),
];

/// The group of a setting that each monitor has.
fn of_monitor(path: &str) -> Option<Group> {
    let key = path.strip_prefix(PER_MONITOR)?;
    let found = MONITOR.iter().find(|(_, keys)| keys.contains(&key));
    found.map(|(group, _)| *group)
}

/// The group of a table, or of a setting at any depth inside it.
fn of_table(path: &str) -> Option<Group> {
    let holds = |table: &str| {
        let rest = path.strip_prefix(table);
        rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('.'))
    };
    let found = TABLES.iter().find(|(table, _)| holds(table));
    found.map(|(_, group)| *group)
}

/// Where a setting is on its page. What is in no group comes first and is always visible.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(super) struct Place {
    /// The section it belongs to, if that is on the page of another one.
    pub joined: Option<(usize, &'static str)>,
    pub group: Option<Group>,
    /// The animation it belongs to, by its place in the group and its key.
    pub animation: Option<(usize, &'static str)>,
    pub corner: Option<Corner>,
}

impl Place {
    /// Also places settings of a newer Umbriel.
    pub fn of(path: &str) -> Self {
        match path.split('.').next() {
            Some("input") if path == DEVICES => Group::Devices.into(),
            Some("input") => Group::General.into(),
            Some(animations::SECTION) => animations::place(path),
            Some("output") => of_monitor(path).map(Self::from).unwrap_or_default(),
            Some(corners::SECTION) => corners::place(path),
            _ => of_table(path).map(Self::from).unwrap_or_default(),
        }
    }
}

impl From<Group> for Place {
    fn from(group: Group) -> Self {
        Self {
            group: Some(group),
            ..Self::default()
        }
    }
}

/// Something that opens and closes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Fold {
    Group(Group),
    /// The settings of one animation, by its key.
    Animation(&'static str),
}

/// Kept until the app closes.
pub(super) struct State {
    open: BTreeSet<Fold>,
    /// Asked to close, but still shown until no edit is open.
    closing: BTreeSet<Fold>,
    /// Whether "Arrangement" was shown before, which opens a group the first time.
    arrangement_shown: bool,
}

impl Default for State {
    /// UNSPECIFIED (OQ-011, OQ-012, OQ-013, OQ-014): which groups are open at first. See also
    /// `App::open_arrangement`.
    fn default() -> Self {
        Self {
            open: [Group::General, Group::Windows].map(Fold::Group).into(),
            closing: BTreeSet::new(),
            arrangement_shown: false,
        }
    }
}

impl State {
    /// Whether to show what is inside.
    pub fn is_open(&self, fold: Fold) -> bool {
        self.open.contains(&fold)
    }

    /// Whether to tell people that it is open.
    pub fn looks_open(&self, fold: Fold) -> bool {
        self.is_open(fold) && !self.closing.contains(&fold)
    }

    pub fn set_open(&mut self, fold: Fold, open: bool) {
        self.closing.remove(&fold);
        if open {
            self.open.insert(fold);
        } else {
            self.open.remove(&fold);
        }
    }

    /// Opens everything, for tests that look at every setting.
    #[cfg(test)]
    pub fn open_all(&mut self) {
        use Group::{Curves, Desktop, Devices, General, Windows};
        let groups = [General, Devices, Windows, Desktop, Curves].map(Fold::Group);
        self.open.extend(groups);
        self.open
            .extend(TABLES.map(|(_, group)| Fold::Group(group)));
        self.open
            .extend(MONITOR.map(|(group, _)| Fold::Group(group)));
        for (_, names) in animations::ANIMATIONS {
            self.open.extend(names.iter().copied().map(Fold::Animation));
        }
    }
}

impl Group {
    /// Name and description.
    fn text(self, text: &Text) -> (String, String) {
        let (name, description) = match self {
            Group::Devices => return text.setting(DEVICES),
            Group::General => ("input-group-general", "input-group-general-help"),
            Group::Windows => ("animation-group-windows", "animation-group-windows-help"),
            Group::Desktop => ("animation-group-desktop", "animation-group-desktop-help"),
            Group::Curves => ("animation-group-curves", "animation-group-curves-help"),
            Group::Blur => ("appearance-group-blur", "appearance-group-blur-help"),
            Group::Shadows => ("appearance-group-shadows", "appearance-group-shadows-help"),
            Group::TabBar => ("appearance-group-tab-bar", "appearance-group-tab-bar-help"),
            Group::TitleBar => (
                "appearance-group-title-bar",
                "appearance-group-title-bar-help",
            ),
            Group::BorderColors => ("colors-group-borders", "colors-group-borders-help"),
            Group::TabBarColors => ("colors-group-tab-bar", "colors-group-tab-bar-help"),
            Group::TitleBarColors => ("colors-group-title-bar", "colors-group-title-bar-help"),
            Group::OverviewColors => ("colors-group-overview", "colors-group-overview-help"),
            Group::Scrolling => ("layout-group-scrolling", "layout-group-scrolling-help"),
            Group::Splits => ("layout-group-splits", "layout-group-splits-help"),
            Group::MainWindow => ("layout-group-main-window", "layout-group-main-window-help"),
            Group::Stacking => ("layout-group-stacking", "layout-group-stacking-help"),
            Group::Tabs => ("layout-group-tabs", "layout-group-tabs-help"),
            Group::ReservedSpace => (
                "layout-group-reserved-space",
                "layout-group-reserved-space-help",
            ),
            Group::MonitorColor => ("output-group-color", "output-group-color-help"),
            Group::MonitorSpeed => ("output-group-performance", "output-group-performance-help"),
            Group::MonitorWorkspaces => ("output-group-workspaces", "output-group-workspaces-help"),
            Group::MonitorEffects => ("output-group-effects", "output-group-effects-help"),
        };
        (text.get(name), text.get(description))
    }
}

impl App {
    /// Opens the group of the chosen arrangement when its page is shown for the first time. Later
    /// only people open and close groups, so choosing another arrangement does not.
    pub(super) fn open_arrangement(&mut self) {
        if self.section != "layout" || self.groups.arrangement_shown {
            return;
        }
        self.groups.arrangement_shown = true;
        let default = || control::default(self.schema.option("layout.mode")?);
        let mode = self.configured("layout.mode").cloned().or_else(default);
        // The settings of each arrangement are in the table with its name.
        let table = mode.as_ref().and_then(Value::as_str);
        let group = table.and_then(|mode| of_table(&format!("layout.{mode}")));
        if let Some(group) = group {
            self.groups.set_open(Fold::Group(group), true);
        }
    }

    /// Shows the heading of a section that is on the page of another one.
    pub(super) fn section_heading(&self, ui: &mut egui::Ui, section: &str) {
        let (name, description) = self.text.section(section);
        let name = RichText::new(name).heading();
        ui.add_space(PADDING);
        if self.schema.editable().any(|opt| opt.path == section) {
            // This heading is also the name of a setting.
            config_path::name(ui, name, section);
        } else {
            ui.label(name);
        }
        ui.label(description);
        ui.add_space(PADDING);
    }

    /// Shows the heading of a group. Returns whether to show its settings.
    pub(super) fn group_heading(&mut self, ui: &mut egui::Ui, group: Group) -> bool {
        let (name, description) = group.text(&self.text);
        let fold = Fold::Group(group);
        let mut response = heading(ui, &name, &description, self.groups.looks_open(fold));
        if group == Group::Devices {
            // This heading is also the name of a setting.
            ui.ctx().accesskit_node_builder(response.id, |node| {
                node.set_description(format!("{description}\n{DEVICES}"));
            });
            response = config_path::on_request(response, DEVICES);
        }
        self.fold_on_click(fold, &response);
        self.groups.is_open(fold)
    }

    /// Opens or closes when this button was clicked. An edit that is still open is finished first.
    pub(super) fn fold_on_click(&mut self, fold: Fold, button: &egui::Response) {
        if !button.clicked() {
            return;
        }
        if self.groups.looks_open(fold) {
            leave_field(button);
            self.groups.closing.insert(fold);
        } else {
            self.groups.set_open(fold, true);
        }
        button.ctx.request_repaint();
    }

    /// Runs after the settings, which tell whether an edit is still open.
    pub(super) fn close_folds(&mut self, ctx: &egui::Context) {
        if self.unfinished.get() || self.groups.closing.is_empty() {
            return;
        }
        for fold in std::mem::take(&mut self.groups.closing) {
            self.groups.set_open(fold, false);
        }
        ctx.request_repaint();
    }
}

fn heading(ui: &mut egui::Ui, name: &str, description: &str, open: bool) -> egui::Response {
    let width = ui.available_width();
    let indent = PADDING + ARROW + PADDING;
    let wrap = (width - indent - PADDING).max(40.0);
    let lay_out = |text: &str, font: FontId| {
        ui.painter()
            .layout(text.to_owned(), font, egui::Color32::PLACEHOLDER, wrap)
    };
    let title = lay_out(name, TextStyle::Heading.resolve(ui.style()));
    let detail = lay_out(description, TextStyle::Body.resolve(ui.style()));
    let height = title.size().y + detail.size().y + 2.0 * PADDING;

    let (rect, response) = ui.allocate_exact_size(vec2(width, height), Sense::click());
    response.widget_info(|| {
        egui::WidgetInfo::labeled(egui::accesskit::Role::Button, ui.is_enabled(), name)
    });
    ui.ctx().accesskit_node_builder(response.id, |node| {
        node.set_description(description);
        // A click takes effect in the next frame, which tells the new state.
        node.set_expanded(open);
    });

    if ui.is_rect_visible(rect) {
        let visuals = ui.style().interact(&response);
        ui.painter().rect(
            rect,
            visuals.corner_radius,
            visuals.weak_bg_fill,
            visuals.bg_stroke,
            StrokeKind::Inside,
        );
        let color = visuals.text_color();
        let at = rect.min + vec2(indent, PADDING);
        let below = at + vec2(0.0, title.size().y);
        let middle = egui::pos2(
            rect.left() + PADDING + ARROW / 2.0,
            at.y + title.size().y / 2.0,
        );
        ui.painter().galley(at, title, color);
        ui.painter()
            .galley(below, detail, color.gamma_multiply(0.75));
        let arrow = egui::Rect::from_center_size(middle, egui::Vec2::splat(ARROW));
        let arrow = response.clone().with_new_rect(arrow);
        paint_default_icon(ui, if open { 1.0 } else { 0.0 }, &arrow);
    }
    ui.add_space(4.0);
    response
}
