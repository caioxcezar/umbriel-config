//! Looks for newer versions of this app in its repository on GitHub (REL-001). Downloads nothing.

use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use toml::{Table, Value};

use crate::Result;
use crate::store::write_atomic;

const REPOSITORY: &str = env!("CARGO_PKG_REPOSITORY");
/// The time between two checks.
const DAY: Duration = Duration::from_secs(24 * 60 * 60);
/// Longer replies are not read. Usual ones have a few thousand bytes.
const MAX_REPLY: u64 = 1024 * 1024;

const LAST_CHECK: &str = "last_check";
const LATEST: &str = "latest";
const DISMISSED: &str = "dismissed";

/// The numbers of a version, which compare as numbers: 0.10.0 is newer than 0.9.0.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version([u64; 3]);

impl Version {
    /// Reads `1.2.3` and nothing else.
    pub fn parse(text: &str) -> Option<Self> {
        let numbers: Vec<u64> = text
            .split('.')
            .map(|part| part.parse().ok())
            .collect::<Option<_>>()?;
        let version = Self(numbers.try_into().ok()?);
        // Other spellings, such as 1.02.3, would lead to a page that does not exist.
        (version.to_string() == text).then_some(version)
    }

    /// The version of this app. Only its numbers count.
    pub fn running() -> Option<Self> {
        Self::parse(env!("CARGO_PKG_VERSION").split(['-', '+']).next()?)
    }

    /// The page of this release. Built here, so that no reply can lead anywhere else.
    pub fn page(&self) -> String {
        format!("{REPOSITORY}/releases/tag/v{self}")
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [major, minor, patch] = self.0;
        write!(f, "{major}.{minor}.{patch}")
    }
}

/// The version of the release in GitHub's reply, unless it is a draft, a pre-release or anything
/// unexpected.
pub fn released(reply: &str) -> Option<Version> {
    let reply: serde_json::Value = serde_json::from_str(reply).ok()?;
    let is_final = ["draft", "prerelease"]
        .iter()
        .all(|key| reply[*key].as_bool() == Some(false));
    let tag = reply["tag_name"].as_str().filter(|_| is_final)?;
    Version::parse(tag.strip_prefix('v')?)
}

/// What is remembered between starts, in the state folder of the app.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Updates {
    file: PathBuf,
    /// In seconds since 1970.
    last_check: Option<u64>,
    latest: Option<Version>,
    dismissed: Option<Version>,
}

impl Updates {
    /// What cannot be read counts as not there.
    pub fn load(state_dir: &Path) -> Self {
        let file = state_dir.join("updates.toml");
        let stored = fs::read_to_string(&file)
            .ok()
            .and_then(|text| text.parse::<Table>().ok())
            .unwrap_or_default();
        let version = |key| {
            let text = stored.get(key).and_then(Value::as_str)?;
            Version::parse(text)
        };
        Self {
            last_check: stored
                .get(LAST_CHECK)
                .and_then(Value::as_integer)
                .and_then(|seconds| seconds.try_into().ok()),
            latest: version(LATEST),
            dismissed: version(DISMISSED),
            file,
        }
    }

    /// The version to tell people about.
    pub fn notice(&self, running: Version) -> Option<Version> {
        self.latest
            .filter(|latest| *latest > running && Some(*latest) > self.dismissed)
    }

    /// How long to wait until the next check.
    pub fn wait(&self, now: SystemTime) -> Duration {
        let Some(last) = self.last_check else {
            return Duration::ZERO;
        };
        // A time far in the future comes from a clock that was wrong.
        let passed = Duration::from_secs(seconds(now).abs_diff(last));
        DAY.saturating_sub(passed)
    }

    /// Whether to check now. Records the check before it is made, so that failed ones count too.
    /// Without a record there is no check, because the next start would make another one.
    pub fn begin(&mut self, now: SystemTime) -> bool {
        self.refresh();
        if !self.wait(now).is_zero() {
            return false;
        }
        self.last_check = Some(seconds(now));
        self.save().is_ok()
    }

    pub fn found(&mut self, version: Version) -> Result<()> {
        self.refresh();
        self.latest = Some(version);
        self.save()
    }

    /// Stays silent about this version and older ones from now on.
    pub fn dismiss(&mut self, version: Version) -> Result<()> {
        self.refresh();
        self.dismissed = self.dismissed.max(Some(version));
        self.save()
    }

    /// Another window of the app may have written the file.
    fn refresh(&mut self) {
        let Some(folder) = self.file.parent() else {
            return;
        };
        let stored = Self::load(folder);
        self.last_check = stored.last_check.or(self.last_check);
        self.latest = stored.latest.or(self.latest);
        self.dismissed = stored.dismissed.max(self.dismissed);
    }

    fn save(&self) -> Result<()> {
        let mut table = Table::new();
        if let Some(seconds) = self.last_check.and_then(|s| i64::try_from(s).ok()) {
            table.insert(LAST_CHECK.into(), seconds.into());
        }
        for (key, version) in [(LATEST, self.latest), (DISMISSED, self.dismissed)] {
            if let Some(version) = version {
                table.insert(key.into(), version.to_string().into());
            }
        }
        write_atomic(&self.file, &table.to_string())
    }
}

fn seconds(time: SystemTime) -> u64 {
    time.duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_secs()
}

/// A request that can be stopped from another thread.
#[derive(Default)]
pub struct Request {
    stopped: AtomicBool,
    child: Mutex<Option<Child>>,
}

impl Request {
    /// Asks GitHub for the newest release and waits for the reply.
    pub fn ask(&self) -> Option<String> {
        self.run(&mut curl())
    }

    /// Never waits.
    pub fn stop(&self) {
        self.stopped.store(true, Ordering::SeqCst);
        // If `run` has the lock, it looks at `stopped` once it has given it back.
        if let Ok(mut child) = self.child.try_lock()
            && let Some(child) = child.as_mut()
        {
            let _ = child.kill();
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// What the program prints, if it succeeds.
    fn run(&self, program: &mut Command) -> Option<String> {
        if self.is_stopped() {
            return None;
        }
        let mut child = program
            .stdin(Stdio::null())
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .ok()?;
        let output = child.stdout.take();
        *self.child.lock().ok()? = Some(child);
        if self.is_stopped() {
            self.stop();
        }
        let mut reply = Vec::new();
        let read = output?.take(MAX_REPLY + 1).read_to_end(&mut reply);
        let complete = read.is_ok() && reply.len() as u64 <= MAX_REPLY;
        let mut child = self.child.lock().ok()?.take()?;
        if !complete {
            let _ = child.kill();
        }
        let succeeded = child.wait().is_ok_and(|status| status.success());
        if !succeeded || !complete || self.is_stopped() {
            return None;
        }
        String::from_utf8(reply).ok()
    }
}

/// The request holds nothing about the person: a fixed address and the name of the app.
fn curl() -> Command {
    let repository = REPOSITORY.trim_start_matches("https://github.com/");
    let mut curl = Command::new("curl");
    // Must come first. Leaves out the user's own options, which could add names or passwords.
    curl.arg("--disable")
        .args(["--silent", "--fail", "--proto", "=https"])
        .args(["--connect-timeout", "10", "--max-time", "20"])
        .args(["--max-filesize", &MAX_REPLY.to_string()])
        .args(["--user-agent", "umbriel-config"])
        .args(["--header", "Accept: application/vnd.github+json"])
        .arg(format!(
            "https://api.github.com/repos/{repository}/releases/latest"
        ));
    curl
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;
    use std::time::Instant;

    use super::*;

    fn version(text: &str) -> Version {
        Version::parse(text).unwrap()
    }

    fn reply(tag: &str, draft: bool, prerelease: bool) -> String {
        serde_json::json!({
            "tag_name": tag, "draft": draft, "prerelease": prerelease,
            "html_url": "https://example.org/elsewhere",
        })
        .to_string()
    }

    fn at(seconds: u64) -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(seconds)
    }

    fn shell(script: &str) -> Command {
        let mut shell = Command::new("sh");
        shell.args(["-c", script]);
        shell
    }

    #[test]
    fn rel06_versions_compare_by_their_numbers() {
        assert!(version("0.10.0") > version("0.9.0"));
        assert!(version("1.0.0") > version("0.99.99"));
        assert!(version("0.1.10") > version("0.1.9"));
        assert_eq!(version("0.1.0"), version("0.1.0"));
        for text in [
            "",
            "1",
            "1.2",
            "1.2.3.4",
            "1.02.3",
            "+1.2.3",
            "1.2.3-rc.1",
            "1.2.x",
            "1.2.99999999999999999999",
        ] {
            assert_eq!(Version::parse(text), None, "{text}");
        }
        assert!(Version::running().is_some());
    }

    #[test]
    fn rel06_only_final_releases_with_a_usual_tag_count() {
        assert_eq!(
            released(&reply("v0.10.0", false, false)),
            Some(version("0.10.0"))
        );
        for unexpected in [
            reply("v0.10.0", true, false),
            reply("v0.10.0", false, true),
            reply("v0.10.0-rc.1", false, false),
            reply("0.10.0", false, false),
            reply("v0.10.0/../../../../elsewhere", false, false),
            r#"{"tag_name": "v0.10.0"}"#.into(),
            r#"{"message": "Not Found", "status": "404"}"#.into(),
            r#"{"tag_name": 5, "draft": false, "prerelease": false}"#.into(),
            "[]".into(),
            "<html>".into(),
            String::new(),
        ] {
            assert_eq!(released(&unexpected), None, "{unexpected}");
        }
    }

    #[test]
    fn rel06_the_link_leads_to_this_repository() {
        let found = released(&reply("v0.10.0", false, false)).unwrap();
        assert_eq!(
            found.page(),
            "https://github.com/caioxcezar/umbriel-config/releases/tag/v0.10.0"
        );
    }

    #[test]
    fn rel06_one_check_a_day_also_across_restarts() {
        let temp = tempfile::tempdir().unwrap();
        let start = 1_800_000_000;
        let day = DAY.as_secs();
        let mut updates = Updates::load(temp.path());
        assert!(updates.begin(at(start)));
        assert!(!updates.begin(at(start)));
        let mut restarted = Updates::load(temp.path());
        assert!(!restarted.begin(at(start + day - 1)));
        assert_eq!(restarted.wait(at(start + day - 1)), Duration::from_secs(1));
        // A clock that was set back a little is no reason to ask again.
        assert!(!restarted.begin(at(start - 60)));
        assert!(restarted.begin(at(start + day)));
        // The other window knows.
        assert!(!updates.begin(at(start + day)));
        // A clock that was wrong does not stop the checks for good.
        assert!(restarted.begin(at(start - 9 * day)));
    }

    #[test]
    fn rel06_no_check_that_cannot_be_recorded() {
        let temp = tempfile::tempdir().unwrap();
        let file = temp.path().join("file");
        fs::write(&file, "").unwrap();
        let mut updates = Updates::load(&file);
        assert!(!updates.begin(at(1_800_000_000)));
    }

    #[test]
    fn rel06_dismissed_until_there_is_a_newer_version() {
        let temp = tempfile::tempdir().unwrap();
        let running = version("0.9.0");
        let mut updates = Updates::load(temp.path());
        assert_eq!(updates.notice(running), None);
        for old in ["0.8.0", "0.9.0"] {
            updates.found(version(old)).unwrap();
            assert_eq!(updates.notice(running), None, "{old}");
        }
        updates.found(version("0.10.0")).unwrap();
        let mut updates = Updates::load(temp.path());
        assert_eq!(updates.notice(running), Some(version("0.10.0")));
        assert_eq!(updates.notice(version("0.10.0")), None);

        updates.dismiss(version("0.10.0")).unwrap();
        let mut updates = Updates::load(temp.path());
        assert_eq!(updates.notice(running), None);
        updates.found(version("0.10.0")).unwrap();
        assert_eq!(updates.notice(running), None);
        updates.found(version("0.10.1")).unwrap();
        assert_eq!(updates.notice(running), Some(version("0.10.1")));
    }

    #[test]
    fn rel06_a_damaged_file_counts_as_empty() {
        let temp = tempfile::tempdir().unwrap();
        for text in [
            "not toml",
            "last_check = -1\nlatest = 5\ndismissed = \"x\"\n",
        ] {
            fs::write(temp.path().join("updates.toml"), text).unwrap();
            let mut updates = Updates::load(temp.path());
            assert_eq!(updates.notice(version("0.0.1")), None);
            assert!(updates.begin(at(1_800_000_000)), "{text}");
        }
    }

    #[test]
    fn rel06_failed_and_too_long_replies_are_ignored() {
        let run = |script: &str| Request::default().run(&mut shell(script));
        assert_eq!(run("printf hello").as_deref(), Some("hello"));
        assert_eq!(run("printf hello; exit 22"), None);
        assert_eq!(run("printf '\\377'"), None);
        // Endless, so it must be cut off.
        assert_eq!(run("exec cat /dev/zero"), None);
        let missing = &mut Command::new("umbriel-config-no-such-program");
        assert_eq!(Request::default().run(missing), None);
    }

    #[test]
    fn rel06_a_request_can_be_stopped() {
        let request = Arc::new(Request::default());
        let running = request.clone();
        let start = Instant::now();
        let thread = std::thread::spawn(move || running.run(&mut shell("exec sleep 30")));
        while request.child.lock().unwrap().is_none() {
            std::thread::sleep(Duration::from_millis(1));
        }
        request.stop();
        assert_eq!(thread.join().unwrap(), None);
        assert!(start.elapsed() < Duration::from_secs(10));
        // And one that was stopped first does not begin.
        assert_eq!(request.run(&mut shell("printf hello")), None);
    }

    #[test]
    fn rel06_the_request_holds_nothing_personal() {
        let curl = curl();
        let args: Vec<_> = curl.get_args().map(|arg| arg.to_str().unwrap()).collect();
        assert_eq!(
            args,
            [
                "--disable",
                "--silent",
                "--fail",
                "--proto",
                "=https",
                "--connect-timeout",
                "10",
                "--max-time",
                "20",
                "--max-filesize",
                "1048576",
                "--user-agent",
                "umbriel-config",
                "--header",
                "Accept: application/vnd.github+json",
                "https://api.github.com/repos/caioxcezar/umbriel-config/releases/latest",
            ]
        );
    }
}
