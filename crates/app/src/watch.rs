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

#[derive(Debug, PartialEq)]
pub enum WatchEvent {
    Status(Status),
    Monitors(Vec<Monitor>),
}

enum QueuedEvent {
    Status { generation: u64, status: Status },
    Monitors(Vec<Monitor>),
}

enum FileCommand {
    Sync {
        generation: u64,
        status: Status,
    },
    #[cfg(test)]
    CheckNow(Option<Sender<()>>),
}

/// Runs lightweight background threads for file drift and monitor hotplug/unplug.
pub struct Watcher {
    ctx: Arc<OnceLock<egui::Context>>,
    events: Receiver<QueuedEvent>,
    status_generation: u64,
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
            status_generation: 0,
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
        loop {
            match self.events.try_recv().ok()? {
                QueuedEvent::Status { generation, status } => {
                    if generation == self.status_generation {
                        return Some(WatchEvent::Status(status));
                    }
                }
                QueuedEvent::Monitors(monitors) => {
                    return Some(WatchEvent::Monitors(monitors));
                }
            }
        }
    }

    pub fn sync_status(&mut self, status: Status) {
        self.status_generation += 1;
        if let Some(tx) = &self.file_tx {
            let _ = tx.send(FileCommand::Sync {
                generation: self.status_generation,
                status,
            });
        }
    }

    #[cfg(test)]
    pub fn check_files_now(&self) {
        if let Some(tx) = &self.file_tx {
            let _ = tx.send(FileCommand::CheckNow(None));
        }
    }

    #[cfg(test)]
    pub fn check_files_and_wait(&self) {
        let (done_tx, done_rx) = mpsc::channel();
        if let Some(tx) = &self.file_tx {
            let _ = tx.send(FileCommand::CheckNow(Some(done_tx)));
            let _ = done_rx.recv();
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
    events: Sender<QueuedEvent>,
    ctx: Arc<OnceLock<egui::Context>>,
) {
    let mut generation = 0u64;
    loop {
        let (check, done): (bool, Option<Sender<()>>) = match cmd_rx.recv_timeout(interval) {
            Ok(FileCommand::Sync {
                generation: next,
                status,
            }) => {
                generation = next;
                last = status;
                (false, None)
            }
            #[cfg(test)]
            Ok(FileCommand::CheckNow(done)) => (true, done),
            Err(RecvTimeoutError::Timeout) => (true, None),
            Err(RecvTimeoutError::Disconnected) => break,
        };
        if check
            && let Ok(status) = store.status()
            && status != last
        {
            last = status.clone();
            if events
                .send(QueuedEvent::Status { generation, status })
                .is_ok()
            {
                wake(&ctx);
            }
        }
        if let Some(done) = done {
            let _ = done.send(());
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
    events: Sender<QueuedEvent>,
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
                        if events.send(QueuedEvent::Monitors(monitors)).is_ok() {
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
                if events.send(QueuedEvent::Monitors(Vec::new())).is_ok() {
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

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;
    use std::fs;
    use std::path::PathBuf;

    use super::*;

    fn managed_store(dir: &tempfile::TempDir, content: &str) -> Store {
        let store = Store {
            config_dir: dir.path().join("config"),
            state_dir: dir.path().join("state"),
        };
        fs::create_dir_all(&store.config_dir).unwrap();
        fs::create_dir_all(&store.state_dir).unwrap();
        fs::write(store.root(), content).unwrap();
        let manifest: BTreeMap<&str, &str> = BTreeMap::from([("config.toml", content)]);
        fs::write(
            store.state_dir.join("last-written.json"),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        assert_eq!(store.status().unwrap(), Status::Managed);
        store
    }

    #[test]
    fn stale_status_event_before_sync_is_discarded_and_later_drift_is_reported() {
        let dir = tempfile::tempdir().unwrap();
        let store = managed_store(&dir, "[layout]\ngap = 3\n");
        let umbriel = Umbriel::isolated(PathBuf::from("/nonexistent/umbriel"), vec![]);
        let mut watcher = Watcher::start(
            store.clone(),
            umbriel,
            Status::Managed,
            Vec::new(),
            Duration::from_secs(60),
        );

        // Simulate a poll observing mid-save drift before `last-written.json` is updated.
        let updated = "[layout]\ngap = 9\n";
        fs::write(store.root(), updated).unwrap();
        watcher.check_files_and_wait();

        // Now the save finishes (manifest matches disk) and the app syncs `Status::Managed`.
        let manifest: BTreeMap<&str, &str> = BTreeMap::from([("config.toml", updated)]);
        fs::write(
            store.state_dir.join("last-written.json"),
            serde_json::to_string(&manifest).unwrap(),
        )
        .unwrap();
        assert_eq!(store.status().unwrap(), Status::Managed);
        watcher.sync_status(Status::Managed);

        // The stale drift event queued before `sync_status` must be discarded.
        assert_eq!(watcher.try_recv(), None);

        // A poll while managed produces nothing.
        watcher.check_files_and_wait();
        assert_eq!(watcher.try_recv(), None);

        // A genuine outside edit after the sync is still reported.
        fs::write(store.root(), "[layout]\ngap = 12\n").unwrap();
        watcher.check_files_and_wait();
        assert_eq!(
            watcher.try_recv(),
            Some(WatchEvent::Status(Status::Drifted(vec![
                "config.toml".into()
            ])))
        );
    }
}
