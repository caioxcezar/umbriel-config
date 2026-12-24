//! Watches for outside changes to configuration files and for monitors being connected or removed.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex, OnceLock};
use std::thread::JoinHandle;
use std::time::Duration;

use eframe::egui;
use umbriel_config_core::monitors::Monitor;
use umbriel_config_core::store::{Status, Store};
use umbriel_config_core::umbriel::{OutputKiller, Umbriel};

/// How often configuration files are checked and how long monitor reconnection waits.
pub const DEFAULT_INTERVAL: Duration = Duration::from_secs(1);

pub enum WatchEvent {
    Status(Status),
    Monitors(Vec<Monitor>),
}

enum FileCommand {
    Sync(Status),
    #[cfg(test)]
    CheckNow,
}

/// Runs lightweight background threads for file drift and monitor hotplug/unplug.
pub struct Watcher {
    ctx: Arc<OnceLock<egui::Context>>,
    events: Receiver<WatchEvent>,
    file_tx: Option<Sender<FileCommand>>,
    monitor_stop: Arc<AtomicBool>,
    monitor_tx: Option<Sender<()>>,
    killer: Arc<Mutex<Option<OutputKiller>>>,
    joins: Vec<JoinHandle<()>>,
}

impl Watcher {
    pub fn start(
        store: Store,
        umbriel: Umbriel,
        initial_status: Status,
        initial_monitors: Vec<Monitor>,
        interval: Duration,
    ) -> Self {
        let ctx = Arc::new(OnceLock::new());
        let (event_tx, events) = mpsc::channel();

        let (file_tx, file_rx) = mpsc::channel();
        let file_join = {
            let events = event_tx.clone();
            let ctx = Arc::clone(&ctx);
            std::thread::spawn(move || {
                watch_files(store, initial_status, interval, file_rx, events, ctx);
            })
        };

        let monitor_stop = Arc::new(AtomicBool::new(false));
        let (monitor_tx, monitor_rx) = mpsc::channel();
        let killer = Arc::new(Mutex::new(None));
        let monitor_join = {
            let stop = Arc::clone(&monitor_stop);
            let killer_slot = Arc::clone(&killer);
            let ctx = Arc::clone(&ctx);
            std::thread::spawn(move || {
                watch_monitors(
                    umbriel,
                    initial_monitors,
                    interval,
                    stop,
                    monitor_rx,
                    killer_slot,
                    event_tx,
                    ctx,
                );
            })
        };

        Self {
            ctx,
            events,
            file_tx: Some(file_tx),
            monitor_stop,
            monitor_tx: Some(monitor_tx),
            killer,
            joins: vec![file_join, monitor_join],
        }
    }

    pub fn attach(&self, ctx: &egui::Context) {
        let _ = self.ctx.set(ctx.clone());
    }

    pub fn try_recv(&self) -> Option<WatchEvent> {
        self.events.try_recv().ok()
    }

    pub fn sync_status(&self, status: Status) {
        if let Some(tx) = &self.file_tx {
            let _ = tx.send(FileCommand::Sync(status));
        }
    }

    #[cfg(test)]
    pub fn check_files_now(&self) {
        if let Some(tx) = &self.file_tx {
            let _ = tx.send(FileCommand::CheckNow);
        }
    }

    pub fn stop(&mut self) {
        self.monitor_stop.store(true, Ordering::SeqCst);
        self.file_tx.take();
        self.monitor_tx.take();
        if let Ok(slot) = self.killer.lock()
            && let Some(killer) = slot.as_ref()
        {
            killer.kill();
        }
        for join in self.joins.drain(..) {
            let _ = join.join();
        }
    }
}

impl Drop for Watcher {
    fn drop(&mut self) {
        self.stop();
    }
}

fn wake(ctx: &OnceLock<egui::Context>) {
    if let Some(ctx) = ctx.get() {
        ctx.request_repaint();
    }
}

fn watch_files(
    store: Store,
    mut last: Status,
    interval: Duration,
    cmd_rx: Receiver<FileCommand>,
    events: Sender<WatchEvent>,
    ctx: Arc<OnceLock<egui::Context>>,
) {
    loop {
        let check = match cmd_rx.recv_timeout(interval) {
            Ok(FileCommand::Sync(status)) => {
                last = status;
                false
            }
            #[cfg(test)]
            Ok(FileCommand::CheckNow) => true,
            Err(RecvTimeoutError::Timeout) => true,
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if check
            && let Ok(status) = store.status()
            && status != last
        {
            last = status.clone();
            if events.send(WatchEvent::Status(status)).is_ok() {
                wake(&ctx);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn watch_monitors(
    umbriel: Umbriel,
    mut last: Vec<Monitor>,
    interval: Duration,
    stop: Arc<AtomicBool>,
    stop_rx: Receiver<()>,
    killer_slot: Arc<Mutex<Option<OutputKiller>>>,
    events: Sender<WatchEvent>,
    ctx: Arc<OnceLock<egui::Context>>,
) {
    let mut connected_once = !last.is_empty();
    while !stop.load(Ordering::SeqCst) {
        if let Ok((mut sub, killer)) = umbriel.subscribe_outputs() {
            {
                let mut slot = killer_slot.lock().unwrap();
                if stop.load(Ordering::SeqCst) {
                    killer.kill();
                    break;
                }
                *slot = Some(killer);
            }
            let mut got_event = false;
            for item in sub.by_ref() {
                if stop.load(Ordering::SeqCst) {
                    break;
                }
                if let Ok(monitors) = item {
                    got_event = true;
                    connected_once = true;
                    if monitors != last {
                        last = monitors.clone();
                        if events.send(WatchEvent::Monitors(monitors)).is_ok() {
                            wake(&ctx);
                        }
                    }
                }
            }
            if let Ok(mut slot) = killer_slot.lock() {
                *slot = None;
            }
            drop(sub);
            if stop.load(Ordering::SeqCst) {
                break;
            }
            // If the compositor exited after we were connected, clear connected monitors.
            if (got_event || connected_once) && !last.is_empty() && umbriel.monitors().is_err() {
                last.clear();
                if events.send(WatchEvent::Monitors(Vec::new())).is_ok() {
                    wake(&ctx);
                }
            }
        }
        match stop_rx.recv_timeout(interval) {
            Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
            Err(RecvTimeoutError::Timeout) => {}
        }
    }
}
