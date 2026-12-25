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

#[derive(Debug, Clone, PartialEq, Eq)]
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

    /// Holds the name of the first backup.
    fn first_backup_file(&self) -> PathBuf {
        self.state_dir.join("first-backup")
    }

    fn previews_file(&self) -> PathBuf {
        self.state_dir.join("previews.json")
    }

    /// Active live previews recorded in the state folder.
    pub fn previews(&self) -> Result<BTreeSet<Vec<String>>> {
        let path = self.previews_file();
        match fs::read(&path) {
            Ok(bytes) => {
                serde_json::from_slice(&bytes).map_err(|e| Error::Parse(path, e.to_string()))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(BTreeSet::new()),
            Err(e) => Err(Error::Io(path, e)),
        }
    }

    /// Records the active live previews, removing the file when none are active.
    pub fn save_previews(&self, paths: &BTreeSet<Vec<String>>) -> Result<()> {
        if paths.is_empty() {
            remove_if_present(&self.previews_file())
        } else {
            let json = serde_json::to_string(paths).map_err(|e| Error::Internal(e.to_string()))?;
            write_atomic(&self.previews_file(), &json)
        }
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
        let files = layout::generate(
            &loaded.owned,
            &loaded.external,
            &loaded.effect_includes,
            sections,
        )?;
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
        effect_includes: &[PathBuf],
        sections: &[String],
        validator: &dyn Validator,
    ) -> Result<Saved> {
        let previous = self.managed_files()?;
        let files = layout::generate(values, external, effect_includes, sections)?;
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
        let earlier = self.backups()?;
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
        copy_dir(&self.config_dir, &partial, &mut Changes::new(&partial))?;
        fs::rename(&partial, &target).at(&target)?;
        if self.recorded_first(&earlier).is_none() {
            let first = earlier.last().map_or(&target, |backup| &backup.path);
            let name = first.file_name().unwrap_or_default().to_string_lossy();
            write_atomic(&self.first_backup_file(), &name)?;
        }
        Ok(Some(target))
    }

    /// The first backup, which has the user's original files, if it was recorded and still exists.
    /// Names cannot tell for sure: they are in local time, which can go back.
    fn recorded_first<'a>(&self, backups: &'a [Backup]) -> Option<&'a Backup> {
        let name = fs::read_to_string(self.first_backup_file()).ok()?;
        backups
            .iter()
            .find(|backup| backup.path.file_name() == Some(name.trim().as_ref()))
    }

    /// Deletes the oldest backups until `keep` are left, which is at least 1. The first one is never
    /// deleted and not counted. Call it once what `new` was made for has worked: until then, an
    /// older backup may still be needed. `new` always stays.
    pub fn delete_old_backups(&self, new: &Path, keep: u32) -> Result<()> {
        let backups = self.backups()?;
        let Some(first) = self.recorded_first(&backups).or(backups.last()) else {
            return Ok(());
        };
        let keep = usize::try_from(keep.max(1)).unwrap_or(usize::MAX);
        let others = keep - usize::from(first.path != new);
        let old: Vec<_> = backups
            .iter()
            .filter(|backup| backup.path != first.path && backup.path != new)
            .skip(others)
            .collect();
        for backup in old.into_iter().rev() {
            // Renamed first, so that a half-deleted copy never looks like a backup.
            let partial = backup.path.with_extension("partial");
            fs::rename(&backup.path, &partial).at(&backup.path)?;
            fs::remove_dir_all(&partial).at(&partial)?;
        }
        Ok(())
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
        let mut changes = Changes::new(&self.config_dir);
        match self.put_back(backup, &mut changes) {
            Ok(()) => changes.keep(),
            Err(error) => {
                changes.undo();
                if replaced.is_none() {
                    // There was no folder before. Only succeeds when it is empty.
                    let _ = fs::remove_dir(&self.config_dir);
                }
                return Err(error);
            }
        }
        Ok(replaced)
    }

    fn put_back(&self, backup: &Path, changes: &mut Changes) -> Result<()> {
        let mut obsolete = self.generated()?;
        // A backup can be from before there was a configuration.
        obsolete.insert(ROOT.into());
        copy_dir(backup, &self.config_dir, changes)?;
        let sections = self.config_dir.join(SECTIONS);
        // What a linked folder leads to is not in any backup, so nothing in there is deleted.
        let linked = is_link(&sections);
        let in_sections = |name: &String| Path::new(name).starts_with(SECTIONS);
        for name in &obsolete {
            if !is_present(&backup.join(name)) && !(linked && in_sections(name)) {
                changes.remove_file(&self.config_dir.join(name))?;
            }
        }
        if !is_present(&backup.join(SECTIONS)) {
            if linked && obsolete.iter().any(in_sections) {
                changes.remove_file(&sections)?;
            } else if !linked && is_empty_dir(&sections) {
                changes.set_aside(&sections)?;
            }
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

pub(crate) fn write_atomic(path: &Path, text: &str) -> Result<()> {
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

fn is_present(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn is_link(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_symlink())
}

/// Whether this is a folder itself, not a link to one.
fn is_real_dir(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok_and(|found| found.is_dir())
}

fn is_empty_dir(path: &Path) -> bool {
    fs::read_dir(path).is_ok_and(|mut entries| entries.next().is_none())
}

/// Records what is changed in a folder, so that exactly that can be undone.
struct Changes {
    /// Holds what was replaced until the end. Inside the folder, so that moving there and back is a
    /// rename. Only created when it is needed.
    aside: PathBuf,
    /// Each changed path, with where its previous file, link or folder is held.
    done: Vec<(PathBuf, Option<PathBuf>)>,
}

impl Changes {
    fn new(dir: &Path) -> Self {
        let aside = (0..)
            .map(|n| dir.join(format!(".umbriel-config-replaced-{n}")))
            .find(|path| !is_present(path))
            .expect("some name is free");
        Self {
            aside,
            done: Vec::new(),
        }
    }

    fn next_held(&self) -> Result<PathBuf> {
        fs::create_dir_all(&self.aside).at(&self.aside)?;
        Ok(self.aside.join(self.done.len().to_string()))
    }

    /// Call before creating or replacing a file or link. What is there stays until it is replaced.
    fn before_writing(&mut self, path: &Path) -> Result<()> {
        let held = if is_link(path) {
            let held = self.next_held()?;
            let link = fs::read_link(path).at(path)?;
            std::os::unix::fs::symlink(link, &held).at(&held)?;
            Some(held)
        } else if is_present(path) {
            let held = self.next_held()?;
            if let Err(error) = fs::copy(path, &held) {
                // Half a copy must not look like something that could not be put back.
                let _ = fs::remove_file(&held);
                return Err(Error::Io(path.to_owned(), error));
            }
            Some(held)
        } else {
            None
        };
        self.done.push((path.to_owned(), held));
        Ok(())
    }

    /// Moves whatever is there out of the way.
    fn set_aside(&mut self, path: &Path) -> Result<()> {
        let held = self.next_held()?;
        fs::rename(path, &held).at(path)?;
        self.done.push((path.to_owned(), Some(held)));
        Ok(())
    }

    /// Removes a file or link. Leaves a folder alone.
    fn remove_file(&mut self, path: &Path) -> Result<()> {
        if is_present(path) && !is_real_dir(path) {
            self.set_aside(path)?;
        }
        Ok(())
    }

    /// Makes sure there is a real folder. A link in its place is replaced.
    fn create_dir(&mut self, path: &Path) -> Result<()> {
        if is_real_dir(path) {
            return Ok(());
        }
        if is_link(path) {
            self.set_aside(path)?;
        }
        fs::create_dir(path).at(path)?;
        self.done.push((path.to_owned(), None));
        Ok(())
    }

    /// Everything went well, so what was replaced is no longer needed.
    fn keep(self) {
        let _ = fs::remove_dir_all(&self.aside);
    }

    /// Undoes as much as possible. Something that cannot be moved back stays where it is held.
    fn undo(self) {
        for (path, held) in self.done.into_iter().rev() {
            let _ = match held {
                Some(held) => fs::rename(held, &path),
                None if is_real_dir(&path) => fs::remove_dir(&path),
                None => fs::remove_file(&path),
            };
        }
        // Only succeeds when the folder is empty, which is the point.
        let _ = fs::remove_dir(&self.aside);
    }
}

/// Copies a folder, with its `config.toml` last. Linked files are copied by content, so a backup
/// stays complete if the link's target changes. Linked folders stay links.
///
/// Never writes through a link in `to`: a linked folder there is replaced by a real one, and the
/// other way round.
fn copy_dir(from: &Path, to: &Path, changes: &mut Changes) -> Result<()> {
    fs::create_dir_all(to).at(to)?;
    let mut entries: Vec<PathBuf> = fs::read_dir(from)
        .at(from)?
        .map(|entry| entry.map(|e| e.path()).at(from))
        .collect::<Result<_>>()?;
    entries.sort();
    entries.sort_by_key(|path| path.file_name() == Some(ROOT.as_ref()));
    for source in entries {
        let target = to.join(source.file_name().unwrap_or_default());
        if source.is_file() {
            // Replace rather than write through, in case the target is a link.
            replace(&target, changes, |new| {
                fs::copy(&source, new).map(|_| ()).at(&source)
            })?;
        } else if is_link(&source) {
            let link = from.join(fs::read_link(&source).at(&source)?);
            if is_real_dir(&target) {
                changes.set_aside(&target)?;
            }
            replace(&target, changes, |new| {
                std::os::unix::fs::symlink(&link, new).at(new)
            })?;
        } else if source.is_dir() {
            changes.create_dir(&target)?;
            copy_dir(&source, &target, changes)?;
        }
    }
    Ok(())
}

/// Puts a new file or link in place in one step.
fn replace(
    target: &Path,
    changes: &mut Changes,
    create: impl FnOnce(&Path) -> Result<()>,
) -> Result<()> {
    if is_real_dir(target) {
        let error = std::io::ErrorKind::IsADirectory.into();
        return Err(Error::Io(target.to_owned(), error));
    }
    let temporary = target.with_added_extension("umbriel-config-tmp");
    let result = (|| {
        create(&temporary)?;
        changes.before_writing(target)?;
        fs::rename(&temporary, target).at(target)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&temporary);
    }
    result
}
