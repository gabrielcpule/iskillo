//! Activity: the log of every change iskillo made, kept in iskillo's own data
//! folder (ADR 0004) with a backup of each file before and after.
//!
//! Layout of the data folder:
//!
//! ```text
//! activity.json                       the log, oldest entry first
//! backups/<id>/<n>-<file>.before      file n as it was before entry <id>
//! backups/<id>/<n>-<file>.after       file n as entry <id> left it
//! backups/<id>/undo/<n>-<file>.before file n just before entry <id> was undone
//! backups/<id>/folders/<n>-<name>     a folder Uninstall or Unpin kept
//! write.lock                          held (OS lock) while a change is made
//! ```
//!
//! Nothing here is needed for a Harness to run: deleting the folder only
//! loses the history and the ability to undo. iskillo never removes backups
//! on its own; Clear history ([`crate::history`]) removes those of finished
//! entries when the user asks, and marks each `historyClearedAt`.

use crate::config_doc::{Format, KeyEdit};
use crate::plan::{FolderWrite, PlanNote, Step};
use crate::{ShownPath, WriteError};
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::{Path, PathBuf};

const LOG: &str = "activity.json";
const LOG_VERSION: u32 = 1;

/// One change iskillo made, with its files and whether it was undone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityEntry {
    /// Counts up from 1; `iskillo undo <id>` takes it.
    pub id: u64,
    /// When the change was made, as an RFC 3339 UTC time.
    pub at: String,
    /// What happened, as the plan's summary said it.
    pub summary: String,
    pub steps: Vec<Step>,
    /// Every file the change wrote ("Show files (N)").
    pub files: Vec<ActivityFile>,
    /// The folders and links it added or removed (Install).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<FolderWrite>,
    /// Set while the change is being made, so one that iskillo didn't live to
    /// finish shows in Activity and can be undone. Every change is logged
    /// like this before its first write.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub unfinished: bool,
    /// Set while the change is being undone, so an Undo that iskillo didn't
    /// live to finish shows in Activity and can be finished by undoing again.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undoing: bool,
    /// When the change was undone, if it was.
    pub undone_at: Option<String>,
    /// When Clear history removed its backups, if it did: from then on its
    /// Undo is refused ([`WriteError::HistoryCleared`]). Never set on an
    /// entry iskillo didn't finish, or didn't finish undoing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub history_cleared_at: Option<String>,
    /// What the plan said it could also reach that iskillo can't check.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<PlanNote>,
}

/// One file an Activity entry wrote.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ActivityFile {
    pub file: ShownPath,
    pub format: Format,
    /// The keys the change edited.
    pub edits: Vec<KeyEdit>,
    /// The backup of the file from before the change, relative to the data
    /// folder. `None` when the change created the file.
    pub backup: Option<String>,
    /// The file as the change left it, relative to the data folder. `None`
    /// when the change removed the file.
    pub written: Option<String>,
    /// Set while the change hasn't got to this file yet. Cleared (and saved)
    /// right before it's written, so the Undo of a change that stopped leaves
    /// alone a file it never wrote, whoever changed it since.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub not_reached: bool,
    /// Set (and saved) once an Undo has put this file back, so an Undo that
    /// stopped and is finished later skips it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub undone: bool,
}

/// An Activity entry as it's shown outside the core (the app's webview):
/// all of it but each file's `edits`, the keys' values before and after,
/// which are pieces of settings files (#79). The log on disk keeps them, for
/// Undo; the UI never reads them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShownEntry(pub ActivityEntry);

impl From<ActivityEntry> for ShownEntry {
    fn from(entry: ActivityEntry) -> ShownEntry {
        ShownEntry(entry)
    }
}

impl std::ops::Deref for ShownEntry {
    type Target = ActivityEntry;
    fn deref(&self) -> &ActivityEntry {
        &self.0
    }
}

impl Serialize for ShownEntry {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        // Everything the entry serializes, so a field added later is shown
        // too, less the values.
        let mut value = serde_json::to_value(&self.0).map_err(serde::ser::Error::custom)?;
        if let Some(files) = value
            .get_mut("files")
            .and_then(serde_json::Value::as_array_mut)
        {
            for file in files
                .iter_mut()
                .filter_map(serde_json::Value::as_object_mut)
            {
                file.remove("edits");
            }
        }
        value.serialize(serializer)
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
struct LogFile {
    version: u32,
    entries: Vec<ActivityEntry>,
}

/// The Activity log of one data folder.
#[derive(Clone)]
pub(crate) struct ActivityLog {
    data_dir: PathBuf,
    entries: Vec<ActivityEntry>,
}

impl ActivityLog {
    /// Reads the log; a data folder without one has an empty log.
    pub(crate) fn load(data_dir: &Path) -> Result<ActivityLog, WriteError> {
        let file = data_dir.join(LOG);
        let entries = match fs::read_to_string(&file) {
            Ok(text) => {
                let log: LogFile =
                    crate::parse::json(&text).map_err(|e| WriteError::ActivityUnreadable {
                        file: file.display().to_string(),
                        reason: e.to_string(),
                    })?;
                log.entries
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Vec::new(),
            Err(e) => {
                return Err(WriteError::ActivityUnreadable {
                    file: file.display().to_string(),
                    reason: e.to_string(),
                });
            }
        };
        Ok(ActivityLog {
            data_dir: data_dir.to_path_buf(),
            entries,
        })
    }

    /// Every entry, newest first.
    pub(crate) fn newest_first(&self) -> Vec<ActivityEntry> {
        self.entries.iter().rev().cloned().collect()
    }

    pub(crate) fn entry(&self, id: u64) -> Option<&ActivityEntry> {
        self.entries.iter().find(|entry| entry.id == id)
    }

    pub(crate) fn next_id(&self) -> u64 {
        self.entries.iter().map(|e| e.id).max().unwrap_or(0) + 1
    }

    pub(crate) fn push(&mut self, entry: ActivityEntry) {
        self.entries.push(entry);
    }

    /// Takes entry `id` out again (a change that failed and was put back).
    pub(crate) fn remove(&mut self, id: u64) {
        self.entries.retain(|entry| entry.id != id);
    }

    /// Marks entry `id` unfinished again (a change that failed and couldn't
    /// all be put back).
    pub(crate) fn mark_unfinished(&mut self, id: u64) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.unfinished = true;
        }
    }

    /// Marks entry `id` as being undone, or not any more (then no file of it
    /// counts as put back). Either way it isn't undone yet.
    pub(crate) fn set_undoing(&mut self, id: u64, undoing: bool) {
        if let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) {
            entry.undoing = undoing;
            entry.undone_at = None;
            if !undoing {
                entry.files.iter_mut().for_each(|file| file.undone = false);
            }
        }
    }

    /// Changes entry `id`'s record of the file at `path`.
    pub(crate) fn update_file(&mut self, id: u64, path: &Path, change: impl Fn(&mut ActivityFile)) {
        let Some(entry) = self.entries.iter_mut().find(|entry| entry.id == id) else {
            return;
        };
        entry
            .files
            .iter_mut()
            .filter(|file| file.file.path == path)
            .for_each(change);
    }

    /// Marks entry `id` undone at `at`, returning it.
    pub(crate) fn mark_undone(&mut self, id: u64, at: String) -> Option<ActivityEntry> {
        let entry = self.entries.iter_mut().find(|entry| entry.id == id)?;
        entry.undone_at = Some(at);
        entry.undoing = false;
        entry.files.iter_mut().for_each(|file| file.undone = false);
        Some(entry.clone())
    }

    /// Every entry, oldest first.
    pub(crate) fn entries(&self) -> &[ActivityEntry] {
        &self.entries
    }

    /// Marks each entry in `ids` as having had its backups cleared at `at`.
    pub(crate) fn mark_history_cleared(&mut self, ids: &[u64], at: &str) {
        self.entries
            .iter_mut()
            .filter(|entry| ids.contains(&entry.id))
            .for_each(|entry| entry.history_cleared_at = Some(at.to_owned()));
    }

    /// Writes the log back, atomically.
    pub(crate) fn save(&self) -> Result<(), WriteError> {
        let log = LogFile {
            version: LOG_VERSION,
            entries: self.entries.clone(),
        };
        let text = serde_json::to_string_pretty(&log).expect("the log serializes") + "\n";
        crate::writes::write_atomic(&self.data_dir.join(LOG), text.as_bytes())
    }

    /// The absolute path of a backup named in an entry.
    pub(crate) fn backup_path(&self, relative: &str) -> PathBuf {
        relative
            .split('/')
            .fold(self.data_dir.clone(), |path, part| path.join(part))
    }
}
