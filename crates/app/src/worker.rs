//! Runs `umbriel` commands off the interface thread in FIFO order.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use eframe::egui;
use umbriel_config_core::global_shortcuts::ReportedApp;
use umbriel_config_core::input_devices::{self, InputDevice};
use umbriel_config_core::installed::Installed;
use umbriel_config_core::layers::OpenLayer;
use umbriel_config_core::merge::External;
use umbriel_config_core::store::{Plan, Saved, Store};
use umbriel_config_core::umbriel::{self, Umbriel};
use umbriel_config_core::windows::OpenWindow;
use umbriel_config_core::{Error, Result, Table, Value, value};

pub enum Job {
    Preview {
        generation: u64,
        seq: u64,
        path: Vec<String>,
        /// The path in the schema, which has the name to show.
        setting: String,
        shown: Value,
        applied: Option<Value>,
    },
    WithdrawPreview {
        path: Vec<String>,
        owned: Table,
    },
    EndPreviews,
    Plan {
        generation: u64,
        sections: Vec<String>,
    },
    Save {
        generation: u64,
        owned: Table,
        external: Vec<External>,
        effect_includes: Vec<PathBuf>,
        sections: Vec<String>,
        monitors_changed: bool,
    },
    RefreshWindows,
    RefreshLayers,
    RefreshInputDevices,
    RefreshInstalled,
    RefreshGlobalShortcuts {
        generation: u64,
    },
}

pub enum Event {
    Previewed {
        generation: u64,
        seq: u64,
        path: Vec<String>,
        setting: String,
        applied: Option<Value>,
        result: Result<()>,
        persist_error: Option<Error>,
        previewed: BTreeSet<Vec<String>>,
    },
    PreviewsUpdated {
        error: Option<Error>,
        persist_error: Option<Error>,
        previewed: BTreeSet<Vec<String>>,
    },
    Planned {
        generation: u64,
        result: Result<Plan>,
    },
    Saved {
        generation: u64,
        result: Result<Saved>,
        monitors_changed: bool,
        preview_error: Option<Error>,
        persist_error: Option<Error>,
        previewed: BTreeSet<Vec<String>>,
    },
    WindowsRefreshed(Result<Vec<OpenWindow>>),
    LayersRefreshed(Result<Vec<OpenLayer>>),
    InputDevicesRefreshed(Vec<InputDevice>),
    InstalledRefreshed(Installed),
    GlobalShortcutsRefreshed {
        generation: u64,
        result: Result<Vec<ReportedApp>>,
    },
}

/// A single background thread so previews, saves, and cleanups never race or reorder.
pub struct Worker {
    tx: Option<Sender<(Option<egui::Context>, Job)>>,
    rx: Receiver<Event>,
    join: Option<JoinHandle<()>>,
    pending: usize,
}

impl Worker {
    pub fn start(umbriel: Umbriel, store: Store, previewed: BTreeSet<Vec<String>>) -> Self {
        let (job_tx, job_rx) = mpsc::channel::<(Option<egui::Context>, Job)>();
        let (event_tx, event_rx) = mpsc::channel::<Event>();
        let join = std::thread::spawn(move || {
            let mut state = State {
                umbriel,
                store,
                previewed,
            };
            while let Ok((ctx, job)) = job_rx.recv() {
                let event = state.run(job);
                let _ = event_tx.send(event);
                if let Some(ctx) = ctx {
                    ctx.request_repaint();
                }
            }
        });
        Self {
            tx: Some(job_tx),
            rx: event_rx,
            join: Some(join),
            pending: 0,
        }
    }

    pub fn send(&mut self, ctx: Option<egui::Context>, job: Job) {
        if let Some(tx) = &self.tx
            && tx.send((ctx, job)).is_ok()
        {
            self.pending += 1;
        }
    }

    pub fn try_recv(&mut self) -> Option<Event> {
        let event = self.rx.try_recv().ok()?;
        self.pending = self.pending.saturating_sub(1);
        Some(event)
    }

    pub fn is_busy(&self) -> bool {
        self.pending > 0
    }

    /// Stops accepting new work and waits for all queued jobs to finish.
    pub fn finish(&mut self) -> Vec<Event> {
        self.tx.take();
        if let Some(join) = self.join.take() {
            let _ = join.join();
        }
        let mut events = Vec::new();
        while let Ok(event) = self.rx.try_recv() {
            self.pending = self.pending.saturating_sub(1);
            events.push(event);
        }
        events
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let _ = self.finish();
    }
}

struct State {
    umbriel: Umbriel,
    store: Store,
    previewed: BTreeSet<Vec<String>>,
}

impl State {
    fn run(&mut self, job: Job) -> Event {
        match job {
            Job::Preview {
                generation,
                seq,
                path,
                setting,
                shown,
                applied,
            } => {
                let result = self.umbriel.preview(&path, &shown);
                let persist_error = if result.is_ok() {
                    self.track_preview(path.clone())
                } else {
                    None
                };
                Event::Previewed {
                    generation,
                    seq,
                    path,
                    setting,
                    applied,
                    result,
                    persist_error,
                    previewed: self.previewed.clone(),
                }
            }
            Job::WithdrawPreview { path, owned } => {
                let (error, persist_error) = self.withdraw_preview(&path, &owned);
                Event::PreviewsUpdated {
                    error,
                    persist_error,
                    previewed: self.previewed.clone(),
                }
            }
            Job::EndPreviews => {
                let (error, persist_error) = self.end_previews();
                Event::PreviewsUpdated {
                    error,
                    persist_error,
                    previewed: self.previewed.clone(),
                }
            }
            Job::Plan {
                generation,
                sections,
            } => Event::Planned {
                generation,
                result: self.store.plan(&sections, &self.umbriel),
            },
            Job::Save {
                generation,
                owned,
                external,
                effect_includes,
                sections,
                monitors_changed,
            } => {
                let result = self.store.save(
                    &owned,
                    &external,
                    &effect_includes,
                    &sections,
                    &self.umbriel,
                );
                let (preview_error, persist_error) = if result.is_ok() {
                    self.end_previews()
                } else {
                    (None, None)
                };
                Event::Saved {
                    generation,
                    result,
                    monitors_changed,
                    preview_error,
                    persist_error,
                    previewed: self.previewed.clone(),
                }
            }
            Job::RefreshWindows => Event::WindowsRefreshed(self.umbriel.windows()),
            Job::RefreshLayers => Event::LayersRefreshed(self.umbriel.layers()),
            Job::RefreshInputDevices => Event::InputDevicesRefreshed(input_devices::connected()),
            Job::RefreshInstalled => Event::InstalledRefreshed(Installed::read()),
            Job::RefreshGlobalShortcuts { generation } => Event::GlobalShortcutsRefreshed {
                generation,
                result: self.umbriel.global_shortcuts(),
            },
        }
    }

    /// Ending the preview of a table also ends those of its parts, and Umbriel refuses to end one
    /// twice. So only the outermost of overlapping previews is remembered.
    fn track_preview(&mut self, path: Vec<String>) -> Option<Error> {
        if self.previewed.iter().any(|p| path.starts_with(p)) {
            return None;
        }
        self.previewed.retain(|p| !p.starts_with(&path));
        self.previewed.insert(path);
        self.store.save_previews(&self.previewed).err()
    }

    /// After a reset without a known default there is nothing to preview instead. Ends the previews
    /// of the setting and its parts, and repeats that of a table it was one part of.
    fn withdraw_preview(
        &mut self,
        path: &[String],
        owned: &Table,
    ) -> (Option<Error>, Option<Error>) {
        let affected: Vec<_> = self
            .previewed
            .iter()
            .filter(|p| p.starts_with(path) || path.starts_with(p))
            .cloned()
            .collect();
        if affected.is_empty() {
            return (None, None);
        }
        let mut last_error = None;
        for path in affected {
            let result = self.umbriel.end_preview(&path).and_then(|()| {
                self.previewed.remove(&path);
                // Umbriel merges tables, so the removed part would survive in the old preview.
                if let Some(rest) = value::get(owned, &path) {
                    self.umbriel.preview(&path, rest)?;
                    self.previewed.insert(path);
                }
                Ok(())
            });
            if let Err(error) = result {
                last_error = Some(error);
            }
        }
        let persist_error = self.store.save_previews(&self.previewed).err();
        (last_error, persist_error)
    }

    fn end_previews(&mut self) -> (Option<Error>, Option<Error>) {
        if self.previewed.is_empty() {
            return (None, None);
        }
        let mut last_error = None;
        for path in std::mem::take(&mut self.previewed) {
            if let Err(error) = self.umbriel.end_preview(&path) {
                if !umbriel::is_gone(&error) {
                    self.previewed.insert(path);
                }
                last_error = Some(error);
            }
        }
        let persist_error = self.store.save_previews(&self.previewed).err();
        (last_error, persist_error)
    }
}
