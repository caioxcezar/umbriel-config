//! Calls to the installed `umbriel` binary.

use std::ffi::OsString;
use std::io::{BufRead, BufReader, Read};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdout, Command, Output, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Deserialize;
use toml::Value;

use crate::action::{self, Action};
use crate::global_shortcuts::ReportedApp;
use crate::layers::OpenLayer;
use crate::monitors::Monitor;
use crate::schema::Schema;
use crate::windows::OpenWindow;
use crate::{Error, Result, value};

/// How long any single `umbriel` call may take before it is ended.
pub const DEFAULT_TIMEOUT: Duration = Duration::from_secs(5);

#[derive(Debug, Clone, Deserialize)]
pub struct Diagnostic {
    pub severity: String,
    pub message: String,
    pub file: Option<String>,
    pub line: Option<u32>,
}

impl Diagnostic {
    pub fn is_error(&self) -> bool {
        self.severity == "error"
    }
}

/// Checks a staged `config.toml`. A trait so tests can simulate a rejection.
pub trait Validator {
    fn validate(&self, root: &Path) -> Result<Vec<Diagnostic>>;
}

#[derive(Debug, Clone)]
pub struct Umbriel {
    binary: PathBuf,
    /// Replaces the inherited environment, which decides the session that calls reach.
    environment: Option<Vec<(OsString, OsString)>>,
    timeout: Duration,
}

impl Default for Umbriel {
    fn default() -> Self {
        Self {
            binary: "umbriel".into(),
            environment: None,
            timeout: DEFAULT_TIMEOUT,
        }
    }
}

impl Umbriel {
    /// Calls `binary` with only these variables, so it cannot find the session this process runs in.
    pub fn isolated(binary: PathBuf, environment: Vec<(OsString, OsString)>) -> Self {
        Self {
            binary,
            environment: Some(environment),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    /// Limits how long each command may run before it is ended.
    pub fn with_timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }

    /// Every call starts here, so that none escapes the chosen environment.
    pub fn command(&self) -> Command {
        let mut command = Command::new(&self.binary);
        if let Some(environment) = &self.environment {
            command.env_clear().envs(environment.iter().cloned());
        }
        command
    }

    fn run(&self, command: &mut Command) -> Result<Output> {
        run_limited(command, self.timeout)
    }

    fn config(&self, args: &[&str]) -> Result<Output> {
        self.run(self.command().arg("config").args(args))
    }

    pub fn schema(&self) -> Result<Schema> {
        let output = self.config(&["schema", "--json"])?;
        Schema::parse(&String::from_utf8_lossy(&output.stdout))
            .map_err(|e| Error::UnexpectedReply(e.to_string()))
    }

    /// What shortcuts and screen corners can do. Needs no running compositor.
    pub fn actions(&self) -> Result<Vec<Action>> {
        let output = self.run(self.command().args(["msg", "--help"]))?;
        Ok(action::parse_help(&String::from_utf8_lossy(&output.stdout)))
    }

    /// Connected monitors.
    pub fn monitors(&self) -> Result<Vec<Monitor>> {
        let output = self.run(self.command().args(["outputs", "--json"]))?;
        if !output.status.success() {
            return succeed(output).map(|()| Vec::new());
        }
        serde_json::from_slice(&output.stdout).map_err(|e| Error::UnexpectedReply(e.to_string()))
    }

    /// Currently open windows.
    pub fn windows(&self) -> Result<Vec<OpenWindow>> {
        let output = self.run(self.command().args(["windows", "--json"]))?;
        if !output.status.success() {
            return succeed(output).map(|()| Vec::new());
        }
        serde_json::from_slice(&output.stdout).map_err(|e| Error::UnexpectedReply(e.to_string()))
    }

    /// Currently open panels (layer-shell surfaces).
    pub fn layers(&self) -> Result<Vec<OpenLayer>> {
        let output = self.run(self.command().args(["layers", "--json"]))?;
        if !output.status.success() {
            return succeed(output).map(|()| Vec::new());
        }
        serde_json::from_slice(&output.stdout).map_err(|e| Error::UnexpectedReply(e.to_string()))
    }

    /// Live and remembered global application shortcuts.
    pub fn global_shortcuts(&self) -> Result<Vec<ReportedApp>> {
        let output = self.run(self.command().args(["global-shortcuts", "--json"]))?;
        if !output.status.success() {
            return succeed(output).map(|()| Vec::new());
        }
        serde_json::from_slice(&output.stdout).map_err(|e| Error::UnexpectedReply(e.to_string()))
    }

    /// Streams changes to connected monitors from `umbriel subscribe outputs`.
    /// Returns the reader and a handle that ends the child process from another thread.
    pub fn subscribe_outputs(&self) -> Result<(OutputSubscription, OutputKiller)> {
        let mut child = self
            .command()
            .args(["subscribe", "outputs"])
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(Error::CannotRunUmbriel)?;
        let stdout = child
            .stdout
            .take()
            .ok_or_else(|| Error::Internal("subscribe stdout was not piped".into()))?;
        let child = Arc::new(Mutex::new(Some(child)));
        let killer = OutputKiller {
            child: Arc::clone(&child),
        };
        let subscription = OutputSubscription {
            reader: BufReader::new(stdout),
            line: String::new(),
            child,
        };
        Ok((subscription, killer))
    }

    /// Tries a value in the running compositor without saving it.
    pub fn preview(&self, path: &[String], new: &Value) -> Result<()> {
        succeed(self.config(&["set", &value::dotted(path), &new.to_string()])?)
    }

    pub fn end_preview(&self, path: &[String]) -> Result<()> {
        succeed(self.config(&["unset", &value::dotted(path)])?)
    }

    /// Ends a preview left by an earlier run. Succeeds when the override is already gone or no
    /// compositor is running, because runtime overrides do not outlive the compositor.
    pub fn end_stale_preview(&self, path: &[String]) -> Result<()> {
        match self.end_preview(path) {
            Ok(()) => Ok(()),
            Err(error) if is_gone(&error) => Ok(()),
            Err(error) => Err(error),
        }
    }
}

/// Ends an active [`OutputSubscription`] so a blocked read wakes up and exits.
pub struct OutputKiller {
    child: Arc<Mutex<Option<Child>>>,
}

impl OutputKiller {
    pub fn kill(&self) {
        if let Ok(mut guard) = self.child.lock()
            && let Some(child) = guard.as_mut()
        {
            let _ = child.kill();
        }
    }
}

/// Reads monitor snapshots from a running `umbriel subscribe outputs` process.
pub struct OutputSubscription {
    reader: BufReader<ChildStdout>,
    line: String,
    child: Arc<Mutex<Option<Child>>>,
}

impl Iterator for OutputSubscription {
    type Item = Result<Vec<Monitor>>;

    /// Returns the next monitor list, or `None` once the stream ends.
    fn next(&mut self) -> Option<Self::Item> {
        #[derive(Deserialize)]
        struct Envelope {
            event: String,
            data: serde_json::Value,
        }
        loop {
            self.line.clear();
            match self.reader.read_line(&mut self.line) {
                Ok(0) => return None,
                Ok(_) => {
                    let trimmed = self.line.trim();
                    if trimmed.is_empty() {
                        continue;
                    }
                    let envelope: Envelope = match serde_json::from_str(trimmed) {
                        Ok(envelope) => envelope,
                        Err(e) => return Some(Err(Error::UnexpectedReply(e.to_string()))),
                    };
                    if envelope.event != "outputs" {
                        continue;
                    }
                    return Some(
                        serde_json::from_value(envelope.data)
                            .map_err(|e| Error::UnexpectedReply(e.to_string())),
                    );
                }
                Err(_) => return None,
            }
        }
    }
}

impl Drop for OutputSubscription {
    fn drop(&mut self) {
        if let Ok(mut guard) = self.child.lock()
            && let Some(mut child) = guard.take()
        {
            let _ = child.kill();
            let _ = child.wait();
        }
    }
}

/// Whether Umbriel says there is no override to end or no compositor is running.
pub fn is_gone(error: &Error) -> bool {
    matches!(
        error,
        Error::Refused(reason)
            if reason.contains("no runtime override") || reason.contains("umbriel socket")
    )
}

impl Validator for Umbriel {
    fn validate(&self, root: &Path) -> Result<Vec<Diagnostic>> {
        #[derive(Deserialize)]
        struct Report {
            valid: bool,
            diagnostics: Vec<Diagnostic>,
        }
        let output = self.run(
            self.command()
                .args(["config", "validate", "--json", "-c"])
                .arg(root),
        )?;
        let report: Report = serde_json::from_slice(&output.stdout)
            .map_err(|e| Error::UnexpectedReply(e.to_string()))?;
        if !report.valid && report.diagnostics.is_empty() {
            return Err(Error::UnexpectedReply("invalid, without a reason".into()));
        }
        Ok(report.diagnostics)
    }
}

/// Runs a command to its end, or ends it after `timeout`.
pub(crate) fn run_limited(command: &mut Command, timeout: Duration) -> Result<Output> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(Error::CannotRunUmbriel)?;
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let read_out = std::thread::spawn(move || read_pipe(stdout));
    let read_err = std::thread::spawn(move || read_pipe(stderr));
    let deadline = Instant::now() + timeout;
    let status = loop {
        match child.try_wait().map_err(Error::CannotRunUmbriel)? {
            Some(status) => break status,
            None if Instant::now() >= deadline => {
                let _ = child.kill();
                let _ = child.wait();
                return Err(Error::TimedOut);
            }
            None => {
                let remaining = deadline.saturating_duration_since(Instant::now());
                std::thread::sleep(remaining.min(Duration::from_millis(5)));
            }
        }
    };
    let stdout = read_out.join().unwrap_or_default();
    let stderr = read_err.join().unwrap_or_default();
    Ok(Output {
        status,
        stdout,
        stderr,
    })
}

fn read_pipe(pipe: Option<impl Read>) -> Vec<u8> {
    let mut bytes = Vec::new();
    if let Some(mut pipe) = pipe {
        let _ = pipe.read_to_end(&mut bytes);
    }
    bytes
}

fn succeed(output: Output) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    let text = [output.stdout, output.stderr].concat();
    Err(Error::Refused(
        String::from_utf8_lossy(&text).trim().to_owned(),
    ))
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// Puts an executable script at `path`, replacing any earlier one.
    ///
    /// Another process writes it. If this one did, a command started by a test running at the same
    /// time could inherit the open file, and running the script would fail with "Text file busy".
    fn write_script(path: &Path, contents: &str) {
        let source = path.with_extension("source");
        fs::write(&source, contents).unwrap();
        let status = Command::new("install")
            .args(["-m", "755"])
            .args([&source, path])
            .status()
            .unwrap();
        assert!(status.success());
    }

    #[test]
    fn safe06_command_that_does_not_answer_ends_after_time_limit() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("hang-umbriel");
        write_script(&script, "#!/bin/sh\nexec sleep 30\n");
        let path_env = std::env::var_os("PATH").unwrap_or_default();
        let umbriel = Umbriel::isolated(script, vec![("PATH".into(), path_env)])
            .with_timeout(Duration::from_millis(150));

        let start = Instant::now();
        let error = umbriel
            .preview(&["layout".into(), "gap".into()], &Value::Integer(10))
            .unwrap_err();
        assert!(matches!(error, Error::TimedOut), "{error:?}");
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn safe07_subscribe_outputs_reads_updates_and_stops_cleanly() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("fake-umbriel");
        let first = serde_json::json!({
            "event": "outputs",
            "data": [{
                "name": "DP-1",
                "config_name": null,
                "make": "",
                "model": "",
                "modes": [],
                "scale": 1.0,
                "transform": "normal",
                "position": { "x": 0, "y": 0 },
            }]
        });
        let other = serde_json::json!({ "event": "windows", "data": [] });
        let second = serde_json::json!({
            "event": "outputs",
            "data": [
                {
                    "name": "DP-1",
                    "config_name": "Acme DP-1",
                    "make": "Acme",
                    "model": "One",
                    "modes": [],
                    "scale": 1.0,
                    "transform": "normal",
                    "position": { "x": 0, "y": 0 },
                },
                {
                    "name": "DP-2",
                    "config_name": "Acme DP-2",
                    "make": "Acme",
                    "model": "Two",
                    "modes": [],
                    "scale": 1.0,
                    "transform": "normal",
                    "position": { "x": 1920, "y": 0 },
                }
            ]
        });
        write_script(
            &script,
            &format!(
                "#!/bin/sh\nprintf '%s\\n' '{first}'\nprintf '%s\\n' '{other}'\nprintf '%s\\n' '{second}'\nexec sleep 30\n"
            ),
        );
        let path_env = std::env::var_os("PATH").unwrap_or_default();
        let umbriel = Umbriel::isolated(script, vec![("PATH".into(), path_env)]);

        let (mut sub, killer) = umbriel.subscribe_outputs().unwrap();
        let list1 = sub.next().unwrap().unwrap();
        assert_eq!(list1.len(), 1);
        assert_eq!(list1[0].name, "DP-1");
        let list2 = sub.next().unwrap().unwrap();
        assert_eq!(list2.len(), 2);
        assert_eq!(list2[1].name, "DP-2");

        let start = Instant::now();
        killer.kill();
        assert!(sub.next().is_none());
        drop(sub);
        assert!(start.elapsed() < Duration::from_secs(2));
    }

    #[test]
    fn list02_windows_parses_umbriel_json_and_handles_errors() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("fake-umbriel");
        let payload = serde_json::json!([
            {
                "app_id": "app.zen_browser.zen",
                "title": "Docs — Zen Browser",
                "floating": false
            },
            {
                "app_id": "foot",
                "title": "Terminal"
            }
        ]);
        write_script(&script, &format!("#!/bin/sh\nprintf '%s\\n' '{payload}'\n"));
        let path_env = std::env::var_os("PATH").unwrap_or_default();
        let umbriel = Umbriel::isolated(script.clone(), vec![("PATH".into(), path_env.clone())]);

        let windows = umbriel.windows().unwrap();
        assert_eq!(windows.len(), 2);
        assert_eq!(windows[0].app_id, "app.zen_browser.zen");
        assert_eq!(windows[0].title, "Docs — Zen Browser");
        assert_eq!(windows[1].app_id, "foot");

        write_script(&script, "#!/bin/sh\necho 'no umbriel socket' >&2\nexit 1\n");
        let umbriel = Umbriel::isolated(script, vec![("PATH".into(), path_env)]);
        assert!(matches!(umbriel.windows(), Err(Error::Refused(_))));
    }

    #[test]
    fn list03_layers_parses_umbriel_json_and_handles_errors() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("fake-umbriel");
        let payload = serde_json::json!([
            {
                "namespace": "noctalia-bar-default",
                "layer": "top",
                "output": "eDP-1",
                "mapped": true
            },
            {
                "namespace": "noctalia-wallpaper",
                "layer": "background"
            }
        ]);
        write_script(&script, &format!("#!/bin/sh\nprintf '%s\\n' '{payload}'\n"));
        let path_env = std::env::var_os("PATH").unwrap_or_default();
        let umbriel = Umbriel::isolated(script.clone(), vec![("PATH".into(), path_env.clone())]);

        let layers = umbriel.layers().unwrap();
        assert_eq!(layers.len(), 2);
        assert_eq!(layers[0].namespace, "noctalia-bar-default");
        assert_eq!(layers[0].layer, "top");
        assert_eq!(layers[1].namespace, "noctalia-wallpaper");
        assert_eq!(layers[1].layer, "background");

        write_script(&script, "#!/bin/sh\necho 'no umbriel socket' >&2\nexit 1\n");
        let umbriel = Umbriel::isolated(script, vec![("PATH".into(), path_env)]);
        assert!(matches!(umbriel.layers(), Err(Error::Refused(_))));
    }

    #[test]
    fn list07_global_shortcuts_parses_umbriel_json_and_handles_errors() {
        let temp = tempfile::tempdir().unwrap();
        let script = temp.path().join("fake-umbriel");
        let payload = serde_json::json!([
            {
                "application": "com.github.wwmm.easyeffects",
                "live": true,
                "shortcuts": []
            },
            {
                "application": "org.example.App",
                "live": false,
                "shortcuts": [
                    {
                        "id": "push-to-talk",
                        "description": "Push to talk",
                        "trigger": null,
                        "candidate": "Shift+Super+M",
                        "source": "stored",
                        "conflict": "none",
                        "session": null,
                        "pending": false
                    }
                ]
            }
        ]);
        write_script(&script, &format!("#!/bin/sh\nprintf '%s\\n' '{payload}'\n"));
        let path_env = std::env::var_os("PATH").unwrap_or_default();
        let umbriel = Umbriel::isolated(script.clone(), vec![("PATH".into(), path_env.clone())]);

        let apps = umbriel.global_shortcuts().unwrap();
        assert_eq!(apps.len(), 2);
        assert_eq!(apps[0].application, "com.github.wwmm.easyeffects");
        assert!(apps[0].live);
        assert!(apps[0].shortcuts.is_empty());
        assert_eq!(apps[1].application, "org.example.App");
        assert!(!apps[1].live);
        assert_eq!(apps[1].shortcuts.len(), 1);
        assert_eq!(apps[1].shortcuts[0].id, "push-to-talk");
        assert_eq!(apps[1].shortcuts[0].description, "Push to talk");
        assert_eq!(apps[1].shortcuts[0].assigned_chord(), None);
        assert_eq!(
            apps[1].shortcuts[0].candidate_chord(),
            Some("Shift+Super+M")
        );
        assert_eq!(apps[1].shortcuts[0].conflict_kind(), None);

        write_script(&script, "#!/bin/sh\necho 'no umbriel socket' >&2\nexit 1\n");
        let umbriel = Umbriel::isolated(script, vec![("PATH".into(), path_env)]);
        assert!(matches!(umbriel.global_shortcuts(), Err(Error::Refused(_))));
    }
}
