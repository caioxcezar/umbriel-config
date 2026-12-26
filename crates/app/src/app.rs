use std::cell::Cell;
use std::collections::{BTreeSet, HashMap};
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::time::Duration;

use eframe::egui::{self, RichText};
use umbriel_config_core::action::Action;
use umbriel_config_core::app_settings::AppSettings;
use umbriel_config_core::curves as core_curves;
use umbriel_config_core::effects::{self as core_effects, BundledEffect};
use umbriel_config_core::global_shortcuts::ReportedApp;
use umbriel_config_core::graphics;
use umbriel_config_core::input_devices::{self, InputDevice};
use umbriel_config_core::installed::Installed;
use umbriel_config_core::keyboards::Layouts;
use umbriel_config_core::layers::OpenLayer;
use umbriel_config_core::layout;
use umbriel_config_core::merge::{self, External, Loaded};
use umbriel_config_core::monitors::{Monitor, number, position};
use umbriel_config_core::restart;
use umbriel_config_core::schema::{Opt, Schema, TESTED_VERSIONS};
use umbriel_config_core::store::{Backup, Plan, Status, Store};
use umbriel_config_core::umbriel::Umbriel;
use umbriel_config_core::windows::OpenWindow;
use umbriel_config_core::{Error, Table, Value, value};

use crate::arrange;
use crate::control::{self, Field, Keyboard, Kind, Known};
use crate::sidebar;
use crate::text::Text;
use crate::trial::{Answer, Trial};
use crate::watch::{self, WatchEvent, Watcher};
use crate::worker::{Event, Job, Worker};

use groups::{Group, Place};

mod about;
mod animations;
mod app_settings;
mod backups;
mod config_path;
mod corners;
pub(crate) mod curves;
mod effects;
mod environment;
mod global_shortcuts;
mod groups;
mod keybinds;
mod list;
mod recorder;
mod row;
mod updates;

/// How long saved monitor changes wait to be kept.
const PATIENCE: Duration = Duration::from_secs(15);

/// What the user chose in the top bar.
#[derive(Clone, Copy)]
enum Request {
    Save,
    Discard,
}

pub struct App {
    #[cfg_attr(not(test), allow(dead_code))]
    umbriel: Umbriel,
    worker: Worker,
    watcher: Watcher,
    store: Store,
    schema: Schema,
    text: Text,
    /// Every section of the configuration, which decides the files that are saved.
    sections: Vec<String>,
    /// The sections in the menu. Their pages show the others too.
    pages: Vec<String>,
    status: Status,
    loaded: Loaded,
    /// The owned values as they are on disk.
    saved: Table,
    /// All values as they were when the app opened, which Umbriel is taken to have started with.
    started: Table,
    /// The external includes as they are on disk.
    saved_external: Vec<External>,
    /// The bundled effect includes in `sections/effects.toml` as they are on disk.
    saved_effect_includes: Vec<PathBuf>,
    /// Bundled effects installed with Umbriel.
    bundled_effects: Vec<BundledEffect>,
    /// Preset settings accepted per effect kind, probed from the installed validator.
    preset_fields: core_effects::PresetFields,
    /// Whether live preview is possible. The user may still have turned it off.
    preview: bool,
    /// The options of this app itself.
    settings: AppSettings,
    monitors: Vec<Monitor>,
    /// Currently open windows reported by Umbriel, for window rules.
    open_windows: Vec<OpenWindow>,
    refreshing_windows: bool,
    /// Currently open panels reported by Umbriel, for panel rules.
    open_layers: Vec<OpenLayer>,
    refreshing_layers: bool,
    /// Connected input devices read from `/sys/class/input`, for per-device settings.
    input_devices: Vec<InputDevice>,
    refreshing_input_devices: bool,
    /// Fonts, keyboard layouts and pointer themes to choose from.
    installed: Rc<Installed>,
    refreshing_installed: bool,
    /// Global application shortcuts reported by Umbriel, for app shortcuts.
    reported_global_shortcuts: Vec<ReportedApp>,
    refreshing_global_shortcuts: bool,
    global_shortcuts_unavailable: bool,
    /// What shortcuts and screen corners can do.
    actions: Rc<Vec<Action>>,
    /// The one whose settings are shown, counted over connected and then absent ones.
    monitor: usize,
    previewed: BTreeSet<Vec<String>>,
    /// Incremented on discard/reload/restore so stale async preview replies are ignored.
    generation: u64,
    next_edit: u64,
    last_edit: HashMap<Vec<String>, u64>,
    /// Last accepted (or pre-edit) value per path while preview edits are in flight, paired with
    /// the sequence number that established it.
    confirmed: HashMap<Vec<String>, (u64, Option<Value>)>,
    saving: bool,
    planning: bool,
    section: String,
    search: String,
    message: String,
    plan: Option<Plan>,
    /// The backup to restore, once the user confirms it.
    restoring: Option<Backup>,
    license: about::Dialog,
    /// The user asked to close the window and has not been answered yet.
    closing: bool,
    /// Take open edits now, because their controls are about to go away.
    finish: bool,
    /// Whether a control holds an edit that is not in `loaded` yet.
    unfinished: Cell<bool>,
    /// Waits until open edits are in `loaded`, so that it covers them too.
    request: Option<Request>,
    /// Saved monitor changes the user has not decided to keep yet.
    trial: Option<Trial>,
    patience: Duration,
    keybinds: keybinds::State,
    global_shortcuts: global_shortcuts::State,
    environment: environment::State,
    curves: curves::State,
    effects: effects::State,
    lists: list::State,
    groups: groups::State,
    updates: updates::State,
}

impl App {
    pub fn new(
        umbriel: Umbriel,
        store: Store,
        settings: AppSettings,
        preview: bool,
        text: Text,
    ) -> Result<Self, String> {
        Self::open(umbriel, store, settings, preview, text)
            .map_err(|(text, error)| text.error(&error))
    }

    fn open(
        umbriel: Umbriel,
        store: Store,
        settings: AppSettings,
        preview: bool,
        text: Text,
    ) -> Result<Self, (Text, Error)> {
        let read = || Ok((umbriel.schema()?, store.load()?, store.status()?));
        let (mut schema, loaded, status) = match read() {
            Ok(read) => read,
            Err(error) => return Err((text, error)),
        };
        let mut sections = schema.sections();
        Text::sort(&mut schema, &mut sections);
        // A newer Umbriel may have renamed the usual one.
        let pages = sidebar::pages(&sections);
        let usual = pages.iter().find(|s| *s == "appearance");
        let section = usual.or(pages.first()).cloned().unwrap_or_default();
        let mut message = String::new();
        let mut previewed = BTreeSet::new();
        if preview {
            clear_leftover_previews(&umbriel, &store, &text, &mut previewed, &mut message);
        }
        let worker = Worker::start(umbriel.clone(), store.clone(), previewed.clone());
        // Without a running compositor, only monitors in the configuration are shown.
        let monitors = umbriel.monitors().unwrap_or_default();
        let open_windows = umbriel.windows().unwrap_or_default();
        let open_layers = umbriel.layers().unwrap_or_default();
        let input_devices = input_devices::connected();
        let (reported_global_shortcuts, global_shortcuts_unavailable) =
            match umbriel.global_shortcuts() {
                Ok(apps) => (apps, false),
                Err(_) => (Vec::new(), true),
            };
        let watcher = Watcher::start(
            store.clone(),
            umbriel.clone(),
            status.clone(),
            monitors.clone(),
            watch::DEFAULT_INTERVAL,
        );
        let preset_fields = core_effects::PresetFields::probe(&schema, &umbriel);
        let app = Self {
            sections,
            pages,
            text,
            status,
            saved: loaded.owned.clone(),
            started: loaded.effective.clone(),
            saved_external: loaded.external.clone(),
            saved_effect_includes: loaded.effect_includes.clone(),
            bundled_effects: core_effects::discover(),
            preset_fields,
            section,
            search: String::new(),
            message,
            monitors,
            open_windows,
            refreshing_windows: false,
            open_layers,
            refreshing_layers: false,
            input_devices,
            refreshing_input_devices: false,
            installed: Rc::new(Installed::read()),
            refreshing_installed: false,
            reported_global_shortcuts,
            refreshing_global_shortcuts: false,
            global_shortcuts_unavailable,
            // Without the list, actions can still be written as text.
            actions: Rc::new(umbriel.actions().unwrap_or_default()),
            monitor: 0,
            previewed,
            generation: 0,
            next_edit: 0,
            last_edit: HashMap::new(),
            confirmed: HashMap::new(),
            saving: false,
            planning: false,
            plan: None,
            restoring: None,
            license: about::Dialog::default(),
            closing: false,
            finish: false,
            unfinished: Cell::new(false),
            request: None,
            trial: None,
            patience: PATIENCE,
            keybinds: keybinds::State::default(),
            global_shortcuts: global_shortcuts::State::default(),
            environment: environment::State::default(),
            curves: curves::State::default(),
            effects: effects::State::default(),
            lists: list::State::default(),
            groups: groups::State::default(),
            updates: updates::State::new(&store),
            umbriel,
            worker,
            watcher,
            store,
            schema,
            loaded,
            preview,
            settings,
        };
        Ok(app)
    }

    fn editable(&self) -> bool {
        self.status == Status::Managed && !self.saving
    }

    pub(super) fn refresh_windows(&mut self, ctx: &egui::Context) {
        if self.refreshing_windows {
            return;
        }
        self.refreshing_windows = true;
        self.worker.send(Some(ctx.clone()), Job::RefreshWindows);
    }

    pub(super) fn refresh_layers(&mut self, ctx: &egui::Context) {
        if self.refreshing_layers {
            return;
        }
        self.refreshing_layers = true;
        self.worker.send(Some(ctx.clone()), Job::RefreshLayers);
    }

    pub(super) fn refresh_input_devices(&mut self, ctx: &egui::Context) {
        if self.refreshing_input_devices {
            return;
        }
        self.refreshing_input_devices = true;
        self.worker
            .send(Some(ctx.clone()), Job::RefreshInputDevices);
    }

    fn refresh_installed(&mut self, ctx: &egui::Context) {
        if self.refreshing_installed {
            return;
        }
        self.refreshing_installed = true;
        self.worker.send(Some(ctx.clone()), Job::RefreshInstalled);
    }

    pub(super) fn refresh_global_shortcuts(&mut self, ctx: &egui::Context) {
        self.start_global_shortcuts_refresh(ctx, false);
    }

    pub(super) fn refresh_global_shortcuts_manual(&mut self, ctx: &egui::Context) {
        self.start_global_shortcuts_refresh(ctx, true);
    }

    fn start_global_shortcuts_refresh(&mut self, ctx: &egui::Context, manual: bool) {
        if self.refreshing_global_shortcuts {
            self.global_shortcuts.queue_refresh(manual);
            return;
        }
        self.refreshing_global_shortcuts = true;
        self.global_shortcuts.mark_refresh_started(manual);
        self.worker.send(
            Some(ctx.clone()),
            Job::RefreshGlobalShortcuts {
                generation: self.global_shortcuts.report_generation(),
            },
        );
    }

    fn poll_global_shortcuts_retry(&mut self, ctx: &egui::Context) {
        if self.refreshing_global_shortcuts || self.closing {
            return;
        }
        if let Some(remaining) = self.global_shortcuts.retry_remaining() {
            if remaining.is_zero() {
                self.refresh_global_shortcuts(ctx);
            } else {
                ctx.request_repaint_after(remaining);
            }
        }
    }

    fn dirty(&self) -> bool {
        self.loaded.owned != self.saved
            || self.loaded.effect_includes != self.saved_effect_includes
            || self.loaded.external != self.saved_external
    }

    /// Adds the settings that wait for a restart to a message about files that were just written.
    /// Those written earlier are named again, until they are back to what Umbriel started with.
    fn with_waiting(&self, mut message: String) -> String {
        let waiting = restart::waiting(&self.schema, &self.started, &self.loaded.effective);
        if let Some(waiting) = self.text.waiting(&waiting) {
            message.push('\n');
            message += &waiting;
        }
        message
    }

    /// The same for changes that are not saved yet.
    fn waiting_once_saved(&self) -> Option<String> {
        let mut values = Table::new();
        for (file, entries) in &self.loaded.external_entries {
            if self.loaded.external.contains(file) {
                merge::deep_merge(&mut values, entries.clone());
            }
        }
        merge::deep_merge(&mut values, self.loaded.owned.clone());
        self.text
            .waiting(&restart::waiting(&self.schema, &self.started, &values))
    }

    fn set_status(&mut self, status: Status) {
        self.status = status.clone();
        self.watcher.sync_status(status);
    }

    fn monitor_keys(&self) -> impl Iterator<Item = String> {
        let outputs = self.loaded.owned.get("output").and_then(Value::as_table);
        let keys: Vec<String> = self.monitors.iter().map(|m| m.key(outputs)).collect();
        let absent: Vec<String> = outputs
            .into_iter()
            .flat_map(Table::keys)
            .filter(|key| !keys.contains(key))
            .cloned()
            .collect();
        keys.into_iter().chain(absent)
    }

    fn set_monitors(&mut self, monitors: Vec<Monitor>) {
        if self.monitors == monitors {
            return;
        }
        let selected_key = self.monitor_keys().nth(self.monitor);
        self.monitors = monitors;
        let keys: Vec<String> = self.monitor_keys().collect();
        self.monitor = selected_key
            .and_then(|key| keys.iter().position(|k| k == &key))
            .unwrap_or_else(|| self.monitor.min(keys.len().saturating_sub(1)));
    }

    fn poll_watcher(&mut self) {
        while let Some(event) = self.watcher.try_recv() {
            match event {
                WatchEvent::Status(status) => {
                    if !self.saving {
                        self.status = status;
                    }
                }
                WatchEvent::Monitors(monitors) => {
                    self.set_monitors(monitors);
                }
            }
        }
    }

    /// Reloads configuration from disk. Returns `true` when `[global_shortcuts]` changed so
    /// callers with a UI context can re-query Umbriel.
    fn reload(&mut self) -> Result<bool, Error> {
        // Update status before loading so a restored or outside-changed config that cannot be
        // parsed still reflects its on-disk status and syncs the watcher.
        let status = self.store.status()?;
        self.set_status(status);
        let previous_saved = std::mem::take(&mut self.saved);
        let previous_effective = std::mem::take(&mut self.loaded.effective);
        match self.store.load() {
            Ok(loaded) => {
                // After a save they are the same, and the open editor stays.
                if loaded.owned.get("keybinds") != self.loaded.owned.get("keybinds") {
                    self.keybinds.discard();
                }
                self.loaded = loaded;
            }
            Err(error) => {
                self.saved = previous_saved;
                self.loaded.effective = previous_effective;
                return Err(error);
            }
        }
        self.saved = self.loaded.owned.clone();
        self.saved_external = self.loaded.external.clone();
        self.saved_effect_includes = self.loaded.effect_includes.clone();
        self.generation += 1;
        self.last_edit.clear();
        self.confirmed.clear();
        self.global_shortcuts.reset();
        self.environment.reset();
        self.curves.reset();
        self.effects.reset();
        self.lists.reset();
        Ok(self.global_shortcuts.on_config_reloaded(
            &previous_saved,
            &previous_effective,
            &self.saved,
            &self.loaded.effective,
        ))
    }

    /// Whether changes are shown in Umbriel before they are saved.
    fn previews(&self) -> bool {
        self.preview && self.settings.live_preview
    }

    fn end_previews(&mut self, ctx: Option<&egui::Context>) {
        if !self.preview && self.previewed.is_empty() && !self.worker.is_busy() {
            return;
        }
        self.worker.send(ctx.cloned(), Job::EndPreviews);
    }

    pub(super) fn ensure_action_effect_included(&mut self, action_text: &str) {
        if let Some(effect_name) =
            umbriel_config_core::action::effect_name(action_text, &self.actions)
        {
            core_effects::ensure_bundled_included(
                &self.loaded.owned,
                &mut self.loaded.effect_includes,
                &self.loaded.external,
                &self.loaded.external_entries,
                &self.bundled_effects,
                &effect_name,
            );
        }
    }

    fn apply(&mut self, ctx: &egui::Context, opt: &Opt, path: &[String], new: Option<Value>) {
        if self.saving {
            return;
        }
        let (path, new) = self.keep_sibling(path, new);
        self.message.clear();
        let before = value::get(&self.loaded.owned, &path).cloned();
        self.next_edit += 1;
        let seq = self.next_edit;
        self.last_edit.insert(path.clone(), seq);
        let chosen_effect: Option<String> = match opt.format.as_deref() {
            Some("effect") => new
                .as_ref()
                .and_then(Value::as_str)
                .filter(|name| !name.is_empty() && *name != "off")
                .map(str::to_owned),
            Some("action") => new
                .as_ref()
                .and_then(Value::as_str)
                .and_then(|text| umbriel_config_core::action::effect_name(text, &self.actions)),
            _ => None,
        };
        match &new {
            Some(new) => {
                if let Some(effect_name) = &chosen_effect {
                    core_effects::ensure_bundled_included(
                        &self.loaded.owned,
                        &mut self.loaded.effect_includes,
                        &self.loaded.external,
                        &self.loaded.external_entries,
                        &self.bundled_effects,
                        effect_name,
                    );
                }
                value::set(&mut self.loaded.owned, &path, new.clone());
            }
            None => value::unset(&mut self.loaded.owned, &path),
        }
        // An effect that is not yet saved on disk is unknown to the running compositor, so
        // previewing it would be refused and undo the user's choice.
        let unsaved_effect = chosen_effect.as_deref().is_some_and(|name| {
            !core_effects::saved_effect_names(&self.loaded.effective).contains(name)
        });
        // A custom curve or spring that is not yet saved on disk is also unknown to the running
        // compositor, so previewing it would be refused and undo the user's choice.
        let unsaved_curve = (opt.format.as_deref() == Some("curve"))
            .then(|| new.as_ref().and_then(Value::as_str))
            .flatten()
            .is_some_and(|name| {
                let active = core_curves::ActiveCurves::read(
                    &self.loaded.owned,
                    &self.saved,
                    &self.loaded.effective,
                );
                active.custom(name).is_some()
                    && !core_curves::is_saved(name, &self.loaded.effective)
            });
        // A wrong resolution or a monitor turned off could leave the user without a picture.
        if self.previews() && path[0] != "output" && !unsaved_effect && !unsaved_curve {
            if let Some(shown) = new.clone().or_else(|| control::default(opt)) {
                self.confirmed
                    .entry(path.clone())
                    .or_insert((seq - 1, before));
                self.worker.send(
                    Some(ctx.clone()),
                    Job::Preview {
                        generation: self.generation,
                        seq,
                        path,
                        setting: opt.path.clone(),
                        shown,
                        applied: new,
                    },
                );
            } else {
                self.confirmed.remove(&path);
                self.worker.send(
                    Some(ctx.clone()),
                    Job::WithdrawPreview {
                        path,
                        owned: self.loaded.owned.clone(),
                    },
                );
            }
        } else {
            self.confirmed.remove(&path);
        }
    }

    /// Changes the layouts and variants in one step. In between, Umbriel would ignore them all,
    /// because a variant would not fit its layout. Without layouts, variants mean nothing.
    fn apply_keyboard(
        &mut self,
        ctx: &egui::Context,
        opt: &Opt,
        part: Keyboard,
        new: Option<Value>,
    ) {
        if self.saving {
            return;
        }
        self.message.clear();
        let path = ["input", "keyboard"].map(str::to_owned).to_vec();
        let before = value::get(&self.loaded.owned, &path).cloned();
        let [layout, variant] = ["layout", "variant"].map(|key| {
            let mut path = path.clone();
            path.push(key.to_owned());
            path
        });
        match (new, part) {
            (Some(new), _) => {
                for path in [layout, variant] {
                    let Some(value) = new.get(&path[2]) else {
                        continue;
                    };
                    let is_set = value::get(&self.loaded.owned, &path).is_some();
                    if is_set || self.external_value(&path) != Some(value) {
                        value::set(&mut self.loaded.owned, &path, value.clone());
                    }
                }
            }
            (None, Keyboard::Layouts) => {
                value::unset(&mut self.loaded.owned, &layout);
                value::unset(&mut self.loaded.owned, &variant);
            }
            (None, Keyboard::Variants) => {
                let codes = |value: Option<&Value>| {
                    Layouts::parse(value.and_then(Value::as_str).unwrap_or_default(), "").codes()
                };
                let own = value::get(&self.loaded.owned, &layout);
                let other_layout =
                    own.is_some() && codes(own) != codes(self.external_value(&layout));
                if other_layout && self.external_value(&variant).is_some() {
                    // The variant of an external file belongs to the layout in that file.
                    let none = Value::String(String::new());
                    value::set(&mut self.loaded.owned, &variant, none);
                } else {
                    value::unset(&mut self.loaded.owned, &variant);
                }
            }
        }
        // After a reset, what an external file sets applies.
        let shown = self.keyboard_layouts().to_table();
        self.next_edit += 1;
        let seq = self.next_edit;
        self.last_edit.insert(path.clone(), seq);
        if !self.previews() {
            self.confirmed.remove(&path);
            return;
        }
        self.confirmed
            .entry(path.clone())
            .or_insert((seq - 1, before));
        self.worker.send(
            Some(ctx.clone()),
            Job::Preview {
                generation: self.generation,
                seq,
                setting: opt.path.clone(),
                shown: shown.into(),
                applied: value::get(&self.loaded.owned, &path).cloned(),
                path,
            },
        );
    }

    /// Scroll speed is one number or a table with one per direction. Setting one direction must
    /// not lose the number the other one was using.
    fn keep_sibling(&self, path: &[String], new: Option<Value>) -> (Vec<String>, Option<Value>) {
        if let [parent @ .., direction] = path
            && let Some(both) = value::get(&self.loaded.owned, parent).and_then(number)
            && let Some(new) = &new
        {
            let mut table = Table::new();
            for key in ["horizontal", "vertical"] {
                table.insert(key.into(), both.into());
            }
            table.insert(direction.clone(), new.clone());
            return (parent.to_vec(), Some(table.into()));
        }
        (path.to_vec(), new)
    }

    /// Saves or discards once no edit is open. The controls hand their edits over when they lose the
    /// focus, but a click in the top bar is noticed before they are shown.
    fn ask_for(&mut self, request: Request, button: &egui::Response) {
        self.request = Some(request);
        leave_field(button);
    }

    /// Runs after the settings, which tell whether an edit is still open.
    fn answer_request(&mut self, ctx: &egui::Context) {
        if self.unfinished.get() {
            return;
        }
        match self.request.take() {
            Some(Request::Save) => self.save(ctx),
            Some(Request::Discard) => self.discard(ctx),
            None => return,
        }
        // The controls were already shown as they were before.
        ctx.request_repaint();
    }

    fn save(&mut self, ctx: &egui::Context) {
        if self.saving || self.planning {
            return;
        }
        self.saving = true;
        let monitors_changed = self.loaded.owned.get("output") != self.saved.get("output");
        self.worker.send(
            Some(ctx.clone()),
            Job::Save {
                generation: self.generation,
                owned: self.loaded.owned.clone(),
                external: self.loaded.external.clone(),
                effect_includes: self.loaded.effect_includes.clone(),
                sections: self.sections.clone(),
                monitors_changed,
            },
        );
    }

    fn poll_worker(&mut self, ctx: &egui::Context) {
        while let Some(event) = self.worker.try_recv() {
            self.handle_event(ctx, event);
        }
    }

    fn handle_event(&mut self, ctx: &egui::Context, event: Event) {
        match event {
            Event::Previewed {
                generation,
                seq,
                path,
                setting,
                applied,
                result,
                persist_error,
                previewed,
            } => {
                self.previewed = previewed;
                if generation != self.generation {
                    return;
                }
                let is_latest = self.last_edit.get(&path) == Some(&seq);
                match result {
                    Ok(()) => {
                        if is_latest {
                            self.last_edit.remove(&path);
                            self.confirmed.remove(&path);
                        } else if let Some((confirmed_seq, slot)) = self.confirmed.get_mut(&path)
                            && seq > *confirmed_seq
                        {
                            *confirmed_seq = seq;
                            *slot = applied;
                        }
                        if let Some(error) = persist_error {
                            self.message = self.text.error(&error);
                        }
                    }
                    Err(error) => {
                        let setting = self.text.setting(&setting).0;
                        self.message = self.text.with(
                            "preview-refused",
                            &[("setting", &setting), ("reason", &self.text.error(&error))],
                        );
                        // If closing finished this edit, stay so that the reason can be read.
                        self.closing = false;
                        if is_latest {
                            self.last_edit.remove(&path);
                            if let Some((_, baseline)) = self.confirmed.remove(&path) {
                                match baseline {
                                    Some(value) => {
                                        value::set(&mut self.loaded.owned, &path, value);
                                    }
                                    None => value::unset(&mut self.loaded.owned, &path),
                                }
                            }
                        }
                    }
                }
            }
            Event::PreviewsUpdated {
                error,
                persist_error,
                previewed,
            } => {
                self.previewed = previewed;
                if let Some(error) = error {
                    self.message = self.text.with(
                        "preview-end-failed",
                        &[("reason", &self.text.error(&error))],
                    );
                } else if let Some(error) = persist_error {
                    self.message = self.text.error(&error);
                }
            }
            Event::Planned { generation, result } => {
                self.planning = false;
                if generation != self.generation {
                    return;
                }
                match result {
                    Ok(plan) => self.plan = Some(plan),
                    Err(error) => self.message = self.text.error(&error),
                }
            }
            Event::Saved {
                generation,
                result,
                monitors_changed,
                preview_error,
                persist_error,
                previewed,
            } => {
                self.previewed = previewed;
                self.saving = false;
                if generation != self.generation {
                    return;
                }
                let loaded = result.and_then(|saved| {
                    // First of all, because the picture may be gone from now on.
                    if monitors_changed {
                        let ctx = ctx.clone();
                        self.trial = Some(Trial::start(
                            self.store.clone(),
                            saved.previous,
                            self.patience,
                            move || ctx.request_repaint(),
                        ));
                    }
                    self.reload()
                        .map(|global_shortcuts_changed| (saved.warnings, global_shortcuts_changed))
                });
                match loaded {
                    Ok((warnings, global_shortcuts_changed)) => {
                        if global_shortcuts_changed {
                            self.refresh_global_shortcuts(ctx);
                        }
                        self.message = self.with_waiting(self.text.get("saved"));
                        for warning in warnings {
                            self.message.push('\n');
                            self.message +=
                                &self.text.with("warning", &[("message", &warning.message)]);
                        }
                        // The save itself worked, so what it said stays.
                        if let Some(error) = preview_error {
                            self.message.push('\n');
                            self.message += &self.text.with(
                                "preview-end-failed",
                                &[("reason", &self.text.error(&error))],
                            );
                        } else if let Some(error) = persist_error {
                            self.message.push('\n');
                            self.message += &self.text.error(&error);
                        }
                    }
                    Err(error) => {
                        self.closing = false;
                        self.message = self
                            .text
                            .with("not-saved", &[("reason", &self.text.error(&error))]);
                        if let Ok(status) = self.store.status() {
                            self.set_status(status);
                        }
                    }
                }
            }
            Event::WindowsRefreshed(result) => {
                self.refreshing_windows = false;
                match result {
                    Ok(windows) => self.open_windows = windows,
                    Err(_) => self.open_windows.clear(),
                }
            }
            Event::LayersRefreshed(result) => {
                self.refreshing_layers = false;
                match result {
                    Ok(layers) => self.open_layers = layers,
                    Err(_) => self.open_layers.clear(),
                }
            }
            Event::InputDevicesRefreshed(devices) => {
                self.refreshing_input_devices = false;
                self.input_devices = devices;
            }
            Event::InstalledRefreshed(installed) => {
                self.refreshing_installed = false;
                self.installed = Rc::new(installed);
            }
            Event::GlobalShortcutsRefreshed { generation, result } => {
                self.refreshing_global_shortcuts = false;
                let is_current_gen = generation == self.global_shortcuts.report_generation();
                match result {
                    Ok(apps) => {
                        self.reported_global_shortcuts = apps;
                        self.global_shortcuts_unavailable = false;
                        if is_current_gen {
                            let mod_key = umbriel_config_core::keybinds::mod_key(
                                &self.loaded.owned,
                                &self.saved,
                                &self.loaded.effective,
                            );
                            self.global_shortcuts
                                .reconcile_report(&self.reported_global_shortcuts, mod_key);
                        }
                    }
                    Err(_) => {
                        self.reported_global_shortcuts.clear();
                        self.global_shortcuts_unavailable = true;
                        if is_current_gen {
                            self.global_shortcuts.clear_stale();
                        }
                    }
                }
                if self.global_shortcuts.take_queued_refresh() || !is_current_gen {
                    self.refresh_global_shortcuts(ctx);
                } else if let Some(delay) = self.global_shortcuts.schedule_retry() {
                    ctx.request_repaint_after(delay);
                }
            }
        }
    }

    /// Asks whether to keep saved monitor changes. Escape and clicks beside the dialog are no
    /// answer, because without a picture they may be accidents.
    fn ask_to_keep(&mut self, ctx: &egui::Context) {
        let Some(trial) = &self.trial else {
            return;
        };
        let left = trial.left();
        let seconds = left.as_millis().div_ceil(1000).to_string();
        let answer = egui::Modal::new(egui::Id::unique("keeping"))
            .show(ctx, |ui| {
                ui.set_max_width(420.0);
                ui.heading(self.text.get("keep-title"));
                ui.label(self.text.with("keep-countdown", &[("count", &seconds)]));
                ui.add_space(8.0);
                ui.horizontal_wrapped(|ui| {
                    let keep = ui.button(self.text.get("keep-confirm")).clicked();
                    let undo = ui.button(self.text.get("keep-undo")).clicked();
                    // Undoing is the safe one, should both ever be pressed at once.
                    undo.then_some(Answer::Undo)
                        .or(keep.then_some(Answer::Keep))
                })
                .inner
            })
            .inner;
        if let Some(answer) = answer {
            self.finish_trial(Some(ctx), answer);
        } else if !left.is_zero() {
            // When the next second starts. At the end, the trial itself wakes the window.
            let next = left.subsec_nanos().max(1_000_000);
            ctx.request_repaint_after(Duration::from_nanos(next.into()));
        }
    }

    /// Returns whether the changes were kept or undone, rather than stuck.
    fn finish_trial(&mut self, ctx: Option<&egui::Context>, answer: Answer) -> bool {
        match self.trial.take() {
            Some(trial) => self.show_outcome(ctx, trial.finish(answer)),
            None => true,
        }
    }

    fn show_outcome(
        &mut self,
        ctx: Option<&egui::Context>,
        outcome: Result<Answer, Error>,
    ) -> bool {
        let undone = match outcome {
            Ok(Answer::Keep) => return true,
            Ok(Answer::Undo) => self.reload(),
            Err(error) => Err(error),
        };
        // The window stays, so that the user sees what became of the changes.
        self.closing = false;
        match undone {
            Ok(global_shortcuts_changed) => {
                if global_shortcuts_changed && let Some(ctx) = ctx {
                    self.refresh_global_shortcuts(ctx);
                }
                self.message = self.with_waiting(self.text.get("keep-undone"));
                // An edit that ended after the save is gone too.
                self.end_previews(ctx);
                true
            }
            Err(error) => {
                self.message = self
                    .text
                    .with("keep-undo-failed", &[("reason", &self.text.error(&error))]);
                if let Ok(status) = self.store.status() {
                    self.set_status(status);
                }
                false
            }
        }
    }

    fn discard(&mut self, ctx: &egui::Context) {
        if self.saving || self.planning {
            return;
        }
        control::action::forget_pending(ctx);
        self.keybinds.discard();
        self.global_shortcuts.reset();
        self.environment.reset();
        self.curves.reset();
        self.effects.reset();
        self.lists.reset();
        self.loaded.owned = self.saved.clone();
        self.loaded.external = self.saved_external.clone();
        self.loaded.effect_includes = self.saved_effect_includes.clone();
        self.generation += 1;
        self.last_edit.clear();
        self.confirmed.clear();
        self.message.clear();
        self.end_previews(Some(ctx));
    }

    fn take_over(&mut self, ctx: &egui::Context, plan: &Plan) {
        self.end_previews(Some(ctx));
        let result = self
            .store
            .take_over(plan)
            .and_then(|backup| self.reload().map(|changed| (backup, changed)));
        self.message = match result {
            Ok((Some(backup), changed)) => {
                if changed {
                    self.refresh_global_shortcuts(ctx);
                }
                let done = self.text.with(
                    "setup-done-backup",
                    &[("folder", &backup.to_string_lossy())],
                );
                self.with_waiting(self.with_old_backups_deleted(done, &backup))
            }
            Ok((None, changed)) => {
                if changed {
                    self.refresh_global_shortcuts(ctx);
                }
                self.with_waiting(self.text.get("setup-done"))
            }
            Err(error) => self
                .text
                .with("setup-failed", &[("reason", &self.text.error(&error))]),
        };
    }

    fn banner(&mut self, ui: &mut egui::Ui) {
        let (text, button) = match &self.status {
            Status::Managed => return,
            Status::Missing => (
                self.text.get("banner-missing"),
                self.text.get("banner-missing-button"),
            ),
            Status::Foreign => (
                self.text.get("banner-foreign"),
                self.text.get("banner-foreign-button"),
            ),
            Status::Drifted(files) => (
                self.text.with(
                    "banner-drifted",
                    &[
                        ("count", &files.len().to_string()),
                        ("files", &self.text.list(files)),
                    ],
                ),
                self.text.get("banner-drifted-button"),
            ),
        };
        ui.horizontal_wrapped(|ui| {
            ui.label(text);
            if ui
                .add_enabled(!self.planning && !self.saving, egui::Button::new(button))
                .clicked()
            {
                self.planning = true;
                self.worker.send(
                    Some(ui.ctx().clone()),
                    Job::Plan {
                        generation: self.generation,
                        sections: self.sections.clone(),
                    },
                );
            }
        });
    }

    fn confirm(&mut self, ctx: &egui::Context) {
        let Some(plan) = self.plan.take() else {
            return;
        };
        let mut choice = None;
        egui::Window::new(self.text.get("setup-title"))
            .collapsible(false)
            .resizable(false)
            .anchor(egui::Align2::CENTER_CENTER, [0.0, 0.0])
            .show(ctx, |ui| {
                ui.label(self.text.with(
                    "setup-backup",
                    &[
                        ("folder", &self.store.config_dir.to_string_lossy()),
                        (
                            "backups",
                            &self.store.state_dir.join("backups").to_string_lossy(),
                        ),
                    ],
                ));
                ui.label(self.text.with(
                    "setup-replaced",
                    &[("root", layout::ROOT), ("sections", layout::SECTIONS)],
                ));
                for path in &plan.loaded.absorbed {
                    ui.monospace(path.display().to_string());
                }
                if !plan.loaded.external.is_empty() {
                    ui.label(self.text.get("setup-external"));
                    for external in &plan.loaded.external {
                        ui.monospace(external.path.display().to_string());
                    }
                }
                for path in &plan.loaded.missing {
                    ui.label(
                        self.text
                            .with("setup-missing", &[("file", &path.to_string_lossy())]),
                    );
                }
                if !plan.changes.is_empty() {
                    let names: Vec<_> = plan
                        .changes
                        .iter()
                        .map(|key| self.text.section(key).0)
                        .collect();
                    ui.label(
                        self.text
                            .with("setup-changes", &[("sections", &self.text.list(&names))]),
                    );
                }
                for warning in &plan.warnings {
                    ui.label(self.text.with("warning", &[("message", &warning.message)]));
                }
                ui.horizontal(|ui| {
                    if ui.button(self.text.get("setup-confirm")).clicked() {
                        choice = Some(true);
                    }
                    if ui.button(self.text.get("cancel")).clicked() {
                        choice = Some(false);
                    }
                });
            });
        match choice {
            Some(true) => self.take_over(ctx, &plan),
            Some(false) => {}
            None => self.plan = Some(plan),
        }
    }

    /// Closes the window if nothing would be lost, otherwise asks. Runs after the settings, which
    /// finish open edits while `closing` is set. Saved monitor changes must be kept first.
    fn close(&mut self, ctx: &egui::Context) {
        if self.trial.is_some() {
            return;
        }
        if self.closing && self.worker.is_busy() {
            return;
        }
        if self.closing && self.dirty() {
            self.ask_before_closing(ctx);
        }
        if self.closing && !self.dirty() && !self.worker.is_busy() && self.trial.is_none() {
            self.closing = false;
            ctx.send_viewport_cmd(egui::ViewportCommand::Close);
        }
    }

    fn ask_before_closing(&mut self, ctx: &egui::Context) {
        let waiting = self.waiting_once_saved();
        let button = |ui: &mut egui::Ui, id| ui.button(self.text.get(id)).clicked();
        let dialog = egui::Modal::new(egui::Id::unique("closing")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(self.text.get("closing-title"));
            ui.label(self.text.get("closing-question"));
            // After "Save and close" there is no window left to say so.
            if let Some(waiting) = &waiting {
                ui.label(waiting);
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let save = button(ui, "closing-save");
                let discard = button(ui, "closing-discard");
                (save, discard, button(ui, "closing-stay"))
            })
            .inner
        });
        let (save, discard, stay) = dialog.inner;
        if save {
            self.save(ctx);
        } else if discard {
            self.discard(ctx);
        } else if stay || dialog.should_close() {
            self.closing = false;
        }
    }

    fn options(&mut self, ui: &mut egui::Ui) -> (bool, bool, bool) {
        let needle = self.search.trim().to_lowercase();
        let words: Vec<_> = needle.split_whitespace().collect();
        let mut shown: Vec<Opt> = self
            .schema
            .editable()
            .filter(|o| {
                if words.is_empty() {
                    let section = o.path.split('.').next().unwrap_or_default();
                    return sidebar::page(section, &self.sections) == self.section;
                }
                let (name, description) = self.text.setting(&o.path);
                let text = format!("{name} {description} {}", o.path).to_lowercase();
                words.iter().all(|word| text.contains(word))
            })
            .cloned()
            .collect();
        let nothing = shown.is_empty();
        // A search shows what it finds, whether its group is open or not.
        let grouped = words.is_empty();
        if grouped {
            self.open_arrangement();
        }
        let page = self.section.clone();
        let place = |opt: &Opt| match grouped {
            true => Place {
                joined: sidebar::joined(&page, &opt.path),
                ..Place::of(&opt.path)
            },
            false => Place::default(),
        };
        shown.sort_by_key(place);
        let known = Known::read(
            &self.loaded.effective,
            &self.loaded.owned,
            &self.saved,
            &self.loaded.effect_includes,
            &self.loaded.external,
            &self.loaded.external_entries,
            &self.bundled_effects,
            self.monitors.clone(),
            self.actions.clone(),
            self.installed.clone(),
        );
        let shows = |path: &str| shown.iter().any(|opt| opt.path == path);
        let keybinds_shown = shows("keybinds");
        let global_shortcuts_shown = shows("global_shortcuts");
        let environment_shown = shows("environment");
        let is_cards = |opt: &&Opt| matches!(control::kind(opt), Some(Kind::Cards(_)));
        let last_cards = shown.iter().rfind(is_cards).map(|opt| &opt.path);
        let mut section = None;
        let mut heading = None;
        for part in shown.chunk_by(|a, b| place(a) == place(b)) {
            let Place {
                joined,
                group,
                animation,
                corner,
            } = place(&part[0]);
            if joined != section {
                section = joined;
                if let Some((_, joined)) = joined {
                    self.section_heading(ui, joined);
                }
            }
            if let Some(group) = group {
                let open = match heading {
                    Some((shown, open)) if shown == group => open,
                    _ => self.group_heading(ui, group),
                };
                heading = Some((group, open));
                if !open {
                    continue;
                }
            }
            if let Some((_, animation)) = animation {
                self.animation(ui, animation, part, &known);
                continue;
            }
            if let Some(corner) = corner {
                self.corner(ui, corner, part, &known);
                continue;
            }
            for opt in part {
                // The heading of the devices, or of a section that is one list, already says what
                // the list is.
                let titled = group != Some(Group::Devices)
                    && joined.is_none_or(|(_, section)| section != opt.path);
                self.setting(ui, opt, &known, titled);
                if last_cards == Some(&opt.path) && self.all_cards_ignored() {
                    let warning = self.text.get("graphics-card-all-ignored");
                    ui.colored_label(ui.visuals().warn_fg_color, warning);
                }
            }
        }
        if let Some(new) = known.new_curve.take() {
            self.create_curve(new);
        }
        self.close_folds(ui.ctx());
        // Searching also covers the options of this app.
        let found = !words.is_empty() && self.app_settings(ui, &words);
        if nothing && !found {
            ui.label(self.text.get("nothing-found"));
        }
        (keybinds_shown, global_shortcuts_shown, environment_shown)
    }

    /// One setting with its editor. `titled` tells whether a list of entries says what it is.
    fn setting(&mut self, ui: &mut egui::Ui, opt: &Opt, known: &Known, titled: bool) {
        match opt.path.as_str() {
            "output" => self.arrange(ui, known),
            "keybinds" => self.keybinds(ui, opt, known),
            "global_shortcuts" => self.global_shortcuts(ui, opt, known),
            "environment" => self.environment(ui),
            "effects.preset" => self.effects_presets(ui, opt, known),
            "effects.pool" => self.effects_pools(ui, opt, known),
            "animation.beziers" => self.custom_beziers(ui, opt, known),
            "animation.springs" => self.custom_springs(ui, opt, known),
            _ if opt.kind == "array_of_tables" => self.list_editor(ui, opt, known, titled),
            _ => self.row(ui, opt, &opt.segments(), known, None),
        }
    }

    /// Which versions of Umbriel this app was tested with, and whether the installed one is another.
    fn tested_versions(&self, ui: &mut egui::Ui) {
        ui.weak(self.tested());
        if !self.schema.is_tested() && !self.schema.version.is_empty() {
            let installed = [("installed", self.schema.version.as_str())];
            ui.label(self.text.with("umbriel-untested", &installed));
        }
    }

    fn tested(&self) -> String {
        let versions: Vec<String> = TESTED_VERSIONS.iter().map(|v| (*v).to_owned()).collect();
        let versions = self.text.list(&versions);
        self.text.with("umbriel-tested", &[("versions", &versions)])
    }

    fn arrange(&mut self, ui: &mut egui::Ui, known: &Known) {
        let editable = self.editable();
        let outputs = self.loaded.owned.get("output").and_then(Value::as_table);
        let section = |key: &String| outputs?.get(key)?.as_table();
        let keys: Vec<String> = known.monitors.iter().map(|m| m.key(outputs)).collect();
        // Configured, but not connected now.
        let absent: Vec<String> = outputs
            .into_iter()
            .flat_map(Table::keys)
            .filter(|key| !keys.contains(key))
            .cloned()
            .collect();
        // Monitors that are off take no space.
        let on: Vec<usize> = (0..keys.len())
            .filter(|i| {
                let enabled = section(&keys[*i]).and_then(|s| s.get("enabled"));
                enabled.and_then(Value::as_bool).unwrap_or(true)
            })
            .collect();
        let items: Vec<_> = on
            .iter()
            .map(|i| {
                let (monitor, section) = (&known.monitors[*i], section(&keys[*i]));
                let mode = section.and_then(|s| s.get("mode")).and_then(Value::as_str);
                arrange::Item {
                    name: control::monitor_name(monitor),
                    detail: monitor
                        .mode(mode)
                        .map(|mode| control::mode_name(&self.text, &mode))
                        .unwrap_or_default(),
                    area: monitor.area(section),
                }
            })
            .collect();

        ui.label(self.text.get("monitors-help"));
        self.monitor = self
            .monitor
            .min((keys.len() + absent.len()).saturating_sub(1));
        // Shown from the next frame on, after the settings of the current one took open edits.
        let mut next = self.monitor;
        if !items.is_empty() {
            let chosen = on
                .iter()
                .position(|i| *i == self.monitor)
                .unwrap_or(usize::MAX);
            let outcome = arrange::show(ui, &items, chosen, editable, self.finish);
            if outcome.held {
                self.unfinished.set(true);
            }
            if let Some(item) = outcome.selected {
                next = on[item];
            }
            if let Some((moved, area)) = outcome.moved {
                // Write every position, so that none is left for Umbriel to place by itself.
                for (item, i) in on.iter().enumerate() {
                    let area = if item == moved {
                        area
                    } else {
                        items[item].area
                    };
                    let path = ["output", &keys[*i], "position"].map(str::to_owned);
                    value::set(&mut self.loaded.owned, &path, vec![area.x, area.y].into());
                }
            }
        }

        ui.horizontal_wrapped(|ui| {
            for (i, monitor) in known.monitors.iter().enumerate() {
                let mut name = control::monitor_name(monitor);
                if !on.contains(&i) {
                    name = self.text.with("monitor-off", &[("monitor", &name)]);
                }
                ui.selectable_value(&mut next, i, name);
            }
            for (i, key) in absent.iter().enumerate() {
                let name = self.text.with("monitor-absent", &[("monitor", key)]);
                ui.selectable_value(&mut next, keys.len() + i, name);
            }
        });
        ui.separator();
        self.finish |= next != self.monitor;

        let Some(key) = keys.iter().chain(&absent).nth(self.monitor).cloned() else {
            return;
        };
        // Turning off the last one would leave no picture at all.
        let only_one_on = on == [self.monitor];
        let mut settings: Vec<Opt> = self.schema.per_monitor().cloned().collect();
        settings.retain(|opt| !(only_one_on && opt.path == "output.<name>.enabled"));
        // A search shows everything, as on the other pages.
        let searching = !self.search.trim().is_empty();
        let group = |opt: &Opt| match searching {
            true => None,
            false => Place::of(&opt.path).group,
        };
        settings.sort_by_key(group);
        for part in settings.chunk_by(|a, b| group(a) == group(b)) {
            if let Some(group) = group(&part[0])
                && !self.group_heading(ui, group)
            {
                continue;
            }
            for opt in part {
                let mut path = vec!["output".to_owned(), key.clone()];
                path.extend(opt.segments().into_iter().skip(2));
                self.row(ui, opt, &path, known, known.monitors.get(self.monitor));
            }
        }
        self.monitor = next;
    }

    fn row(
        &mut self,
        ui: &mut egui::Ui,
        opt: &Opt,
        path: &[String],
        known: &Known,
        monitor: Option<&Monitor>,
    ) {
        let key = value::dotted(path);
        let mut change = None;
        ui.horizontal(|ui| {
            let label = caption(ui, &self.text, &opt.path, Some(&key));
            let mut field = self.field(opt, &key, label, known, monitor);
            let name = self.text.setting(&opt.path).0;
            field.full_name = corners::is_named_in_full(&opt.path).then_some(name.as_str());
            change = self.value(ui, &field, path);
        });
        ui.separator();
        if let Some(new) = change {
            if let Some(Kind::Keyboard(part)) = control::kind(opt) {
                self.apply_keyboard(ui.ctx(), opt, part, new);
            } else {
                self.apply(ui.ctx(), opt, path, new);
            }
        }
    }

    fn field<'a>(
        &'a self,
        opt: &'a Opt,
        key: &'a str,
        label: egui::Id,
        known: &'a Known,
        monitor: Option<&'a Monitor>,
    ) -> Field<'a> {
        Field {
            opt,
            key,
            label,
            text: &self.text,
            known,
            monitor,
            finish: self.finish,
            unfinished: &self.unfinished,
            full_name: None,
        }
    }

    /// The control and Reset button. The outer `Option` tells whether the user changed something;
    /// the inner one is empty when the setting was reset.
    fn value(&self, ui: &mut egui::Ui, field: &Field, path: &[String]) -> Option<Option<Value>> {
        let is_position = field.opt.path == "output.<name>.position";
        if control::kind(field.opt).is_none() && !is_position {
            ui.weak(self.text.get("no-editor"));
            return None;
        }
        let own = value::get(&self.loaded.owned, path);
        let elsewhere = self.elsewhere(path);
        let is_set = own.is_some();
        let from_elsewhere = !is_set && elsewhere.is_some();
        let current = if matches!(control::kind(field.opt), Some(Kind::Keyboard(_))) {
            Some(self.keyboard_layouts().to_table().into())
        } else {
            own.or(elsewhere)
                .cloned()
                .or_else(|| control::default(field.opt))
        };
        let mut change = None;
        ui.add_enabled_ui(self.editable(), |ui| {
            ui.spacing_mut().slider_width = 150.0;
            if is_position {
                let shown = current.as_ref().and_then(position);
                change = self.position(ui, field, shown).map(Some);
            } else if let Some(current) = &current {
                change = field.show(ui, current).map(Some);
            } else {
                ui.weak(self.text.get("not-set"));
                let name = self.text.get("set");
                let set = ui.button(&name);
                field.name_in_full(&set, &name);
                if set.clicked() {
                    change = Some(Some(initial(field)));
                }
            }
            if is_set {
                let name = self.text.get("reset");
                let reset = ui.small_button(&name);
                field.name_in_full(&reset, &name);
                if reset.clicked() {
                    change = Some(None);
                }
            }
        });
        if from_elsewhere {
            // Wider than the Reset button, whose place it takes, so it wraps there.
            let mark = RichText::new(self.text.get("set-elsewhere")).weak();
            ui.add(egui::Label::new(mark).wrap());
        }
        change
    }

    /// Whether both lists of graphics cards together leave none that could show a picture.
    fn all_cards_ignored(&self) -> bool {
        let [paths, addresses] = ["ignored_devices", "ignored_pci_addresses"].map(|key| {
            let path = ["drm", key].map(str::to_owned);
            let own = value::get(&self.loaded.owned, &path);
            let list = own.or_else(|| self.elsewhere(&path));
            let list = list.and_then(Value::as_array).into_iter().flatten();
            list.filter_map(Value::as_str).collect::<Vec<_>>()
        });
        graphics::all_ignored(&self.installed.cards, &paths, &addresses)
    }

    /// What an external file sets. Values the app removed are still in `effective`.
    fn elsewhere(&self, path: &[String]) -> Option<&Value> {
        value::get(&self.saved, path)
            .is_none()
            .then(|| value::get(&self.loaded.effective, path))
            .flatten()
    }

    /// What the external files set, also where the app's own value hides it. The last file wins.
    fn external_value(&self, path: &[String]) -> Option<&Value> {
        let files = self.loaded.external_entries.iter().rev();
        files
            .filter(|(file, _)| self.loaded.external.contains(file))
            .find_map(|(_, values)| value::get(values, path))
    }

    /// The layouts and variants in use for all keyboards.
    fn keyboard_layouts(&self) -> Layouts {
        let [layout, variant] = ["layout", "variant"].map(|key| {
            let path = ["input", "keyboard", key].map(str::to_owned);
            let value =
                value::get(&self.loaded.owned, &path).or_else(|| self.external_value(&path));
            value.and_then(Value::as_str).unwrap_or_default()
        });
        Layouts::parse(layout, variant)
    }

    /// Exact coordinates, for the keyboard and for fine adjustments.
    fn position(&self, ui: &mut egui::Ui, field: &Field, set: Option<(i64, i64)>) -> Option<Value> {
        let live = field.monitor.map(|m| (m.position.x, m.position.y));
        let (x, y) = set.or(live).unwrap_or_default();
        let mut result = None;
        for (part, prefix, now) in [
            ("x", self.text.get("position-x"), x),
            ("y", self.text.get("position-y"), y),
        ] {
            let (min, max) = (field.opt.min, field.opt.max);
            let range = min.unwrap_or(f64::MIN)..=max.unwrap_or(f64::MAX);
            let new = field.draft(ui, part, now, |ui, n| {
                control::number_box(ui, n, range, |number| number.prefix(prefix))
            });
            if let Some(new) = new {
                let place = if part == "x" {
                    vec![new, y]
                } else {
                    vec![x, new]
                };
                result = Some(place.into());
            }
        }
        result
    }
}

/// Takes the focus from any other control than this button, so that it hands over its edit.
fn leave_field(button: &egui::Response) {
    button.ctx.memory_mut(|memory| {
        if let Some(focused) = memory.focused().filter(|id| *id != button.id) {
            memory.surrender_focus(focused);
        }
    });
}

/// The left side of a row. `key` is its config path, which options of this app do not have. Returns
/// the widget with the setting's name, for screen readers.
fn caption(ui: &mut egui::Ui, text: &Text, setting: &str, key: Option<&str>) -> egui::Id {
    let width = control::name_width(ui, &text.get("reset")).clamp(200.0, 520.0);
    caption_within(ui, text, setting, key, width)
}

/// `caption` with a width of its own.
fn caption_within(
    ui: &mut egui::Ui,
    text: &Text,
    setting: &str,
    key: Option<&str>,
    width: f32,
) -> egui::Id {
    let (name, description) = text.setting(setting);
    ui.vertical(|ui| {
        ui.set_width(width);
        ui.spacing_mut().item_spacing.y = 2.0;
        let name = RichText::new(name).strong().size(15.0);
        let name = match key {
            Some(key) => config_path::name(ui, name, key),
            None => ui.label(name),
        };
        if !description.is_empty() {
            ui.label(description);
        }
        if let Some(key) = key {
            config_path::if_unnamed(ui, text, setting, key);
        }
        name.id
    })
    .inner
}

/// Ends previews recorded by an earlier run that did not exit cleanly.
fn clear_leftover_previews(
    umbriel: &Umbriel,
    store: &Store,
    text: &Text,
    previewed: &mut BTreeSet<Vec<String>>,
    message: &mut String,
) {
    let stale = match store.previews() {
        Ok(stale) if stale.is_empty() => return,
        Ok(stale) => stale,
        Err(error) => {
            *message = text.error(&error);
            return;
        }
    };
    for path in stale {
        if let Err(error) = umbriel.end_stale_preview(&path) {
            *message = text.with("preview-end-failed", &[("reason", &text.error(&error))]);
            previewed.insert(path);
        }
    }
    if let Err(error) = store.save_previews(previewed) {
        *message = text.error(&error);
    }
}

/// What the setting does now where that is known, so that "Set" changes nothing by itself.
fn initial(field: &Field) -> Value {
    if let Some(monitor) = field.monitor {
        match field.opt.path.rsplit('.').next() {
            Some("mode") if field.opt.format.as_deref() == Some("output_mode") => {
                if let Some(mode) = monitor.modes.iter().find(|m| m.current) {
                    return mode.to_string().into();
                }
            }
            Some("scale") => return monitor.scale.into(),
            Some("transform") => return monitor.transform.clone().into(),
            _ => {}
        }
    }
    control::initial(field.opt)
}

impl eframe::App for App {
    fn raw_input_hook(&mut self, ctx: &egui::Context, raw_input: &mut egui::RawInput) {
        if self.keybinds.is_recording() || self.global_shortcuts.is_recording() {
            return;
        }
        forward_clipboard_shortcuts(ctx, raw_input);
    }

    /// Unlike `ui`, this also runs while the window is hidden. The question then waits until the
    /// window is shown again.
    fn logic(&mut self, ctx: &egui::Context, _frame: &mut eframe::Frame) {
        self.watcher.attach(ctx);
        self.poll_worker(ctx);
        self.poll_watcher();
        self.poll_global_shortcuts_retry(ctx);
        self.poll_updates(ctx);
        let close = ctx.input(|i| i.viewport().close_requested());
        let mut settled = true;
        if let Some(outcome) = self.trial.as_ref().and_then(Trial::expired) {
            self.trial = None;
            settled = self.show_outcome(Some(ctx), outcome);
        } else if close {
            // Closing the window is not a decision to keep the changes.
            settled = self.finish_trial(Some(ctx), Answer::Undo);
        }
        if close && (!settled || self.dirty() || self.unfinished.get() || self.worker.is_busy()) {
            ctx.send_viewport_cmd(egui::ViewportCommand::CancelClose);
            // If undoing failed, stay so that the reason can be read.
            self.closing = settled;
        }
    }

    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        self.unfinished.set(false);
        egui::Panel::top("top").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal(|ui| {
                ui.add(
                    egui::TextEdit::singleline(&mut self.search).hint_text(self.text.get("search")),
                );
                let dirty = self.dirty();
                let save = ui.add_enabled(
                    dirty && !self.saving && !self.planning,
                    egui::Button::new(self.text.get("save")),
                );
                if save.clicked() {
                    self.ask_for(Request::Save, &save);
                }
                let discard = ui.add_enabled(
                    dirty && !self.saving && !self.planning,
                    egui::Button::new(self.text.get("discard")),
                );
                if discard.clicked() {
                    self.ask_for(Request::Discard, &discard);
                }
                if dirty {
                    ui.label(self.text.get("unsaved"));
                }
            });
            self.banner(ui);
            if !self.message.is_empty() {
                ui.label(RichText::new(&self.message).strong());
            }
            ui.add_space(4.0);
        });
        self.update_notice(ui);
        let mut chosen = None;
        egui::Panel::left("sections")
            .resizable(false)
            .exact_size((ui.available_width() / 3.0).min(270.0))
            .show(ui, |ui| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    let searching = !self.search.trim().is_empty();
                    let open = (!searching).then_some(self.section.as_str());
                    chosen = sidebar::show(ui, &self.text, &self.pages, open);
                    ui.separator();
                    let own = sidebar::OWN.map(str::to_owned);
                    chosen = sidebar::show(ui, &self.text, &own, open).or(chosen.take());
                    ui.add_space(8.0);
                    self.tested_versions(ui);
                });
            });
        let finish = self.closing || chosen.is_some();
        self.finish = finish;
        let mut keybinds_shown = false;
        let mut global_shortcuts_shown = false;
        let mut environment_shown = false;
        egui::CentralPanel::default().show(ui, |ui| {
            egui::ScrollArea::vertical()
                .auto_shrink(false)
                .show(ui, |ui| {
                    let searching = !self.search.trim().is_empty();
                    if self.section == sidebar::BACKUPS && !searching {
                        self.backups(ui);
                    } else if self.section == sidebar::APP_SETTINGS && !searching {
                        self.app_settings(ui, &[]);
                    } else if self.section == sidebar::ABOUT && !searching {
                        self.about(ui);
                    } else {
                        (keybinds_shown, global_shortcuts_shown, environment_shown) =
                            self.options(ui);
                    }
                });
        });
        if finish {
            // The edit was taken, so a pointer that is still down must not change it further.
            ui.ctx().stop_dragging();
            control::action::forget_pending(ui.ctx());
        }
        if let Some(section) = chosen {
            if ["appearance", "drm", "input", "window_rule"].contains(&section.as_str()) {
                self.refresh_installed(ui.ctx());
            }
            if section == "window_rule" || section == "security_context_rule" {
                self.refresh_windows(ui.ctx());
            } else if section == "layer_rule" {
                self.refresh_layers(ui.ctx());
            } else if section == "input" {
                self.refresh_input_devices(ui.ctx());
            } else if section == "global_shortcuts" {
                self.refresh_global_shortcuts_manual(ui.ctx());
            }
            self.section = section;
            self.search.clear();
        }
        if !keybinds_shown || finish {
            self.keybinds.reset();
        }
        if !global_shortcuts_shown || finish {
            self.global_shortcuts.reset();
        }
        if !environment_shown || finish {
            self.environment.reset();
        }
        self.answer_request(&ui.ctx().clone());
        self.confirm(&ui.ctx().clone());
        self.show_license(&ui.ctx().clone());
        self.ask_to_restore(&ui.ctx().clone());
        self.ask_to_remove_curve(&ui.ctx().clone());
        self.ask_for_curve_name(&ui.ctx().clone());
        self.ask_to_keep(&ui.ctx().clone());
        self.close(&ui.ctx().clone());
    }

    fn on_exit(&mut self, _gl: Option<&eframe::glow::Context>) {
        self.watcher.stop();
        self.finish_trial(None, Answer::Undo);
        self.end_previews(None);
        let _ = self.worker.finish();
    }
}

/// Restores platform clipboard shortcuts when `NativeOptions::clipboard_shortcuts` is off so text
/// fields keep Cut/Copy/Paste while the shortcut recorder receives raw `Ctrl+C/X/V` keys.
fn forward_clipboard_shortcuts(ctx: &egui::Context, raw_input: &mut egui::RawInput) {
    let mut requested_paste = false;
    raw_input.events.retain_mut(|event| {
        let egui::Event::Key {
            key,
            pressed: true,
            modifiers,
            ..
        } = *event
        else {
            return true;
        };
        if key == egui::Key::Cut || (modifiers.command_only() && key == egui::Key::X) {
            *event = egui::Event::Cut;
            true
        } else if key == egui::Key::Copy || (modifiers.command_only() && key == egui::Key::C) {
            *event = egui::Event::Copy;
            true
        } else if key == egui::Key::Paste || (modifiers.command_only() && key == egui::Key::V) {
            ctx.send_viewport_cmd(egui::ViewportCommand::RequestPaste);
            requested_paste = true;
            false
        } else {
            true
        }
    });
    if requested_paste {
        ctx.request_repaint();
    }
}

#[cfg(test)]
mod about_tests;
#[cfg(test)]
mod acceleration_tests;
#[cfg(test)]
mod actions;
#[cfg(test)]
mod animation_tests;
#[cfg(test)]
mod app_settings_tests;
#[cfg(test)]
mod color_picker;
#[cfg(test)]
mod config_path_tests;
#[cfg(test)]
mod corner_tests;
#[cfg(test)]
mod curve_menu_tests;
#[cfg(test)]
mod graphics_cards;
#[cfg(test)]
mod input_group_tests;
#[cfg(test)]
mod installed;
#[cfg(test)]
mod joined_section_tests;
#[cfg(test)]
mod live;
#[cfg(test)]
mod monitor_group_tests;
#[cfg(test)]
mod newer_umbriel;
#[cfg(test)]
mod page_group_tests;
#[cfg(test)]
mod restart_notice;
#[cfg(test)]
mod translation_tests;

/// Need Umbriel installed: `cargo test -- --ignored`. They never touch the user's folder, and
/// preview stays off so they never touch the running compositor.
#[cfg(test)]
mod tests {
    use std::fs;

    use eframe::egui::accesskit::Role;
    use egui_kittest::{
        Harness, Node,
        kittest::{NodeT, Queryable},
    };

    use super::*;

    const ORIGINAL: &str = "# note\n[appearance]\nprefer_no_csd = false\n";

    /// Replaces what the session that runs the tests has open or connected. Its window titles and
    /// shortcut descriptions can hold any text, even characters that no font of the app has.
    pub(super) fn made_up_session(app: &mut App) {
        app.open_windows = vec![OpenWindow {
            app_id: "org.example.Editor".into(),
            title: "Notes — Editor".into(),
        }];
        app.open_layers = vec![OpenLayer {
            namespace: "example-bar".into(),
            layer: "top".into(),
        }];
        app.input_devices = vec![InputDevice {
            name: "Example Touchpad".into(),
            kinds: input_devices::DeviceKinds {
                touchpad: true,
                ..Default::default()
            },
        }];
        app.reported_global_shortcuts.clear();
        app.global_shortcuts_unavailable = false;
    }

    fn harness(store: &Store) -> Harness<'static, App> {
        let store = store.clone();
        let mut ui = Harness::builder()
            .with_size([1000.0, 1400.0])
            .build_eframe(move |cc| {
                sidebar::install_icons(&cc.egui_ctx);
                let settings = settings(&store);
                App::new(
                    Umbriel::default(),
                    store,
                    settings,
                    false,
                    Text::new("en-US"),
                )
                .unwrap()
            });
        made_up_session(ui.state_mut());
        ui
    }

    /// In the temporary folder of the test, never the user's own.
    pub(super) fn settings(store: &Store) -> AppSettings {
        AppSettings::load(store.state_dir.with_file_name("app/settings.toml"))
    }

    fn setup() -> (tempfile::TempDir, Store) {
        let temp = tempfile::tempdir().unwrap();
        let store = Store {
            config_dir: temp.path().join("config"),
            state_dir: temp.path().join("state"),
        };
        fs::create_dir_all(&store.config_dir).unwrap();
        fs::write(store.root(), ORIGINAL).unwrap();
        (temp, store)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn set_up_edit_and_save() {
        let (_temp, store) = setup();
        let mut ui = harness(&store);
        ui.get_by_label("Back up and set up…").click();
        settle(&mut ui);
        ui.get_by_label("Back up and continue").click();
        settle(&mut ui);
        assert_eq!(store.status().unwrap(), Status::Managed);
        let backup = store.backups().unwrap().remove(0);
        assert_eq!(
            fs::read_to_string(backup.path.join("config.toml")).unwrap(),
            ORIGINAL
        );

        ui.get_by_label("Reset").click();
        ui.run();
        ui.get_by_label("Unsaved changes");
        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        assert!(!store.load().unwrap().owned.contains_key("appearance"));
        assert_eq!(store.status().unwrap(), Status::Managed);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn settings_show_name_and_description() {
        let (_temp, store) = setup();
        let mut ui = harness(&store);
        assert!(ui.query_all_by_label("Border thickness").next().is_some());
        ui.get_by_label("Thickness of the line around each window.");
        assert_eq!(named(&ui, "appearance.border_width").len(), 1);
        assert!(ui.query_by_label("appearance.border_width").is_none());
        ui.get_by_label("Graphics cards");
        assert!(ui.query_by_label("drm").is_none());

        // Search finds plain words and config paths.
        ui.state_mut().search = "pointer theme".into();
        ui.run();
        assert_eq!(named(&ui, "input.cursor.theme").len(), 1);
        ui.state_mut().search = "colors.accent_primary".into();
        ui.run();
        assert!(ui.query_all_by_label("Main accent color").next().is_some());
    }

    /// Runs every section in a language that marks translated text. Text without the mark was
    /// written in the code instead of the language files.
    #[test]
    #[ignore = "needs the umbriel binary"]
    fn no_text_is_hard_coded() {
        use crate::text::tests::{MARK, marked};

        let (_temp, store) = setup();
        let opened = store.clone();
        let mut ui = Harness::builder()
            .with_size([1000.0, 1400.0])
            .build_eframe(move |cc| {
                sidebar::install_icons(&cc.egui_ctx);
                let settings = settings(&opened);
                App::new(Umbriel::default(), opened, settings, false, marked()).unwrap()
            });
        made_up_session(ui.state_mut());
        ui.state_mut().show_made_up_update();
        ui.run();
        ui.get_by_label(&format!("{MARK}Dismiss"));
        let check = |ui: &Harness<'static, App>| {
            let schema = &ui.state().schema;
            for node in ui.root().children_recursive() {
                let node = node.accesskit_node();
                // Text the user typed or that comes from the configuration is not translated.
                if node.is_text_input() {
                    continue;
                }
                let Some(text) = node.label().filter(|t| t.chars().any(char::is_alphabetic)) else {
                    continue;
                };
                // Neither are the names of monitors.
                let monitors = &ui.state().monitors;
                if monitors.iter().any(|m| text == control::monitor_name(m)) {
                    continue;
                }
                // Nor those of keyboard layouts, nor of languages.
                if ["English (US)", "zz"].contains(&text.as_str())
                    || Text::languages().any(|(_, name)| text == name)
                {
                    continue;
                }
                // Nor addresses, the developer's name, the license and the notice.
                if about::is_untranslated(&text) {
                    continue;
                }
                let data =
                    schema.options.iter().any(|o| o.path == text) || text.starts_with(['/', '#']);
                assert!(data || text.contains(MARK), "not translated: {text}");
            }
        };
        check(&ui);
        ui.get_by_label(&format!("{MARK}Back up and set up…"))
            .click();
        settle(&mut ui);
        check(&ui);
        ui.get_by_label(&format!("{MARK}Back up and continue"))
            .click();
        settle(&mut ui);
        ui.state_mut().groups.open_all();
        for section in ui.state().pages.clone() {
            ui.state_mut().section = section;
            ui.run();
            check(&ui);
        }
        // Keyboard layouts, first with room for more and then without.
        ui.state_mut().search = "input.keyboard".into();
        for layout in ["us,zz", "us,zz,zz,zz"] {
            let path = ["input", "keyboard", "layout"].map(str::to_owned);
            value::set(&mut ui.state_mut().loaded.owned, &path, layout.into());
            ui.run();
            check(&ui);
            if let Some(add) = ui.query_by_label(&format!("{MARK}Add a keyboard layout")) {
                add.click();
                ui.run();
                check(&ui);
                ui.get_by_label(&format!("{MARK}Cancel")).click();
                ui.run();
            }
        }
        // The color picker.
        ui.state_mut().search = "colors.accent_primary".into();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::ColorWell).click();
        ui.run();
        ui.get_by_label(&format!("{MARK}Saturation and brightness"));
        check(&ui);
        ui.key_press(egui::Key::Escape);
        ui.run();
        // The menu of a curve, and the question for the name of a new one.
        let path = ["animation", "curve"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &path, "linear".into());
        ui.state_mut().search = "animation.curve".into();
        for entry in ["Create curve…", "Create spring…"] {
            ui.run();
            ui.get_by_role(egui::accesskit::Role::ComboBox).click();
            ui.run();
            check(&ui);
            ui.get_by_label(&format!("{MARK}{entry}")).click();
            ui.run();
            check(&ui);
            ui.get_by_label(&format!("{MARK}Cancel")).click();
        }
        ui.run();
        // The list of actions, and the arguments of some.
        ui.state_mut().search = "hot_corners.top_left.action".into();
        for action in ["spawn foot", "workspace-set-layout toggle", "nonsense"] {
            let path = ["hot_corners", "top_left", "action"].map(str::to_owned);
            value::set(&mut ui.state_mut().loaded.owned, &path, action.into());
            ui.run();
            check(&ui);
        }
        ui.get_by_role(egui::accesskit::Role::ComboBox).click();
        ui.run();
        check(&ui);
        ui.key_press(egui::Key::Escape);
        ui.state_mut().search.clear();
        ui.state_mut().loaded.owned.clear();
        ui.state_mut().section = sidebar::BACKUPS.into();
        ui.run();
        check(&ui);
        ui.get_by_label_contains("Restore the backup from").click();
        ui.run();
        ui.get_by_label(&format!("{MARK}{RESTORE}"));
        check(&ui);
        ui.get_by_label(&format!("{MARK}Cancel")).click();
        ui.run();
        ui.state_mut().section = sidebar::APP_SETTINGS.into();
        ui.run();
        check(&ui);
        ui.get_by_role(egui::accesskit::Role::ComboBox).click();
        ui.run();
        ui.get_by_label("English");
        check(&ui);
        ui.key_press(egui::Key::Escape);
        ui.run();
        ui.state_mut().section = sidebar::ABOUT.into();
        ui.run();
        check(&ui);
        ui.get_by_label(&format!("{MARK}Read the Apache License 2.0"))
            .click();
        ui.run();
        ui.get_by_label(&format!("{MARK}Close"));
        check(&ui);
        ui.key_press(egui::Key::Escape);
        ui.run();
        assert!(!close_window(&mut ui));
        ui.get_by_label(&format!("{MARK}{QUESTION}"));
        check(&ui);
        ui.get_by_label(&format!("{MARK}Stay")).click();
        ui.run();
        set_scale(&mut ui);
        ui.get_by_label(&format!("{MARK}Save")).click();
        settle(&mut ui);
        ui.get_by_label(&format!("{MARK}{KEEP}"));
        check(&ui);
    }

    pub(super) fn managed(config: &str) -> (tempfile::TempDir, Store, Harness<'static, App>) {
        let (temp, store) = setup();
        fs::write(store.root(), config).unwrap();
        let umbriel = Umbriel::default();
        let sections = umbriel.schema().unwrap().sections();
        store
            .take_over(&store.plan(&sections, &umbriel).unwrap())
            .unwrap();
        let mut ui = harness(&store);
        ui.state_mut().monitors = vec![monitor("DP-1", 0), monitor("DP-2", 1920)];
        (temp, store, ui)
    }

    pub(super) fn monitor(name: &str, x: i64) -> Monitor {
        serde_json::from_value(serde_json::json!({
            "name": name, "config_name": format!("Acme {name}"), "scale": 1.0,
            "transform": "normal", "position": { "x": x, "y": 0 },
            "modes": [{ "width": 1920, "height": 1080, "refresh_mhz": 60000, "current": true }],
        }))
        .unwrap()
    }

    fn button(pos: egui::Pos2, pressed: bool) -> egui::Event {
        egui::Event::PointerButton {
            pos,
            button: egui::PointerButton::Primary,
            pressed,
            modifiers: egui::Modifiers::default(),
        }
    }

    fn drag(ui: &mut Harness<'static, App>, from: egui::Pos2, by: egui::Vec2) {
        hold(ui, from, by);
        ui.event(button(from + by, false));
        ui.run();
    }

    /// Drags without letting go.
    fn hold(ui: &mut Harness<'static, App>, from: egui::Pos2, by: egui::Vec2) {
        ui.event(egui::Event::PointerMoved(from));
        ui.event(button(from, true));
        ui.step();
        for part in 1..=4 {
            ui.event(egui::Event::PointerMoved(from + by * (part as f32 / 4.0)));
            ui.step();
        }
    }

    /// The names of the settings with this config path, which says so to screen readers.
    pub(super) fn named<'a>(ui: &'a Harness<'static, App>, path: &str) -> Vec<Node<'a>> {
        let is_name = |node: &Node<'_>| {
            let node = node.accesskit_node();
            node.data().role() == Role::Label && node.data().description() == Some(path)
        };
        ui.root().children_recursive().filter(is_name).collect()
    }

    pub(super) fn owned(ui: &Harness<'static, App>, path: &[&str]) -> Option<Value> {
        let path: Vec<_> = path.iter().map(|key| (*key).to_owned()).collect();
        value::get(&ui.state().loaded.owned, &path).cloned()
    }

    /// Asks the window to close, as the compositor does, and follows what eframe would do.
    /// Returns whether the window closed.
    pub(super) fn close_window(ui: &mut Harness<'static, App>) -> bool {
        request_close(ui);
        closes(ui)
    }

    fn request_close(ui: &mut Harness<'static, App>) {
        let viewports = &mut ui.input_mut().viewports;
        let root = viewports.entry(egui::ViewportId::ROOT).or_default();
        root.events.push(egui::ViewportEvent::Close);
    }

    /// Waits for background `umbriel` commands to finish and processes their results.
    pub(super) fn settle(ui: &mut Harness<'static, App>) {
        ui.step();
        let start = std::time::Instant::now();
        while ui.state().worker.is_busy() {
            assert!(
                start.elapsed() < Duration::from_secs(10),
                "worker did not finish"
            );
            std::thread::sleep(Duration::from_millis(5));
            ui.step();
        }
        ui.run();
    }

    /// Whether the window closes once everything that was clicked or requested is handled.
    pub(super) fn closes(ui: &mut Harness<'static, App>) -> bool {
        let start = std::time::Instant::now();
        let mut idle_steps = 0;
        while idle_steps < 8 {
            if ui.state().worker.is_busy() {
                assert!(
                    start.elapsed() < Duration::from_secs(10),
                    "worker did not finish"
                );
                std::thread::sleep(Duration::from_millis(5));
            } else {
                idle_steps += 1;
            }
            let requested = ui.input().viewport().close_requested();
            ui.step();
            let commands = &ui.output().viewport_output[&egui::ViewportId::ROOT].commands;
            let sent = |command| commands.contains(&command);
            if requested && !sent(egui::ViewportCommand::CancelClose) {
                return true;
            }
            if sent(egui::ViewportCommand::Close) {
                request_close(ui);
            }
        }
        false
    }

    const QUESTION: &str = "You have unsaved changes";

    /// A managed configuration with the gap changed from 3 to 9, but not saved.
    fn changed() -> (tempfile::TempDir, Store, Harness<'static, App>) {
        let (temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        let path = ["layout", "gap"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &path, 9.into());
        ui.run();
        (temp, store, ui)
    }

    fn saved_gap(store: &Store) -> Value {
        store.load().unwrap().owned["layout"]["gap"].clone()
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_closing_without_changes_does_not_ask() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        assert!(close_window(&mut ui));
        assert!(ui.query_by_label(QUESTION).is_none());

        // Neither does a field that was only entered.
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::SpinButton).click();
        ui.run();
        assert!(close_window(&mut ui));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_closing_before_setup_does_not_ask() {
        let (_temp, store) = setup();
        assert!(close_window(&mut harness(&store)));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_closing_with_changes_asks_and_save_keeps_them() {
        let (_temp, store, mut ui) = changed();
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        // Asking to close again is no answer.
        assert!(!close_window(&mut ui));
        assert_eq!(saved_gap(&store), 3.into());

        ui.get_by_label("Save and close").click();
        assert!(closes(&mut ui));
        assert_eq!(saved_gap(&store), 9.into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_discard_closes_without_saving() {
        let (_temp, store, mut ui) = changed();
        assert!(!close_window(&mut ui));
        ui.get_by_label("Discard and close").click();
        assert!(closes(&mut ui));
        assert_eq!(saved_gap(&store), 3.into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_stay_keeps_the_window_and_the_changes() {
        let (_temp, store, mut ui) = changed();
        for escape in [false, true] {
            assert!(!close_window(&mut ui));
            if escape {
                ui.key_press(egui::Key::Escape);
            } else {
                ui.get_by_label("Stay").click();
            }
            assert!(!closes(&mut ui));
            assert!(ui.query_by_label(QUESTION).is_none());
            assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
            assert_eq!(saved_gap(&store), 3.into());
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_failed_save_keeps_the_window_open_with_the_reason() {
        let (_temp, store, mut ui) = changed();
        let edited = store.config_dir.join("sections/layout.toml");
        fs::write(&edited, "[layout]\ngap = 5\n").unwrap();
        assert!(!close_window(&mut ui));
        ui.get_by_label("Save and close").click();
        assert!(!closes(&mut ui));
        assert!(ui.query_by_label(QUESTION).is_none());
        ui.get_by_label("Not saved. Changed outside the app: sections/layout.toml");
        ui.get_by_label("Unsaved changes");
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
        assert_eq!(saved_gap(&store), 5.into());

        // The next attempt asks again.
        assert!(!close_window(&mut ui));
        ui.get_by_label("Discard and close").click();
        assert!(closes(&mut ui));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_an_edit_in_progress_counts_as_a_change() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::SpinButton).click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("9".into()));
        ui.run();
        assert!(!ui.state().dirty());
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        ui.get_by_label("Save and close").click();
        assert!(closes(&mut ui));
        assert_eq!(saved_gap(&store), 9.into());
    }

    /// The new section replaces the rows in the same frame in which the click ends.
    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_an_edit_left_for_another_section_is_not_lost() {
        let (_temp, _store, mut ui) = managed("[appearance]\nborder_width = 3\n");
        ui.get_all_by_role(egui::accesskit::Role::SpinButton)
            .next()
            .unwrap()
            .click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("1".into()));
        ui.run();
        ui.get_by_label("Graphics cards").click();
        ui.run();
        assert_eq!(ui.state().section, "drm");
        assert!(ui.state().dirty());
        assert!(!close_window(&mut ui));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_an_edit_left_for_another_monitor_is_not_lost() {
        // Chosen by its name below the picture, or by dragging it in the picture.
        for by_name in [true, false] {
            let (_temp, _store, mut ui) = managed("[output.DP-1]\nposition = [0, 0]\n");
            ui.state_mut().section = "output".into();
            ui.run();
            let x = ui
                .get_all_by_role(egui::accesskit::Role::SpinButton)
                .find(|n| n.value().is_some_and(|v| v.starts_with("X ")))
                .unwrap();
            x.click();
            ui.run();
            ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            ui.event(egui::Event::Text("40".into()));
            ui.run();
            assert!(!ui.state().dirty());
            let mut places: Vec<_> = ui.get_all_by_label("DP-2").collect();
            places.sort_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
            if by_name {
                places.last().unwrap().click();
                ui.run();
            } else {
                let start = places[0].rect().center();
                drag(&mut ui, start, egui::vec2(12.0, 0.0));
            }
            assert_eq!(ui.state().monitor, 1);
            let position = owned(&ui, &["output", "DP-1", "position"]);
            assert_eq!(position, Some(vec![40_i64, 0].into()));
            assert!(!close_window(&mut ui));
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_a_monitor_still_being_dragged_counts_as_a_change() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().section = "output".into();
        ui.run();
        let start = ui.get_all_by_label("DP-2").next().unwrap().rect().center();
        let by = egui::vec2(0.0, 90.0);
        hold(&mut ui, start, by);
        assert!(!ui.state().dirty());
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        let path = ["output", "DP-2", "position"];
        let dropped = owned(&ui, &path).unwrap();
        assert_ne!(dropped, vec![1920_i64, 0].into());
        // The other one is pinned too, as after a drop.
        let other = owned(&ui, &["output", "DP-1", "position"]);
        assert_eq!(other, Some(vec![0_i64, 0].into()));

        // The drag is over, so the pointer moves nothing behind the question.
        let end = start + by + egui::vec2(-150.0, 60.0);
        ui.event(egui::Event::PointerMoved(end));
        ui.run();
        ui.event(button(end, false));
        ui.run();
        assert_eq!(owned(&ui, &path), Some(dropped.clone()));

        ui.get_by_label("Save and close").click();
        assert!(!closes(&mut ui));
        ui.get_by_label("Keep changes").click();
        assert!(closes(&mut ui));
        let saved = store.load().unwrap().owned;
        assert_eq!(saved["output"]["DP-2"]["position"], dropped);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_a_monitor_dragged_back_does_not_ask() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().section = "output".into();
        ui.run();
        let start = ui.get_all_by_label("DP-2").next().unwrap().rect().center();
        hold(&mut ui, start, egui::vec2(0.0, 90.0));
        for _ in 0..2 {
            ui.event(egui::Event::PointerMoved(start));
            ui.step();
        }
        assert!(close_window(&mut ui));
        assert!(!ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_a_slider_still_being_dragged_counts_as_a_change() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        let slider = ui.get_by_role(egui::accesskit::Role::Slider).rect();
        hold(&mut ui, slider.center(), egui::vec2(20.0, 0.0));
        assert!(!ui.state().dirty());
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        let gap = owned(&ui, &["layout", "gap"]);
        assert_ne!(gap, Some(3.into()));

        ui.event(egui::Event::PointerMoved(
            slider.center() + egui::vec2(-40.0, 0.0),
        ));
        ui.run();
        assert_eq!(owned(&ui, &["layout", "gap"]), gap);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe02_closing_a_hidden_window_waits_for_an_answer() {
        let (_temp, _store, mut ui) = changed();
        // eframe calls only `logic` then, without a pass of its own.
        let mut input = egui::RawInput::default();
        let root = input.viewports.entry(egui::ViewportId::ROOT).or_default();
        root.minimized = Some(true);
        root.events.push(egui::ViewportEvent::Close);
        let ctx = ui.ctx.clone();
        let output = ctx.run_logic(&input, |ctx| {
            eframe::App::logic(ui.state_mut(), ctx, &mut eframe::Frame::_new_kittest());
        });
        assert!(
            output.viewport_commands[&egui::ViewportId::ROOT]
                .contains(&egui::ViewportCommand::CancelClose)
        );
        ui.run();
        ui.get_by_label(QUESTION);
    }

    const KEEP: &str = "Keep these changes?";
    const UNDONE: &str = "Undone. Your previous settings are back.";

    fn set_scale(ui: &mut Harness<'static, App>) {
        let path = ["output", "DP-1", "scale"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &path, 2.0.into());
        ui.run();
    }

    fn saved_scale(store: &Store) -> Option<f64> {
        let path = ["output", "DP-1", "scale"].map(str::to_owned);
        value::get(&store.load().unwrap().owned, &path).and_then(number)
    }

    /// A managed configuration with the scale of a monitor changed from 1 to 2 and saved.
    fn saved_monitor_change(
        patience: Duration,
    ) -> (tempfile::TempDir, Store, Harness<'static, App>) {
        let (temp, store, mut ui) = managed("[output.DP-1]\nscale = 1.0\n");
        ui.state_mut().patience = patience;
        set_scale(&mut ui);
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(saved_scale(&store), Some(2.0));
        (temp, store, ui)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_saving_a_monitor_change_asks_and_counts_down() {
        let (_temp, store, mut ui) = saved_monitor_change(PATIENCE);
        ui.get_by_label(KEEP);
        ui.get_by_label("Undo");
        let seconds = |ui: &Harness<'static, App>| {
            let shown = |count: &u64| {
                let text = ui
                    .state()
                    .text
                    .with("keep-countdown", &[("count", &count.to_string())]);
                ui.query_by_label(&text).is_some()
            };
            (1..=15).find(shown).expect("a countdown")
        };
        let first = seconds(&ui);
        assert!((13..=15).contains(&first), "{first}");
        std::thread::sleep(Duration::from_millis(1100));
        ui.run();
        assert!(seconds(&ui) < first);

        // Neither Escape nor a click beside the dialog is an answer.
        ui.key_press(egui::Key::Escape);
        ui.run();
        let corner = egui::pos2(990.0, 1390.0);
        ui.event(egui::Event::PointerMoved(corner));
        ui.event(button(corner, true));
        ui.event(button(corner, false));
        ui.run();
        ui.get_by_label(KEEP);

        ui.get_by_label("Keep changes").click();
        ui.run();
        assert!(ui.query_by_label(KEEP).is_none());
        assert_eq!(saved_scale(&store), Some(2.0));
        assert_eq!(store.status().unwrap(), Status::Managed);
        assert!(close_window(&mut ui));
        eframe::App::on_exit(ui.state_mut(), None);
        assert_eq!(saved_scale(&store), Some(2.0));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_undo_restores_everything_that_was_saved() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n[output.DP-1]\nscale = 1.0\n");
        let gap = ["layout", "gap"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &gap, 9.into());
        set_scale(&mut ui);
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(saved_gap(&store), 9.into());
        ui.get_by_label("Undo").click();
        ui.run();
        ui.get_by_label(UNDONE);
        assert!(ui.query_by_label(KEEP).is_none());
        assert_eq!(saved_gap(&store), 3.into());
        assert_eq!(saved_scale(&store), Some(1.0));
        assert_eq!(store.status().unwrap(), Status::Managed);
        // The controls show the restored values, with nothing left to save.
        assert!(!ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(3.into()));
    }

    /// Waits for the files, as nothing else shows that the time ran out while no frame is drawn.
    fn wait_for_scale(store: &Store, expected: Option<f64>) {
        let start = std::time::Instant::now();
        // Between two files being written, the folder counts as changed.
        while store.status().unwrap() != Status::Managed || saved_scale(store) != expected {
            assert!(start.elapsed() < Duration::from_secs(10), "not undone");
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_no_answer_restores_the_files_without_drawing_a_frame() {
        let (_temp, store, mut ui) = saved_monitor_change(Duration::from_millis(1500));
        ui.get_by_label(KEEP);
        wait_for_scale(&store, Some(1.0));
        // The dialog is still on the screen. An answer now is too late.
        ui.get_by_label("Keep changes").click();
        ui.run();
        ui.get_by_label(UNDONE);
        assert!(ui.query_by_label(KEEP).is_none());
        assert_eq!(saved_scale(&store), Some(1.0));
        assert!(!ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_closing_the_app_restores_the_files() {
        let (_temp, store, mut ui) = saved_monitor_change(PATIENCE);
        assert!(close_window(&mut ui));
        assert_eq!(saved_scale(&store), Some(1.0));

        // The app can also end without the window being asked to close.
        let (_temp, store, mut ui) = saved_monitor_change(PATIENCE);
        eframe::App::on_exit(ui.state_mut(), None);
        assert_eq!(saved_scale(&store), Some(1.0));

        let (_temp, store, ui) = saved_monitor_change(PATIENCE);
        drop(ui);
        assert_eq!(saved_scale(&store), Some(1.0));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_save_and_close_waits_for_the_answer() {
        for (answer, scale) in [("Keep changes", 2.0), ("Undo", 1.0)] {
            let (_temp, store, mut ui) = managed("[output.DP-1]\nscale = 1.0\n");
            set_scale(&mut ui);
            assert!(!close_window(&mut ui));
            ui.get_by_label("Save and close").click();
            assert!(!closes(&mut ui));
            assert!(ui.query_by_label(QUESTION).is_none());
            ui.get_by_label(answer).click();
            // After an undo the window stays and says so.
            assert_eq!(closes(&mut ui), answer == "Keep changes");
            assert_eq!(saved_scale(&store), Some(scale));
            if answer == "Undo" {
                ui.get_by_label(UNDONE);
                assert!(close_window(&mut ui));
            }
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_a_failed_undo_keeps_the_window_open_with_the_reason() {
        let (_temp, store, mut ui) = saved_monitor_change(PATIENCE);
        let edited = store.config_dir.join("sections/layout.toml");
        fs::write(&edited, "[layout]\ngap = 5\n").unwrap();
        assert!(!close_window(&mut ui));
        ui.get_by_label(
            "Could not undo the saved changes. Changed outside the app: sections/layout.toml",
        );
        assert_eq!(saved_gap(&store), 5.into());
        assert!(close_window(&mut ui));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe03_other_changes_do_not_ask() {
        // Not even when a monitor is configured, but was not changed.
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n[output.DP-1]\nscale = 1.0\n");
        let gap = ["layout", "gap"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &gap, 9.into());
        ui.run();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        assert!(ui.query_by_label(KEEP).is_none());
        assert!(close_window(&mut ui));
        assert_eq!(saved_gap(&store), 9.into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn dragging_a_monitor_moves_it_and_saves() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().section = "output".into();
        ui.run();
        // Drag the right monitor to roughly below the left one.
        let start = ui.get_all_by_label("DP-2").next().unwrap().rect();
        let left = ui.get_all_by_label("DP-1").next().unwrap().rect();
        let to = left.center() + egui::vec2(4.0, left.height() + 5.0);
        drag(&mut ui, start.center(), to - start.center());

        let position = |x: i64, y: i64| Some(Value::from(vec![x, y]));
        assert_eq!(
            owned(&ui, &["output", "DP-2", "position"]),
            position(0, 1080)
        );
        // The other one is pinned too, so that Umbriel does not place it by itself.
        assert_eq!(owned(&ui, &["output", "DP-1", "position"]), position(0, 0));
        assert!(ui.state().previewed.is_empty());

        ui.get_by_label("Save").click();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        ui.get_by_label("Keep changes").click();
        ui.run();
        let saved = store.load().unwrap().owned;
        assert_eq!(
            saved["output"]["DP-2"]["position"],
            vec![0_i64, 1080].into()
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn dragging_a_slider_saves_a_rounded_value_in_range() {
        let (_temp, store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "appearance.drag_opacity".into();
        ui.run();
        let slider = ui.get_by_role(egui::accesskit::Role::Slider).rect();
        drag(&mut ui, slider.center(), egui::vec2(-20.0, 0.0));
        let value = owned(&ui, &["appearance", "drag_opacity"])
            .unwrap()
            .as_float()
            .unwrap();
        assert!((0.3..0.45).contains(&value), "{value}");
        assert_eq!(value, (value * 1000.0).round() / 1000.0);
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert_eq!(
            store.load().unwrap().owned["appearance"]["drag_opacity"],
            value.into()
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn automatic_numbers_have_a_checkbox() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "appearance.tab_bar.gap".into();
        ui.run();
        assert!(ui.query_by_role(egui::accesskit::Role::Slider).is_none());
        ui.get_by_label("Automatic").click();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::Slider);
        assert_eq!(
            owned(&ui, &["appearance", "tab_bar", "gap"]),
            Some(Value::Integer(8))
        );
        ui.get_by_label("Automatic").click();
        ui.run();
        assert_eq!(
            owned(&ui, &["appearance", "tab_bar", "gap"]),
            Some(Value::Integer(-1))
        );
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn buttons_can_be_left_out_and_reordered() {
        let (_temp, _store, mut ui) = managed("[layout]\ngap = 3\n");
        ui.state_mut().search = "appearance.title_bar.buttons".into();
        ui.run();
        let buttons = ["appearance", "title_bar", "buttons"];
        ui.get_by_label("Maximize").click();
        ui.run();
        assert_eq!(owned(&ui, &buttons), Some(vec!["minimize", "close"].into()));
        ui.get_by_label("Move up").click();
        ui.run();
        assert_eq!(owned(&ui, &buttons), Some(vec!["close", "minimize"].into()));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn one_scroll_direction_keeps_the_other() {
        let (_temp, _store, ui) = managed("[input.mouse]\nscroll_factor = 2.0\n");
        let path = ["input", "mouse", "scroll_factor", "vertical"].map(str::to_owned);
        let (parent, both) = ui.state().keep_sibling(&path, Some(Value::Float(0.5)));
        assert_eq!(parent, path[..3]);
        let expected: Table = "horizontal = 2.0\nvertical = 0.5".parse().unwrap();
        assert_eq!(both, Some(expected.into()));
    }

    /// "Set" and the first step of every control must produce something Umbriel accepts.
    #[test]
    #[ignore = "needs the umbriel binary"]
    fn starting_values_are_valid() {
        let (_temp, store, ui) = managed("[layout]\ngap = 3\n");
        let app = ui.state();
        let mut values = Table::new();
        for opt in app.schema.editable().filter(|o| control::kind(o).is_some()) {
            // These two are tables or numbers with the same place, covered by their directions.
            if !opt.path.ends_with(".scroll_factor") {
                value::set(&mut values, &opt.segments(), control::initial(opt));
            }
        }
        for opt in app
            .schema
            .per_monitor()
            .filter(|o| control::kind(o).is_some())
        {
            let mut path = opt.segments();
            path[1] = "DP-1".into();
            // The app offers the current mode, and a minimum excludes a fixed number.
            if opt.path != "output.<name>.mode" {
                value::set(&mut values, &path, control::initial(opt));
            }
        }
        if let Err(error) = store.save(&values, &[], &[], &app.sections, &app.umbriel) {
            panic!("{}", app.text.error(&error));
        }
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn cancelling_setup_changes_nothing() {
        let (_temp, store) = setup();
        let mut ui = harness(&store);
        ui.get_by_label("Back up and set up…").click();
        settle(&mut ui);
        ui.get_by_label("Cancel").click();
        ui.run();
        assert_eq!(fs::read_to_string(store.root()).unwrap(), ORIGINAL);
        assert!(!store.state_dir.join("backups").exists());
    }

    const RESTORE: &str = "Restore this backup?";

    fn date(backup: &Backup) -> String {
        backup.created.strftime("%Y-%m-%d, %H:%M:%S").to_string()
    }

    /// Opens the page of backups and asks to restore one of them.
    fn ask_to_restore(ui: &mut Harness<'static, App>, backup: &Backup) {
        ui.get_by_label("Backups").click();
        ui.run();
        ui.get_by_label(&format!("Restore the backup from {}", date(backup)))
            .click();
        ui.run();
        ui.get_by_label(RESTORE);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_backups_are_listed_newest_first() {
        let (_temp, store) = setup();
        let mut ui = harness(&store);
        ui.get_by_label("Backups").click();
        ui.run();
        ui.get_by_label_contains("There are no backups yet.");

        for name in ["2025-01-02_03-04-05", "2026-01-02_03-04-05"] {
            fs::create_dir_all(store.state_dir.join("backups").join(name)).unwrap();
        }
        ui.run();
        let top = |label| ui.get_by_label(label).rect().top();
        assert!(top("2026-01-02, 03:04:05") < top("2025-01-02, 03:04:05"));
        ui.get_by_label("Restore the backup from 2025-01-02, 03:04:05");

        // Searching and choosing a section leave the page.
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        assert!(ui.query_by_label("2026-01-02, 03:04:05").is_none());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_restoring_asks_brings_the_files_back_and_offers_setup() {
        let (_temp, store, mut ui) = changed();
        let original = store.backups().unwrap().remove(0);
        for escape in [false, true] {
            ask_to_restore(&mut ui, &original);
            ui.get_by_label("Your unsaved changes will be lost.");
            if escape {
                ui.key_press(egui::Key::Escape);
            } else {
                ui.get_by_label("Cancel").click();
            }
            ui.run();
            assert!(ui.query_by_label(RESTORE).is_none());
            assert_eq!(store.status().unwrap(), Status::Managed);
            assert_eq!(store.backups().unwrap().len(), 1);
            assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
        }

        ask_to_restore(&mut ui, &original);
        ui.get_by_label("Back up and restore").click();
        ui.run();
        assert_eq!(
            fs::read_to_string(store.root()).unwrap(),
            "[layout]\ngap = 3\n"
        );
        assert!(!store.config_dir.join("sections").exists());
        let backups = store.backups().unwrap();
        assert_eq!(backups.len(), 2);
        let replaced = backups.iter().find(|b| **b != original).unwrap();
        assert!(replaced.path.join("sections/layout.toml").exists());
        ui.get_by_label(&format!(
            "The backup is restored. The files from before are backed up in {}",
            replaced.path.display()
        ));
        assert!(!ui.state().dirty());

        ui.get_by_label("Back up and set up…").click();
        settle(&mut ui);
        ui.get_by_label("Back up and continue").click();
        settle(&mut ui);
        assert_eq!(store.status().unwrap(), Status::Managed);
        assert_eq!(saved_gap(&store), 3.into());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_failed_restore_shows_the_reason_and_keeps_changes() {
        let (_temp, store, mut ui) = changed();
        let original = store.backups().unwrap().remove(0);
        ask_to_restore(&mut ui, &original);
        fs::remove_dir_all(&original.path).unwrap();
        ui.get_by_label("Back up and restore").click();
        ui.run();
        ui.get_by_label_contains("Could not restore the backup.");
        assert_eq!(store.status().unwrap(), Status::Managed);
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_a_backup_that_cannot_be_read_is_still_restored() {
        let (_temp, store, mut ui) = changed();
        let original = store.backups().unwrap().remove(0);
        fs::write(original.path.join("config.toml"), "broken").unwrap();
        ask_to_restore(&mut ui, &original);
        ui.get_by_label("Back up and restore").click();
        ui.run();
        ui.get_by_label_contains("The backup is restored, but the app cannot read it.");
        assert_eq!(fs::read_to_string(store.root()).unwrap(), "broken");
        ui.get_by_label("Back up and set up…");
        assert!(!ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe04_closing_comes_before_an_open_restore_question() {
        let (_temp, store, mut ui) = changed();
        let original = store.backups().unwrap().remove(0);
        ask_to_restore(&mut ui, &original);
        assert!(!close_window(&mut ui));
        ui.get_by_label(QUESTION);
        assert!(ui.query_by_label(RESTORE).is_none());
        ui.get_by_label("Stay").click();
        ui.run();
        ui.get_by_label(RESTORE);
        assert_eq!(store.backups().unwrap().len(), 1);
    }

    /// Creates a wrapper script around the real `umbriel` binary that runs `body` first.
    pub(super) fn wrapped_umbriel(
        temp: &tempfile::TempDir,
        body: &str,
        timeout: Duration,
    ) -> Umbriel {
        let real = std::env::split_paths(&std::env::var_os("PATH").unwrap())
            .map(|folder| folder.join("umbriel"))
            .find(|path| path.is_file())
            .expect("umbriel is installed");
        let contents = format!(
            "#!/bin/sh\nREAL=\"{}\"\n{body}\nexec \"$REAL\" \"$@\"\n",
            real.display()
        );
        scripted_umbriel(temp, &contents, timeout)
    }

    /// Runs this script in place of `umbriel`.
    pub(super) fn scripted_umbriel(
        temp: &tempfile::TempDir,
        contents: &str,
        timeout: Duration,
    ) -> Umbriel {
        let script = temp.path().join("fake-umbriel");
        // Another process writes the script. If this one did, a command started by a test running at
        // the same time could inherit the open file, and running it would fail with "Text file busy".
        let source = temp.path().join("fake-umbriel.source");
        fs::write(&source, contents).unwrap();
        let status = std::process::Command::new("install")
            .args(["-m", "755"])
            .args([&source, &script])
            .status()
            .unwrap();
        assert!(status.success());
        let path_env = std::env::var_os("PATH").unwrap_or_default();
        Umbriel::isolated(script, vec![("PATH".into(), path_env)]).with_timeout(timeout)
    }

    pub(super) fn managed_with(
        temp: &tempfile::TempDir,
        config: &str,
        umbriel: Umbriel,
        preview: bool,
    ) -> (Store, Harness<'static, App>) {
        let store = Store {
            config_dir: temp.path().join("config"),
            state_dir: temp.path().join("state"),
        };
        fs::create_dir_all(&store.config_dir).unwrap();
        fs::write(store.root(), config).unwrap();
        let real = Umbriel::default();
        let sections = real.schema().unwrap().sections();
        store
            .take_over(&store.plan(&sections, &real).unwrap())
            .unwrap();
        let opened = store.clone();
        let mut ui = Harness::builder()
            .with_size([1000.0, 1400.0])
            .build_eframe(move |cc| {
                sidebar::install_icons(&cc.egui_ctx);
                let settings = settings(&opened);
                App::new(umbriel, opened, settings, preview, Text::new("en-US")).unwrap()
            });
        ui.state_mut().monitors = vec![monitor("DP-1", 0)];
        (store, ui)
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe06_window_keeps_drawing_while_command_runs() {
        let temp = tempfile::tempdir().unwrap();
        let started = temp.path().join("started");
        let release = temp.path().join("release");
        let body = format!(
            "if [ \"$1\" = config ] && [ \"$2\" = set ]; then\n\
               : > \"{}\"\n\
               while [ ! -f \"{}\" ]; do sleep 0.01; done\n\
               exit 0\n\
             fi",
            started.display(),
            release.display(),
        );
        let umbriel = wrapped_umbriel(&temp, &body, Duration::from_secs(5));
        let (_store, mut ui) = managed_with(&temp, "[layout]\ngap = 3\n", umbriel, true);

        // Trigger a live preview edit via the UI.
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::SpinButton).click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("17".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.step();

        // Wait until the background `umbriel config set` process is actively running.
        let wait = std::time::Instant::now();
        while !started.exists() {
            assert!(
                wait.elapsed() < Duration::from_secs(5),
                "command did not start"
            );
            std::thread::sleep(Duration::from_millis(5));
        }

        // While the command is blocked, the window keeps drawing and responding to input.
        assert!(ui.state().worker.is_busy());
        let draw_start = std::time::Instant::now();
        ui.get_by_label("Graphics cards").click();
        for _ in 0..5 {
            ui.step();
        }
        assert!(draw_start.elapsed() < Duration::from_secs(1));
        assert_eq!(ui.state().section, "drm");
        assert!(ui.state().worker.is_busy());

        // Release the blocked command and verify it finishes cleanly.
        fs::write(&release, "").unwrap();
        settle(&mut ui);
        assert!(!ui.state().worker.is_busy());
        assert_eq!(ui.state().message, "");
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(17.into()));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe06_stuck_command_ends_after_time_limit_with_message() {
        let temp = tempfile::tempdir().unwrap();
        let body = "if [ \"$1\" = config ] && { [ \"$2\" = set ] || [ \"$2\" = validate ]; }; then\n\
                      exec sleep 30\n\
                    fi";
        let umbriel = wrapped_umbriel(&temp, body, Duration::from_millis(200));
        let (_store, mut ui) = managed_with(&temp, "[layout]\ngap = 3\n", umbriel, true);

        // 1. A stuck preview ends after the time limit, shows a message, and undoes the edit.
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::SpinButton).click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("17".into()));
        ui.run();
        let start = std::time::Instant::now();
        ui.key_press(egui::Key::Enter);
        settle(&mut ui);
        assert!(start.elapsed() < Duration::from_secs(3));
        ui.get_by_label_contains("Umbriel did not answer in time.");
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(3.into()));
        assert!(!ui.state().dirty());
        assert!(ui.state().previewed.is_empty());

        // 2. A stuck save ends after the time limit, shows a message, and keeps unsaved changes.
        let path = ["output", "DP-1", "scale"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &path, 2.0.into());
        ui.run();
        let start = std::time::Instant::now();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(start.elapsed() < Duration::from_secs(3));
        ui.get_by_label("Not saved. Umbriel did not answer in time.");
        assert!(ui.state().dirty());
        assert!(!ui.state().saving);
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe06_previews_are_applied_in_order() {
        let temp = tempfile::tempdir().unwrap();
        let log = temp.path().join("order.log");
        // Make earlier previews slower than later ones; an unordered runner would apply them
        // backwards, while a FIFO queue applies 11, then 12, then 13.
        let body = format!(
            "if [ \"$1\" = config ] && [ \"$2\" = set ]; then\n\
               case \"$4\" in\n\
                 11) sleep 0.12 ;;\n\
                 12) sleep 0.05 ;;\n\
               esac\n\
               printf '%s\\n' \"$4\" >> \"{}\"\n\
               exit 0\n\
             fi",
            log.display(),
        );
        let umbriel = wrapped_umbriel(&temp, &body, Duration::from_secs(5));
        let (_store, mut ui) = managed_with(&temp, "[layout]\ngap = 3\n", umbriel, true);

        ui.state_mut().search = "layout.gap".into();
        ui.run();
        for value in ["11", "12", "13"] {
            ui.get_by_role(egui::accesskit::Role::SpinButton).click();
            ui.step();
            ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            ui.event(egui::Event::Text(value.into()));
            ui.step();
            ui.key_press(egui::Key::Enter);
            ui.step();
        }
        settle(&mut ui);
        assert_eq!(ui.state().message, "");
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(13.into()));
        assert_eq!(fs::read_to_string(&log).unwrap(), "11\n12\n13\n");
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe06_edits_and_restore_are_disabled_while_saving() {
        let temp = tempfile::tempdir().unwrap();
        let started = temp.path().join("validate-started");
        let release = temp.path().join("validate-release");
        let body = format!(
            "if [ \"$1\" = config ] && [ \"$2\" = set ]; then\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = config ] && [ \"$2\" = unset ]; then\n\
               exit 0\n\
             fi\n\
             if [ \"$1\" = config ] && [ \"$2\" = validate ]; then\n\
               : > \"{}\"\n\
               while [ ! -f \"{}\" ]; do sleep 0.01; done\n\
             fi",
            started.display(),
            release.display(),
        );
        let umbriel = wrapped_umbriel(&temp, &body, Duration::from_secs(5));
        let (store, mut ui) = managed_with(&temp, "[layout]\ngap = 3\n", umbriel, true);
        let original = store.backups().unwrap().remove(0);

        // Apply one previewed edit and start an async Save.
        ui.state_mut().search = "layout.gap".into();
        ui.run();
        ui.get_by_role(egui::accesskit::Role::SpinButton).click();
        ui.run();
        ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
        ui.event(egui::Event::Text("10".into()));
        ui.run();
        ui.key_press(egui::Key::Enter);
        settle(&mut ui);
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(10.into()));
        assert!(
            ui.state()
                .previewed
                .contains(&vec!["layout".to_owned(), "gap".to_owned()])
        );

        ui.get_by_label("Save").click();
        ui.step();

        let wait = std::time::Instant::now();
        while !started.exists() {
            assert!(
                wait.elapsed() < Duration::from_secs(5),
                "save validation did not start"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(ui.state().saving);
        assert!(!ui.state().editable());

        // Setting controls are disabled while saving; clicking Reset or editing has no effect.
        ui.get_by_label("Reset").click();
        ui.step();
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(10.into()));

        // Backup restore is also disabled while saving so it cannot race with Store::save.
        ui.state_mut().search.clear();
        ui.get_by_label("Backups").click();
        ui.step();
        ui.step();
        let restore_label = format!("Restore the backup from {}", date(&original));
        let restore_btn = ui.get_by_label(&restore_label);
        assert!(restore_btn.accesskit_node().is_disabled());
        restore_btn.click();
        ui.step();
        assert!(ui.query_by_label(RESTORE).is_none());
        assert_eq!(store.backups().unwrap().len(), 1);

        // Release validation and confirm the save settles cleanly with no active previews left.
        fs::write(&release, "").unwrap();
        settle(&mut ui);
        ui.get_by_label("Saved.");
        assert!(!ui.state().saving);
        assert!(ui.state().editable());
        assert!(!ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(10.into()));
        assert_eq!(saved_gap(&store), 10.into());
        assert!(ui.state().previewed.is_empty());
        assert!(store.previews().unwrap().is_empty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe06_consecutive_failed_previews_roll_back_to_last_confirmed_value() {
        let temp = tempfile::tempdir().unwrap();
        let body = "if [ \"$1\" = config ] && [ \"$2\" = set ]; then\n\
                      sleep 0.05\n\
                      case \"$4\" in\n\
                        15) exit 0 ;;\n\
                        *) echo 'bad value' >&2; exit 1 ;;\n\
                      esac\n\
                    fi";
        let umbriel = wrapped_umbriel(&temp, body, Duration::from_secs(5));
        let (_store, mut ui) = managed_with(&temp, "[layout]\ngap = 3\n", umbriel, true);

        ui.state_mut().search = "layout.gap".into();
        ui.run();

        // 1. Two consecutive refused previews roll back to the saved value (3), not the first
        // refused value (11).
        for value in ["11", "12"] {
            ui.get_by_role(egui::accesskit::Role::SpinButton).click();
            ui.step();
            ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            ui.event(egui::Event::Text(value.into()));
            ui.step();
            ui.key_press(egui::Key::Enter);
            ui.step();
        }
        settle(&mut ui);
        ui.get_by_label_contains("bad value");
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(3.into()));
        assert!(!ui.state().dirty());

        // 2. An accepted preview (15) followed by a queued refused preview (12) rolls back to
        // the last accepted value (15).
        for value in ["15", "12"] {
            ui.get_by_role(egui::accesskit::Role::SpinButton).click();
            ui.step();
            ui.key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
            ui.event(egui::Event::Text(value.into()));
            ui.step();
            ui.key_press(egui::Key::Enter);
            ui.step();
        }
        settle(&mut ui);
        ui.get_by_label_contains("bad value");
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(15.into()));
        assert!(ui.state().dirty());
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe06_discard_is_disabled_while_planning_and_does_not_wedge_controls() {
        let temp = tempfile::tempdir().unwrap();
        let gate = temp.path().join("validate-gate");
        let started = temp.path().join("validate-started");
        let release = temp.path().join("validate-release");
        let body = format!(
            "if [ \"$1\" = config ] && [ \"$2\" = validate ] && [ -f \"{}\" ]; then\n\
               : > \"{}\"\n\
               while [ ! -f \"{}\" ]; do sleep 0.01; done\n\
             fi",
            gate.display(),
            started.display(),
            release.display(),
        );
        let umbriel = wrapped_umbriel(&temp, &body, Duration::from_secs(5));
        let (store, mut ui) = managed_with(&temp, "[layout]\ngap = 3\n", umbriel, false);

        // 1. Make an unsaved edit, then drift config.toml externally and attempt to save so the
        //    app enters Status::Drifted while still dirty.
        let gap = ["layout", "gap"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &gap, 10.into());
        ui.run();
        assert!(ui.state().dirty());

        let drifted = format!(
            "{}\n# external edit\n",
            fs::read_to_string(store.root()).unwrap()
        );
        fs::write(store.root(), drifted).unwrap();
        ui.get_by_label("Save").click();
        settle(&mut ui);
        assert!(matches!(ui.state().status, Status::Drifted(_)));
        assert!(ui.state().dirty());

        // 2. Start an async Job::Plan from the drifted banner while validate is blocked.
        fs::write(&gate, "").unwrap();
        ui.get_by_label("Back up and read again…").click();
        ui.step();

        let wait = std::time::Instant::now();
        while !started.exists() {
            assert!(
                wait.elapsed() < Duration::from_secs(5),
                "plan validation did not start"
            );
            std::thread::sleep(Duration::from_millis(5));
        }
        assert!(ui.state().planning);
        // Run one frame with `planning == true` so the top bar reflects the disabled state.
        ui.step();

        // 3. While planning is in flight, Discard, Save, and the banner button are disabled and
        //    clicking Discard does not bump generation or wedge planning.
        let discard_btn = ui.get_by_label("Discard");
        assert!(discard_btn.accesskit_node().is_disabled());
        assert!(ui.get_by_label("Save").accesskit_node().is_disabled());
        assert!(
            ui.get_by_label("Back up and read again…")
                .accesskit_node()
                .is_disabled()
        );
        discard_btn.click();
        ui.step();
        assert!(ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(10.into()));

        // 4. Once Job::Plan finishes, planning clears, setup confirmation opens, and controls work.
        fs::write(&release, "").unwrap();
        settle(&mut ui);
        assert!(!ui.state().planning);
        ui.get_by_label("Back up and continue");
        ui.get_by_label("Cancel").click();
        ui.run();

        assert!(
            !ui.get_by_label("Back up and read again…")
                .accesskit_node()
                .is_disabled()
        );
        assert!(!ui.get_by_label("Discard").accesskit_node().is_disabled());
        ui.get_by_label("Discard").click();
        settle(&mut ui);
        assert!(!ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(3.into()));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe07_outside_file_edit_shows_banner_and_keeps_unsaved_changes() {
        let (_temp, store, mut ui) = changed();
        let layout_file = store.config_dir.join("sections/layout.toml");
        let original = fs::read_to_string(&layout_file).unwrap();

        fs::write(&layout_file, "[layout]\ngap = 5\n").unwrap();
        ui.state().watcher.check_files_now();
        let start = std::time::Instant::now();
        while !matches!(ui.state().status, Status::Drifted(_)) {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "drift was not noticed"
            );
            std::thread::sleep(Duration::from_millis(10));
            ui.step();
        }
        ui.run();
        ui.get_by_label(
            "A file was changed outside the app: sections/layout.toml. Unsaved changes here will be lost.",
        );
        ui.get_by_label("Back up and read again…");
        ui.get_by_label("Unsaved changes");
        assert!(ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));

        // Reverting the outside edit clears the banner and still keeps unsaved changes.
        fs::write(&layout_file, original).unwrap();
        ui.state().watcher.check_files_now();
        let start = std::time::Instant::now();
        while ui.state().status != Status::Managed {
            assert!(
                start.elapsed() < Duration::from_secs(5),
                "recovery was not noticed"
            );
            std::thread::sleep(Duration::from_millis(10));
            ui.step();
        }
        ui.run();
        assert!(ui.query_by_label("Back up and read again…").is_none());
        assert!(ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe07_monitor_changes_update_arrangement_and_keep_unsaved_changes() {
        let (_temp, _store, mut ui) = managed(
            "[layout]\ngap = 3\n[output.DP-1]\nposition = [0, 0]\n[output.DP-2]\nscale = 1.0\n",
        );
        ui.state_mut().section = "output".into();
        ui.state_mut().monitor = 1; // DP-2
        let gap = ["layout", "gap"].map(str::to_owned);
        let dp2_scale = ["output", "DP-2", "scale"].map(str::to_owned);
        value::set(&mut ui.state_mut().loaded.owned, &gap, 9.into());
        value::set(&mut ui.state_mut().loaded.owned, &dp2_scale, 1.5.into());
        ui.run();

        // Connecting a new monitor adds it to the arrangement and preserves selection and edits.
        ui.state_mut().set_monitors(vec![
            monitor("DP-1", 0),
            monitor("DP-2", 1920),
            monitor("DP-3", 3840),
        ]);
        ui.run();
        assert_eq!(ui.get_all_by_label("DP-3").count(), 2);
        assert_eq!(ui.state().monitor, 1);
        assert!(ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
        assert_eq!(owned(&ui, &["output", "DP-2", "scale"]), Some(1.5.into()));

        // Disconnecting DP-1 keeps DP-2 selected and moves configured DP-1 to absent.
        ui.state_mut()
            .set_monitors(vec![monitor("DP-2", 0), monitor("DP-3", 1920)]);
        ui.run();
        assert_eq!(ui.state().monitor, 0);
        ui.get_by_label("DP-1, not connected");
        assert!(ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
        assert_eq!(owned(&ui, &["output", "DP-2", "scale"]), Some(1.5.into()));

        // Disconnecting DP-2 moves it to absent without losing its unsaved settings.
        ui.state_mut().set_monitors(vec![monitor("DP-3", 0)]);
        ui.run();
        ui.get_by_label("DP-2, not connected");
        assert!(ui.state().dirty());
        assert_eq!(owned(&ui, &["layout", "gap"]), Some(9.into()));
        assert_eq!(owned(&ui, &["output", "DP-2", "scale"]), Some(1.5.into()));
    }

    #[test]
    #[ignore = "needs the umbriel binary"]
    fn safe07_stale_drift_event_before_sync_does_not_wedge_app() {
        let (_temp, store, mut ui) = changed();
        let layout_file = store.config_dir.join("sections/layout.toml");
        let original = fs::read_to_string(&layout_file).unwrap();

        // Queue a drift event from the watcher before `App::poll_watcher` runs, as happens when
        // `watch_files` polls mid-`Store::install`.
        fs::write(&layout_file, "[layout]\ngap = 5\n").unwrap();
        ui.state().watcher.check_files_and_wait();

        // Restore the file to match `last-written.json` and sync status as `reload()` does after a
        // save, setup, restore, or trial undo completes.
        fs::write(&layout_file, &original).unwrap();
        assert_eq!(store.status().unwrap(), Status::Managed);
        ui.state_mut().set_status(Status::Managed);

        // Polling the watcher must discard the stale drift event and keep the app editable.
        ui.run();
        assert_eq!(ui.state().status, Status::Managed);
        assert!(ui.state().editable());
        assert!(ui.query_by_label("Back up and read again…").is_none());

        // A genuine outside edit afterwards is still noticed.
        fs::write(&layout_file, "[layout]\ngap = 12\n").unwrap();
        ui.state().watcher.check_files_and_wait();
        ui.run();
        assert!(matches!(ui.state().status, Status::Drifted(_)));
        ui.get_by_label("Back up and read again…");
    }
}
