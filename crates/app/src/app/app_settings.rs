//! The options of this app itself (UI-016). They apply and are stored at once.

use umbriel_config_core::app_settings::AppSettings;

use super::*;

/// How many backups to keep when "Keep all" is turned off.
const FEW_BACKUPS: u32 = 10;

const LANGUAGE: &str = "app-settings.language";
const LIVE_PREVIEW: &str = "app-settings.live_preview";
const BACKUPS: &str = "app-settings.backups_to_keep";
const UPDATES: &str = "app-settings.check_for_updates";

impl App {
    /// Shows the options that match all of these words. Returns whether there are any.
    pub(super) fn app_settings(&mut self, ui: &mut egui::Ui, words: &[&str]) -> bool {
        let mut found = false;
        for (path, kind) in [
            (LANGUAGE, "enum"),
            (LIVE_PREVIEW, "bool"),
            (BACKUPS, "int"),
            (UPDATES, "bool"),
        ] {
            let (name, description) = self.text.setting(path);
            let text = format!("{name} {description}").to_lowercase();
            if !words.iter().all(|word| text.contains(word)) {
                continue;
            }
            found = true;
            let opt = Opt {
                path: path.to_owned(),
                kind: kind.to_owned(),
                format: None,
                min: Some(1.0),
                max: None,
                values: Vec::new(),
                default: None,
            };
            let mut settings = self.settings.clone();
            ui.horizontal(|ui| {
                let field = Field {
                    opt: &opt,
                    key: path,
                    label: caption(ui, &self.text, path, None),
                    text: &self.text,
                    known: &Known::default(),
                    monitor: None,
                    finish: self.finish,
                    unfinished: &self.unfinished,
                    full_name: None,
                };
                match path {
                    LANGUAGE => language(ui, &field, &mut settings),
                    LIVE_PREVIEW => {
                        if let Some(Value::Boolean(on)) =
                            field.show(ui, &settings.live_preview.into())
                        {
                            settings.live_preview = on;
                        }
                    }
                    UPDATES => {
                        if let Some(Value::Boolean(on)) =
                            field.show(ui, &settings.check_for_updates.into())
                        {
                            settings.check_for_updates = on;
                        }
                    }
                    _ => backups_to_keep(ui, &field, &mut settings),
                }
            });
            ui.separator();
            if settings != self.settings {
                self.change_app_settings(ui.ctx(), settings);
            }
        }
        found
    }

    fn change_app_settings(&mut self, ctx: &egui::Context, new: AppSettings) {
        let old = std::mem::replace(&mut self.settings, new);
        // It is about what was done before, and may be in the previous language.
        self.message.clear();
        if self.settings.language != old.language {
            self.text = Text::of(self.settings.language.as_deref());
            let title = self.text.get("app-title");
            ctx.send_viewport_cmd(egui::ViewportCommand::Title(title));
            // Some of the window was already drawn in the previous language.
            ctx.request_repaint();
        }
        if old.live_preview && !self.settings.live_preview {
            self.end_previews(Some(ctx));
        }
        if old.check_for_updates != self.settings.check_for_updates {
            self.updates.stop();
            // The notice may already be drawn, and a check may be due.
            ctx.request_repaint();
        }
        if let Err(error) = self.settings.save() {
            self.message = self.text.with(
                "app-settings-not-stored",
                &[("reason", &self.text.error(&error))],
            );
        }
    }

    /// Deletes old backups if the user wants to keep only some. `new` is the backup that was just
    /// made. Adds to the message if it does not work, because what `new` was made for did.
    pub(super) fn with_old_backups_deleted(&self, mut message: String, new: &Path) -> String {
        if let Some(keep) = self.settings.backups_to_keep
            && let Err(error) = self.store.delete_old_backups(new, keep)
        {
            message.push('\n');
            message += &self.text.with(
                "backups-not-deleted",
                &[("reason", &self.text.error(&error))],
            );
        }
        message
    }
}

fn language(ui: &mut egui::Ui, field: &Field, settings: &mut AppSettings) {
    let mut languages = vec![(String::new(), field.text.get("system-default"))];
    languages.extend(Text::languages().map(|(id, name)| (id.to_owned(), name.to_owned())));
    // One the app does not have means the default.
    let stored = settings.language.as_deref().filter(|id| Text::has(id));
    if let Some(chosen) = field.menu(ui, stored.unwrap_or_default(), &languages) {
        settings.language = Some(chosen).filter(|id| !id.is_empty());
    }
}

fn backups_to_keep(ui: &mut egui::Ui, field: &Field, settings: &mut AppSettings) {
    let before = settings.backups_to_keep;
    let mut all = before.is_none();
    let all_changed = ui
        .checkbox(&mut all, field.text.get("backups-keep-all"))
        .changed();
    if let Some(number) = before
        && let Some(Value::Integer(number)) = field.show(ui, &i64::from(number).into())
    {
        settings.backups_to_keep = Some(u32::try_from(number).unwrap_or(u32::MAX));
    }
    if all_changed {
        settings.backups_to_keep = (!all).then_some(FEW_BACKUPS);
    }
}
