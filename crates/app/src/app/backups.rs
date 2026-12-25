//! The page that lists backups and restores one (UI-015).

use super::*;

impl App {
    pub(super) fn backups(&mut self, ui: &mut egui::Ui) {
        ui.label(self.text.get("backups-help"));
        ui.separator();
        let backups = match self.store.backups() {
            Ok(backups) => backups,
            Err(error) => {
                ui.label(self.text.error(&error));
                return;
            }
        };
        if backups.is_empty() {
            ui.label(self.text.get("backups-none"));
        }
        for backup in backups {
            let date = self.date(&backup);
            ui.horizontal_wrapped(|ui| {
                ui.vertical(|ui| {
                    ui.spacing_mut().item_spacing.y = 2.0;
                    ui.label(RichText::new(&date).strong().size(15.0));
                    let folder = backup.path.to_string_lossy();
                    ui.label(RichText::new(folder).monospace().size(10.0).weak());
                });
                let button = ui.add_enabled(
                    !self.saving && !self.planning,
                    egui::Button::new(self.text.get("backup-restore")),
                );
                let name = self.text.with("backup-restore-name", &[("date", &date)]);
                ui.ctx()
                    .accesskit_node_builder(button.id, |node| node.set_label(name));
                if button.clicked() {
                    self.restoring = Some(backup);
                }
            });
            ui.separator();
        }
    }

    fn date(&self, backup: &Backup) -> String {
        let at = backup.created;
        let two = |number: i8| format!("{number:02}");
        self.text.with(
            "backup-date",
            &[
                ("year", &at.year().to_string()),
                ("month", &two(at.month())),
                ("day", &two(at.day())),
                ("hour", &two(at.hour())),
                ("minute", &two(at.minute())),
                ("second", &two(at.second())),
            ],
        )
    }

    /// Waits while the user is asked about closing, about saved monitor changes, or while a save
    /// or setup plan is in flight.
    pub(super) fn ask_to_restore(&mut self, ctx: &egui::Context) {
        if self.closing || self.trial.is_some() || self.saving || self.planning {
            return;
        }
        let Some(backup) = self.restoring.take() else {
            return;
        };
        let dialog = egui::Modal::new(egui::Id::unique("restoring")).show(ctx, |ui| {
            ui.set_max_width(420.0);
            ui.heading(self.text.get("restore-title"));
            ui.label(self.text.with(
                "restore-question",
                &[
                    ("date", &self.date(&backup)),
                    ("folder", &self.store.config_dir.to_string_lossy()),
                ],
            ));
            ui.label(self.text.get("restore-setup"));
            if self.dirty() {
                ui.label(RichText::new(self.text.get("restore-unsaved")).strong());
            }
            ui.add_space(8.0);
            ui.horizontal_wrapped(|ui| {
                let restore = ui.button(self.text.get("restore-confirm")).clicked();
                (restore, ui.button(self.text.get("cancel")).clicked())
            })
            .inner
        });
        let (restore, cancel) = dialog.inner;
        if restore {
            self.restore(ctx, &backup);
        } else if !cancel && !dialog.should_close() {
            self.restoring = Some(backup);
        }
    }

    fn restore(&mut self, ctx: &egui::Context, backup: &Backup) {
        if self.saving || self.planning {
            return;
        }
        self.end_previews(Some(ctx));
        // It describes the files from before.
        self.plan = None;
        self.planning = false;
        self.saving = false;
        self.generation += 1;
        self.last_edit.clear();
        self.confirmed.clear();
        self.message = match self.store.restore(&backup.path) {
            Ok(replaced) => {
                let reloaded = self.reload();
                let mut message = match (&reloaded, &replaced) {
                    (Ok(_), Some(replaced)) => self.text.with(
                        "restore-done-backup",
                        &[("folder", &replaced.to_string_lossy())],
                    ),
                    (Ok(_), None) => self.text.get("restore-done"),
                    (Err(error), _) => self
                        .text
                        .with("restore-unreadable", &[("reason", &self.text.error(error))]),
                };
                if let Some(replaced) = &replaced {
                    message = self.with_old_backups_deleted(message, replaced);
                }
                match reloaded {
                    Ok(changed) => {
                        if changed {
                            self.refresh_global_shortcuts(ctx);
                        }
                        self.with_waiting(message)
                    }
                    Err(_) => {
                        // What was not saved belonged to files that are gone.
                        self.loaded.owned = self.saved.clone();
                        message
                    }
                }
            }
            Err(error) => {
                if let Ok(status) = self.store.status() {
                    self.set_status(status);
                }
                self.text
                    .with("restore-failed", &[("reason", &self.text.error(&error))])
            }
        };
    }
}
