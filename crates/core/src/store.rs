//! Backup, takeover, saving and restoring.

use std::collections::BTreeSet;
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use toml::Table;

use crate::layout::{self, Files, ROOT, SECTIONS};
use crate::merge::{self, External, Loaded};
use crate::umbriel::{Diagnostic, Validator};
use crate::{Error, IoContext, Result};

/// How the folder of a backup is named, in local time.
const STAMP: &str = "%Y-%m-%d_%H-%M-%S";
const PACKAGED: &str = "/usr/share/umbriel/config.toml";

#[derive(Debug, Clone)]
pub struct Store {
    pub config_dir: PathBuf,
    /// Holds backups and a copy of what the app last wrote.
    pub state_dir: PathBuf,
}

#[derive(Debug, PartialEq, Eq)]
pub enum Status {
    /// There is no user configuration. Taking over starts from the packaged one.
    Missing,
    /// A configuration the app did not write.
    Foreign,
    Managed,
    /// Written by the app, then changed by something else.
    Drifted(Vec<String>),
}

/// What taking over would do. Building one changes nothing on disk.
#[derive(Debug)]
pub struct Plan {
    pub loaded: Loaded,
    pub files: Files,
    pub warnings: Vec<Diagnostic>,
    /// Top-level keys whose effective value would change because an external file loses priority.
    pub changes: Vec<String>,
    sources: Files,
}

/// What a save did.
#[derive(Debug)]
pub struct Saved {
    pub warnings: Vec<Diagnostic>,
    /// The generated files as they were before, for [`Store::undo`].
    pub previous: Files,
}

/// A copy of the whole configuration folder.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Backup {
    pub path: PathBuf,
    /// Local time.
    pub created: jiff::civil::DateTime,
    /// Tells backups made within the same second apart, counted from 0.
    copy: u32,
}

impl Backup {
    /// `None` if this is not a folder named by [`Store::back_up`].
    fn at(path: PathBuf) -> Option<Self> {
        let name = path.file_name()?.to_str()?;
        let (stamp, rest) = name.split_at_checked("0000-00-00_00-00-00".len())?;
        let created = jiff::civil::DateTime::strptime(STAMP, stamp).ok()?;
        let copy = match rest {
            "" => 0,
            rest => rest.strip_prefix('-')?.parse().ok()?,
        };
        path.is_dir().then_some(Self {
            path,
            created,
            copy,
        })
    }
}

impl Store {
    pub fn root(&self) -> PathBuf {
        self.config_dir.join(ROOT)
    }

    fn manifest(&self) -> PathBuf {
        self.state_dir.join("last-written.json")
    }

    fn last_written(&self) -> Result<Option<Files>> {
        let path = self.manifest();
        match fs::read(&path) {
            Ok(bytes) => serde_json::from_slice(&bytes)
                .map(Some)
                .map_err(|e| Error::Parse(path, e.to_string())),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(Error::Io(path, e)),
        }
    }

    pub fn status(&self) -> Result<Status> {
        if fs::symlink_metadata(self.root()).is_err() {
            return Ok(Status::Missing);
        }
        let Some(written) = self.last_written()? else {
            return Ok(Status::Foreign);
        };
        let changed: Vec<String> = written
            .iter()
            .filter(|(name, text)| {
                fs::read_to_string(self.config_dir.join(name)).ok().as_ref() != Some(text)
            })
            .map(|(name, _)| name.clone())
            .collect();
        Ok(if changed.is_empty() {
            Status::Managed
        } else {
            Status::Drifted(changed)
        })
    }

    /// Reads the user's configuration, or the packaged one when there is none.
    pub fn load(&self) -> Result<Loaded> {
        if self.status()? == Status::Missing {
            merge::load(Path::new(PACKAGED))
        } else {
            merge::load(&self.root())
        }
    }

    pub fn plan(&self, sections: &[String], validator: &dyn Validator) -> Result<Plan> {
        let loaded = self.load()?;
        let files = layout::generate(&loaded.owned, &loaded.external, sections)?;
        let (warnings, effective) = self.check(&files, validator)?;
        let keys: std::collections::BTreeSet<_> =
            loaded.effective.keys().chain(effective.keys()).collect();
        let changes = keys
            .into_iter()
            .filter(|key| loaded.effective.get(*key) != effective.get(*key))
            .cloned()
            .collect();
        let sources = read_sources(&loaded)?;
        Ok(Plan {
            loaded,
            files,
            warnings,
            changes,
            sources,
        })
    }

    /// Backs up the whole configuration folder, then replaces it with the generated files.
    /// Returns the backup's location, or `None` when there was nothing to back up.
    pub fn take_over(&self, plan: &Plan) -> Result<Option<PathBuf>> {
        if read_sources(&plan.loaded)? != plan.sources {
            return Err(Error::ChangedSinceRead);
        }
        let backup = self.back_up()?;
        self.install(&plan.files)?;
        for path in &plan.loaded.absorbed {
            let Ok(relative) = path.strip_prefix(&self.config_dir) else {
                continue;
            };
            if !plan.files.contains_key(&*relative.to_string_lossy()) {
                fs::remove_file(path).at(path)?;
            }
        }
        Ok(backup)
    }

    /// Saves changed values. Refuses to overwrite edits made outside the app.
    pub fn save(
        &self,
        values: &Table,
        external: &[External],
        sections: &[String],
        validator: &dyn Validator,
    ) -> Result<Saved> {
        let previous = self.managed_files()?;
        let files = layout::generate(values, external, sections)?;
        let (warnings, _) = self.check(&files, validator)?;
        // Umbriel only warns about a wrong type or range and then ignores the value, so a warning
        // that was not there before means this save would not do what the user asked.
        let known = validator.validate(&self.root())?;
        let new: Vec<_> = warnings
            .iter()
            .filter(|w| !known.iter().any(|k| k.message == w.message))
            .cloned()
            .collect();
        if !new.is_empty() {
            return Err(Error::Rejected(new));
        }
        self.install(&files)?;
        Ok(Saved { warnings, previous })
    }

    /// Puts back the files a save replaced. Refuses to overwrite edits made outside the app.
    ///
    /// Umbriel is not asked to check them again: it was using exactly these files before, and an
    /// undo must not depend on a program that may be in trouble because of the save.
    pub fn undo(&self, previous: &Files) -> Result<()> {
        let current = self.managed_files()?;
        self.install(previous)?;
        for name in current.keys().filter(|name| !previous.contains_key(*name)) {
            let path = self.config_dir.join(name);
            fs::remove_file(&path).at(&path)?;
        }
        Ok(())
    }

    /// The generated files, if they are all still as the app wrote them.
    fn managed_files(&self) -> Result<Files> {
        match self.status()? {
            Status::Managed => Ok(self.last_written()?.unwrap_or_default()),
            Status::Drifted(files) => Err(Error::Drifted(files)),
            Status::Missing | Status::Foreign => Err(Error::NotManaged),
        }
    }

    /// Validates files in a staging folder and returns warnings and the values Umbriel would see.
    fn check(&self, files: &Files, validator: &dyn Validator) -> Result<(Vec<Diagnostic>, Table)> {
        let staging = self
            .state_dir
            .join(format!("staging-{}", std::process::id()));
        let result = (|| {
            for (name, text) in files {
                write_atomic(&staging.join(name), text)?;
            }
            let root = staging.join(ROOT);
            let diagnostics = validator.validate(&root)?;
            if diagnostics.iter().any(Diagnostic::is_error) {
                return Err(Error::Rejected(diagnostics));
            }
            Ok((diagnostics, merge::load(&root)?.effective))
        })();
        let _ = fs::remove_dir_all(&staging);
        result
    }

    /// Writes `config.toml` last, so Umbriel never reads a half-written set on first install.
    /// On failure, puts the previous contents back.
    fn install(&self, files: &Files) -> Result<()> {
        let root = files.get_key_value(ROOT);
        let ordered = files.iter().filter(|(name, _)| *name != ROOT).chain(root);
        let mut previous: Vec<(PathBuf, Option<String>)> = Vec::new();
        let result = (|| {
            for (name, text) in ordered {
                let path = self.config_dir.join(name);
                let old = match fs::read_to_string(&path) {
                    Ok(old) => Some(old),
                    Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
                    Err(e) => return Err(Error::Io(path, e)),
                };
                if old.as_ref() == Some(text) {
                    continue;
                }
                write_atomic(&path, text)?;
                previous.push((path, old));
            }
            let json = serde_json::to_string(files).map_err(|e| Error::Internal(e.to_string()))?;
            write_atomic(&self.manifest(), &json)
        })();
        if result.is_err() {
            for (path, old) in previous.into_iter().rev() {
                let _ = match old {
                    Some(old) => write_atomic(&path, &old),
                    None => fs::remove_file(&path).at(&path),
                };
            }
        }
        result
    }

    fn back_up(&self) -> Result<Option<PathBuf>> {
        if !self.config_dir.exists() {
            return Ok(None);
        }
        let backups = self.state_dir.join("backups");
        let stamp = jiff::ZonedDateTime::now().strftime(STAMP).to_string();
        let target = (0..)
            .map(|n| match n {
                0 => backups.join(&stamp),
                n => backups.join(format!("{stamp}-{n}")),
            })
            .find(|path| !path.exists())
            .expect("some name is free");
        // Copied under another name first, so an interrupted copy never looks like a backup.
        let partial = target.with_extension("partial");
        copy_dir(&self.config_dir, &partial)?;
        fs::rename(&partial, &target).at(&target)?;
        Ok(Some(target))
    }

    /// Backups, newest first. Anything else in their folder is left out.
    pub fn backups(&self) -> Result<Vec<Backup>> {
        let dir = self.state_dir.join("backups");
        if !dir.exists() {
            return Ok(Vec::new());
        }
        let mut found = Vec::new();
        for entry in fs::read_dir(&dir).at(&dir)? {
            found.extend(Backup::at(entry.at(&dir)?.path()));
        }
        found.sort_by_key(|backup| std::cmp::Reverse((backup.created, backup.copy)));
        Ok(found)
    }

    /// Puts a backup back after backing up the current state. The app then no longer manages the
    /// configuration. Returns the backup of the state that was replaced.
    ///
    /// On failure, puts the replaced state back.
    pub fn restore(&self, backup: &Path) -> Result<Option<PathBuf>> {
        if !self.backups()?.iter().any(|known| known.path == backup) {
            return Err(Error::NotABackup(backup.to_owned()));
        }
        let replaced = self.back_up()?;
        let result = self.put_back(backup);
        if let (Err(_), Some(replaced)) = (&result, &replaced) {
            let _ = copy_dir(replaced, &self.config_dir);
        }
        result.map(|()| replaced)
    }

    fn put_back(&self, backup: &Path) -> Result<()> {
        let mut obsolete = self.generated()?;
        // A backup can be from before there was a configuration.
        obsolete.insert(ROOT.into());
        copy_dir(backup, &self.config_dir)?;
        for name in obsolete.iter().filter(|name| !backup.join(name).exists()) {
            remove_if_present(&self.config_dir.join(name))?;
        }
        if !backup.join(SECTIONS).exists() {
            // Only succeeds when the folder is empty, which is the point.
            let _ = fs::remove_dir(self.config_dir.join(SECTIONS));
        }
        remove_if_present(&self.manifest())
    }

    /// Names of the generated files in the configuration folder. Once a backup of a managed folder
    /// was restored, they are no longer recorded and only their first line tells.
    fn generated(&self) -> Result<BTreeSet<String>> {
        let mut names: BTreeSet<String> = self
            .last_written()?
            .unwrap_or_default()
            .into_keys()
            .collect();
        let dir = self.config_dir.join(SECTIONS);
        if dir.is_dir() {
            for entry in fs::read_dir(&dir).at(&dir)? {
                let entry = entry.at(&dir)?;
                let text = fs::read_to_string(entry.path()).unwrap_or_default();
                if text.starts_with(layout::HEADER) {
                    names.insert(format!(
                        "{SECTIONS}/{}",
                        entry.file_name().to_string_lossy()
                    ));
                }
            }
        }
        Ok(names)
    }
}

fn remove_if_present(path: &Path) -> Result<()> {
    match fs::remove_file(path) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        result => result.at(path),
    }
}

fn read_sources(loaded: &Loaded) -> Result<Files> {
    loaded
        .absorbed
        .iter()
        .map(|path| {
            let text = fs::read_to_string(path).at(path)?;
            Ok((path.to_string_lossy().into_owned(), text))
        })
        .collect()
}

fn write_atomic(path: &Path, text: &str) -> Result<()> {
    let dir = path.parent().unwrap_or(Path::new("/"));
    fs::create_dir_all(dir).at(dir)?;
    let name = path.file_name().unwrap_or_default().to_string_lossy();
    let temporary = dir.join(format!(".{name}.umbriel-config-tmp"));
    let result = (|| {
        let mut file = fs::File::create(&temporary)?;
        file.write_all(text.as_bytes())?;
        file.sync_all()?;
        fs::rename(&temporary, path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result.at(path)
}

/// Copies a folder, with its `config.toml` last. Linked files are copied by content, so a backup
/// stays complete if the link's target changes. Linked folders stay links.
fn copy_dir(from: &Path, to: &Path) -> Result<()> {
    fs::create_dir_all(to).at(to)?;
    let mut entries: Vec<PathBuf> = fs::read_dir(from)
        .at(from)?
        .map(|entry| entry.map(|e| e.path()).at(from))
        .collect::<Result<_>>()?;
    entries.sort_by_key(|path| path.file_name() == Some(ROOT.as_ref()));
    for source in entries {
        let target = to.join(source.file_name().unwrap_or_default());
        let linked = fs::symlink_metadata(&source).at(&source)?.is_symlink();
        if source.is_file() {
            // Replace rather than write through, in case the target is a link.
            let temporary = target.with_added_extension("umbriel-config-tmp");
            fs::copy(&source, &temporary).at(&source)?;
            fs::rename(&temporary, &target).at(&target)?;
        } else if linked {
            if fs::symlink_metadata(&target).is_err() {
                let link = fs::read_link(&source).at(&source)?;
                let link = if link.is_relative() {
                    from.join(link)
                } else {
                    link
                };
                std::os::unix::fs::symlink(link, &target).at(&target)?;
            }
        } else if source.is_dir() {
            copy_dir(&source, &target)?;
        }
    }
    Ok(())
}
