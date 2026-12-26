//! Tells people about newer versions of this app (REL-001).

use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Instant, SystemTime};

use umbriel_config_core::updates::{Request, Updates, Version, released};

use super::*;

/// Looks at the clock again after this time, because timers stand still while the computer sleeps.
const LOOK_AGAIN: Duration = Duration::from_secs(60 * 60);

/// Returns GitHub's reply. Tests have made-up ones.
type Ask = Arc<dyn Fn(&Request) -> Option<String> + Send + Sync>;

pub(super) struct State {
    stored: Updates,
    running: Option<Version>,
    /// Without it, no request is ever made.
    ask: Option<Ask>,
    pending: Option<Pending>,
    /// When to see whether a check is due.
    next: Option<Instant>,
}

struct Pending {
    request: Arc<Request>,
    reply: Receiver<Option<Version>>,
}

/// Also when the window closes. Nothing waits for the thread, which ends by itself.
impl Drop for Pending {
    fn drop(&mut self) {
        self.request.stop();
    }
}

impl State {
    pub(super) fn new(store: &Store) -> Self {
        Self {
            stored: Updates::load(&store.state_dir),
            running: Version::running(),
            ask: None,
            pending: None,
            next: None,
        }
    }

    /// Stops a request that is under way.
    pub(super) fn stop(&mut self) {
        self.pending = None;
    }

    fn receive(&mut self) {
        let Some(pending) = &self.pending else {
            return;
        };
        let found = match pending.reply.try_recv() {
            Ok(found) => found,
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => None,
        };
        self.pending = None;
        if let Some(version) = found {
            // If it cannot be stored, the notice is still shown until the app closes.
            let _ = self.stored.found(version);
        }
    }

    fn start(&mut self, ctx: &egui::Context, ask: Ask) {
        let request = Arc::new(Request::default());
        let (sender, reply) = mpsc::channel();
        let (ctx, own) = (ctx.clone(), request.clone());
        std::thread::spawn(move || {
            let found = ask(&own).and_then(|reply| released(&reply));
            if sender.send(found).is_ok() {
                ctx.request_repaint();
            }
        });
        self.pending = Some(Pending { request, reply });
    }
}

impl App {
    /// Lets the app contact GitHub, if the user has not turned that off.
    pub fn with_update_checks(mut self) -> Self {
        self.updates.ask = Some(Arc::new(Request::ask));
        self
    }

    pub(super) fn poll_updates(&mut self, ctx: &egui::Context) {
        if !self.settings.check_for_updates {
            return;
        }
        let updates = &mut self.updates;
        updates.receive();
        let Some(ask) = updates.ask.clone() else {
            return;
        };
        let now = Instant::now();
        let next = match updates.next.filter(|next| *next > now) {
            Some(next) => next,
            None => {
                let time = SystemTime::now();
                if updates.pending.is_none() && updates.stored.begin(time) {
                    updates.start(ctx, ask);
                }
                // At least a moment, so that a clock at the very edge does not keep the app busy.
                let wait = updates.stored.wait(time);
                now + wait.clamp(Duration::from_secs(1), LOOK_AGAIN)
            }
        };
        updates.next = Some(next);
        ctx.request_repaint_after(next - now);
    }

    /// A row at the bottom, where it moves nothing that is in use.
    pub(super) fn update_notice(&mut self, ui: &mut egui::Ui) {
        if !self.settings.check_for_updates {
            return;
        }
        let updates = &self.updates;
        let Some(version) = updates.running.and_then(|own| updates.stored.notice(own)) else {
            return;
        };
        let mut dismissed = false;
        egui::Panel::bottom("update").show(ui, |ui| {
            ui.add_space(4.0);
            ui.horizontal_wrapped(|ui| {
                let shown = [("version", &*version.to_string())];
                ui.label(self.text.with("update-available", &shown));
                ui.hyperlink_to(self.text.get("update-page"), version.page());
                dismissed = ui.button(self.text.get("update-dismiss")).clicked();
            });
            ui.add_space(4.0);
        });
        if dismissed {
            // If it cannot be stored, the notice stays away until the app closes.
            let _ = self.updates.stored.dismiss(version);
            ui.ctx().request_repaint();
        }
    }

    /// Shows the notice in tests of the whole window.
    #[cfg(test)]
    pub(super) fn show_made_up_update(&mut self) {
        let newer = Version::parse("99.0.0").unwrap();
        self.updates.stored.found(newer).unwrap();
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::fs;
    use std::sync::atomic::{AtomicUsize, Ordering};

    use eframe::egui::accesskit::Role;
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::super::tests::{closes, scripted_umbriel, settings};
    use super::*;

    type Window = Harness<'static, App>;

    const NOTICE: &str = "Version 0.10.0 of this app is available.";
    const LINK: &str = "Open its release page";
    const OPTION: &str = "Check for updates";

    fn reply(version: &str) -> Option<String> {
        let reply = serde_json::json!({
            "tag_name": format!("v{version}"), "draft": false, "prerelease": false,
            "html_url": "https://example.org/elsewhere",
        });
        Some(reply.to_string())
    }

    /// Folders that stay the same across restarts, and the number of requests made.
    struct Computer {
        temp: tempfile::TempDir,
        store: Store,
        requests: Arc<AtomicUsize>,
    }

    impl Computer {
        fn new() -> Self {
            let temp = tempfile::tempdir().unwrap();
            let store = Store {
                config_dir: temp.path().join("config"),
                state_dir: temp.path().join("state"),
            };
            fs::create_dir_all(&store.config_dir).unwrap();
            let schema = include_str!("../../../core/tests/data/newer-schema.json");
            fs::write(temp.path().join("schema.json"), schema).unwrap();
            Self {
                temp,
                store,
                requests: Arc::default(),
            }
        }

        /// Starts version 0.9.0 of the app. Needs no Umbriel: a script answers.
        fn start(
            &self,
            ask: impl Fn(&Request) -> Option<String> + Send + Sync + 'static,
        ) -> Window {
            let script = format!(
                "#!/bin/sh\ncase \"$1 $2\" in\n'config schema') cat '{}';;\n*) exit 1;;\nesac\n",
                self.temp.path().join("schema.json").display()
            );
            let umbriel = scripted_umbriel(&self.temp, &script, Duration::from_secs(5));
            let (store, requests) = (self.store.clone(), self.requests.clone());
            Harness::builder()
                .with_size([960.0, 680.0])
                .build_eframe(move |cc| {
                    sidebar::install_icons(&cc.egui_ctx);
                    let settings = settings(&store);
                    let text = Text::new("en-US");
                    let mut app = App::new(umbriel, store, settings, false, text).unwrap();
                    app.updates.running = Version::parse("0.9.0");
                    app.updates.ask = Some(Arc::new(move |request| {
                        requests.fetch_add(1, Ordering::SeqCst);
                        ask(request)
                    }));
                    app
                })
        }

        fn requests(&self) -> usize {
            self.requests.load(Ordering::SeqCst)
        }

        /// As if the last check was made two days ago.
        fn two_days_later(&self) {
            let file = self.store.state_dir.join("updates.toml");
            let mut stored: Table = fs::read_to_string(&file).unwrap().parse().unwrap();
            let last = stored["last_check"].as_integer().unwrap();
            stored.insert("last_check".into(), (last - 2 * 24 * 60 * 60).into());
            fs::write(&file, stored.to_string()).unwrap();
        }
    }

    /// Waits for the reply.
    fn answered(ui: &mut Window) {
        let start = Instant::now();
        ui.step();
        while ui.state().updates.pending.is_some() {
            assert!(start.elapsed() < Duration::from_secs(10), "no reply");
            std::thread::sleep(Duration::from_millis(2));
            ui.step();
        }
        ui.run();
    }

    fn option(ui: &mut Window) {
        ui.state_mut().section = sidebar::APP_SETTINGS.into();
        ui.run();
        ui.get_by_role_and_label(Role::CheckBox, OPTION).click();
        ui.run();
    }

    fn opened(ui: &Window) -> Vec<String> {
        let commands = &ui.output().platform_output.commands;
        let url = |command: &egui::OutputCommand| match command {
            egui::OutputCommand::OpenUrl(open) => Some(open.url.clone()),
            _ => None,
        };
        commands.iter().filter_map(url).collect()
    }

    #[test]
    fn rel06_a_newer_version_shows_a_notice_that_covers_nothing() {
        let computer = Computer::new();
        let mut ui = computer.start(|_| reply("0.10.0"));
        ui.state_mut().search = "typing".into();
        answered(&mut ui);
        assert_eq!(ui.state().search, "typing");
        assert!(ui.state().message.is_empty());
        // At the very bottom, and nothing else moves when it comes or goes.
        let notice = ui.get_by_label(NOTICE).rect();
        assert!(notice.top() > 620.0 && notice.bottom() <= 680.0);
        let places = |ui: &Window| {
            ["Save", "Appearance"].map(|label| {
                let found = ui.query_all_by_label_contains(label).next();
                found.map(|node| node.rect())
            })
        };
        let with_notice = places(&ui);
        assert!(with_notice[0].is_some());
        ui.get_by_label("Dismiss").click();
        ui.run();
        assert!(ui.query_by_label(NOTICE).is_none());
        assert_eq!(places(&ui), with_notice);
    }

    #[test]
    fn rel06_same_older_and_unfinished_versions_show_none() {
        let unfinished = |draft: bool| {
            let reply = serde_json::json!({
                "tag_name": "v0.10.0", "draft": draft, "prerelease": !draft,
            });
            Some(reply.to_string())
        };
        for reply in [
            reply("0.9.0"),
            reply("0.8.10"),
            unfinished(true),
            unfinished(false),
        ] {
            let computer = Computer::new();
            let mut ui = computer.start(move |_| reply.clone());
            answered(&mut ui);
            assert_eq!(computer.requests(), 1);
            assert!(ui.query_by_label(LINK).is_none());
        }
    }

    #[test]
    fn rel06_failures_are_silent() {
        for reply in [None, Some("<html>".to_owned()), Some("{}".to_owned())] {
            let computer = Computer::new();
            let mut ui = computer.start(move |_| reply.clone());
            answered(&mut ui);
            assert_eq!(computer.requests(), 1);
            assert!(ui.query_by_label(LINK).is_none());
            assert!(ui.state().message.is_empty());
        }
    }

    #[test]
    fn rel06_the_link_and_dismissing_work_with_the_keyboard() {
        let computer = Computer::new();
        let mut ui = computer.start(|_| reply("0.10.0"));
        answered(&mut ui);
        ui.get_by_role_and_label(Role::Link, LINK).focus();
        ui.run();
        // Only pressed, because the output is that of the last event.
        ui.event(egui::Event::Key {
            key: egui::Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: egui::Modifiers::NONE,
        });
        ui.step();
        // Not the address in the reply.
        let page = "https://github.com/caioxcezar/umbriel-config/releases/tag/v0.10.0";
        assert_eq!(opened(&ui), [page]);
        ui.get_by_label(NOTICE);

        ui.get_by_role_and_label(Role::Button, "Dismiss").focus();
        ui.run();
        ui.key_press(egui::Key::Enter);
        ui.run();
        assert!(ui.query_by_label(NOTICE).is_none());
    }

    #[test]
    fn rel06_dismissed_until_there_is_a_newer_one() {
        let computer = Computer::new();
        let mut ui = computer.start(|_| reply("0.10.0"));
        answered(&mut ui);
        ui.get_by_label("Dismiss").click();
        ui.run();
        drop(ui);

        computer.two_days_later();
        let mut ui = computer.start(|_| reply("0.10.0"));
        answered(&mut ui);
        assert_eq!(computer.requests(), 2);
        assert!(ui.query_by_label(LINK).is_none());
        drop(ui);

        computer.two_days_later();
        let mut ui = computer.start(|_| reply("0.10.1"));
        answered(&mut ui);
        ui.get_by_label("Version 0.10.1 of this app is available.");
    }

    #[test]
    fn rel06_one_request_a_day_and_the_notice_stays_after_a_restart() {
        let computer = Computer::new();
        let mut ui = computer.start(|_| reply("0.10.0"));
        answered(&mut ui);
        // The app looks again while it is open.
        ui.state_mut().updates.next = None;
        answered(&mut ui);
        drop(ui);
        let mut ui = computer.start(|_| reply("0.11.0"));
        answered(&mut ui);
        assert_eq!(computer.requests(), 1);
        ui.get_by_label(NOTICE);
        computer.two_days_later();
        ui.state_mut().updates.next = None;
        answered(&mut ui);
        assert_eq!(computer.requests(), 2);
        ui.get_by_label("Version 0.11.0 of this app is available.");
    }

    #[test]
    fn rel06_turned_off_there_is_no_notice_and_no_request() {
        let computer = Computer::new();
        let mut ui = computer.start(|_| reply("0.10.0"));
        answered(&mut ui);
        option(&mut ui);
        assert!(ui.query_by_label(NOTICE).is_none());
        ui.get_by_label_contains("contacts GitHub");
        drop(ui);

        computer.two_days_later();
        let mut ui = computer.start(|_| reply("0.10.0"));
        answered(&mut ui);
        assert!(!ui.state().settings.check_for_updates);
        assert!(ui.query_by_label(NOTICE).is_none());
        assert_eq!(computer.requests(), 1);
        // Turned on again, it checks at once if the last time is long ago.
        option(&mut ui);
        answered(&mut ui);
        assert_eq!(computer.requests(), 2);
        ui.get_by_label(NOTICE);
    }

    /// Does not reply until it is stopped, like a network that hangs.
    fn hanging() -> (
        impl Fn(&Request) -> Option<String> + Send + Sync,
        Receiver<()>,
    ) {
        let (stopped, receiver) = mpsc::channel();
        let ask = move |request: &Request| {
            while !request.is_stopped() {
                std::thread::sleep(Duration::from_millis(2));
            }
            let _ = stopped.send(());
            reply("0.10.0")
        };
        (ask, receiver)
    }

    #[test]
    fn rel06_turning_it_off_stops_a_request() {
        let computer = Computer::new();
        let (ask, stopped) = hanging();
        let mut ui = computer.start(ask);
        ui.run();
        assert!(ui.state().updates.pending.is_some());
        option(&mut ui);
        stopped.recv_timeout(Duration::from_secs(10)).unwrap();
        ui.run();
        assert!(ui.query_by_label(NOTICE).is_none());
    }

    #[test]
    fn rel06_the_window_works_and_closes_while_a_request_hangs() {
        let computer = Computer::new();
        let (ask, stopped) = hanging();
        let mut ui = computer.start(ask);
        ui.run();
        ui.get_by_role_and_label(Role::Button, "About").click();
        ui.run();
        assert_eq!(ui.state().section, sidebar::ABOUT);
        assert!(ui.state().updates.pending.is_some());
        let viewports = &mut ui.input_mut().viewports;
        let root = viewports.entry(egui::ViewportId::ROOT).or_default();
        root.events.push(egui::ViewportEvent::Close);
        assert!(closes(&mut ui));
        assert!(ui.state().updates.pending.is_some());
        drop(ui);
        stopped.recv_timeout(Duration::from_secs(10)).unwrap();
    }

    #[test]
    fn rel06_without_permission_no_request_is_made() {
        let computer = Computer::new();
        let mut ui = computer.start(|_| reply("0.10.0"));
        // As with `--config-dir`.
        ui.state_mut().updates.ask = None;
        ui.state_mut().updates.stop();
        computer.requests.store(0, Ordering::SeqCst);
        ui.state_mut().updates.next = None;
        ui.run();
        assert!(ui.state().updates.pending.is_none());
        assert_eq!(computer.requests(), 0);
    }
}
