//! Calls to the installed `umbriel` binary.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

use serde::Deserialize;
use toml::Value;

use crate::action::{self, Action};
use crate::monitors::Monitor;
use crate::schema::Schema;
use crate::{Error, Result, value};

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
}

impl Default for Umbriel {
    fn default() -> Self {
        Self {
            binary: "umbriel".into(),
            environment: None,
        }
    }
}

impl Umbriel {
    /// Calls `binary` with only these variables, so it cannot find the session this process runs in.
    pub fn isolated(binary: PathBuf, environment: Vec<(OsString, OsString)>) -> Self {
        Self {
            binary,
            environment: Some(environment),
        }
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
        command.output().map_err(Error::CannotRunUmbriel)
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

fn succeed(output: Output) -> Result<()> {
    if output.status.success() {
        return Ok(());
    }
    let text = [output.stdout, output.stderr].concat();
    Err(Error::Refused(
        String::from_utf8_lossy(&text).trim().to_owned(),
    ))
}
