//! The safe-write pipeline every change goes through.
//!
//! Applying a [`Plan`]:
//!
//! 1. checks each file still has exactly the text it had when the plan was
//!    made, and refuses otherwise (another tool or a person changed it);
//! 2. checks each new text is valid in the file's format;
//! 3. backs up each file, before and after, in iskillo's data folder;
//! 4. writes each file atomically (a temporary file in the same folder, then
//!    a rename), following a settings file that is a link to its target;
//! 5. reads each file back and checks it parses and is exactly what was
//!    planned, putting every file back if not;
//! 6. records the change in Activity (or, for an Undo plan, marks the entry
//!    undone).
//!
//! A plan's folders and links (see [`crate::folders`]) are checked in step 1
//! (what it adds isn't there yet; what it removes is exactly what was added)
//! and written before its files; a folder it removes is moved aside and only
//! deleted once everything else succeeded, so a failure puts it all back.
//!
//! Undo of an entry restores the exact bytes from its backup when the file
//! hasn't changed since. When later changes touched the same file, it
//! reverses only that entry's keys and keeps the rest; if one of those keys
//! changed since, it refuses rather than overwrite the newer change. A line
//! added to git's exclude list for a Just-me file stays while another Just-me
//! setting still depends on it.

use crate::activity::{ActivityEntry, ActivityFile, ActivityLog};
use crate::config_doc::{self, ConfigDoc, Format, KeyEdit};
use crate::folders;
use crate::git_ignore;
use crate::plan::{FileWrite, FolderWrite, Plan, Sharing, Step};
use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

/// Why a plan couldn't be applied, or an entry couldn't be undone. In every
/// case nothing was changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum WriteError {
    #[error(
        "{file} changed after this change was planned, so nothing was written. Look again and retry."
    )]
    ChangedSincePlanned { file: String },
    #[error(
        "{file} has changed since, so undoing this would overwrite a newer change. Nothing was changed."
    )]
    ChangedSince { file: String },
    #[error("the new {file} wouldn't be valid ({reason}), so nothing was written")]
    Invalid { file: String, reason: String },
    #[error("couldn't write {file}: {reason}")]
    Io { file: String, reason: String },
    #[error("there's no Activity entry {0}")]
    EntryNotFound(u64),
    #[error("Activity entry {0} was already undone")]
    AlreadyUndone(u64),
    #[error("couldn't read the Activity log {file}: {reason}")]
    ActivityUnreadable { file: String, reason: String },
}

/// Applies `plan` (see the module docs), stamping Activity with `now`.
pub(crate) fn apply(
    data_dir: &Path,
    now: String,
    plan: &Plan,
) -> Result<ActivityEntry, WriteError> {
    let mut log = ActivityLog::load(data_dir)?;
    if let Some(id) = plan.undoes {
        let entry = log.entry(id).ok_or(WriteError::EntryNotFound(id))?;
        if entry.undone_at.is_some() {
            return Err(WriteError::AlreadyUndone(id));
        }
    }

    for folder in &plan.folders {
        if !folders::still_possible(folder) {
            return Err(WriteError::ChangedSincePlanned {
                file: folder.at().shown.clone(),
            });
        }
    }
    for write in &plan.files {
        if read_optional(&write.file.path)? != write.before {
            return Err(WriteError::ChangedSincePlanned {
                file: write.file.shown.clone(),
            });
        }
        if let Some(after) = &write.after {
            config_doc::validate(write.format, after).map_err(|reason| WriteError::Invalid {
                file: write.file.shown.clone(),
                reason,
            })?;
        }
    }

    let (id, backup_dir) = match plan.undoes {
        Some(id) => (id, format!("backups/{id}/undo")),
        None => {
            let id = log.next_id();
            (id, format!("backups/{id}"))
        }
    };
    let mut files = Vec::new();
    for (n, write) in plan.files.iter().enumerate() {
        let name = write
            .file
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| "file".to_owned());
        let snapshot =
            |text: &Option<String>, suffix: &str| -> Result<Option<String>, WriteError> {
                let Some(text) = text else { return Ok(None) };
                let relative = format!("{backup_dir}/{n}-{name}.{suffix}");
                write_atomic(&log.backup_path(&relative), text.as_bytes())?;
                Ok(Some(relative))
            };
        files.push(ActivityFile {
            file: write.file.clone(),
            format: write.format,
            edits: write.edits.clone(),
            backup: snapshot(&write.before, "before")?,
            written: snapshot(&write.after, "after")?,
        });
    }

    let mut placed: Vec<folders::Done> = Vec::new();
    let undo_folders = |placed: Vec<folders::Done>| {
        for done in placed.into_iter().rev() {
            folders::roll_back(done);
        }
    };
    for folder in &plan.folders {
        match folders::perform(folder) {
            Ok(done) => placed.push(done),
            Err(e) => {
                undo_folders(placed);
                return Err(e);
            }
        }
    }
    let mut done: Vec<&FileWrite> = Vec::new();
    for write in &plan.files {
        let result =
            put(&write.file.path, write.after.as_deref()).and_then(|()| check_written(write));
        done.push(write);
        if let Err(e) = result {
            roll_back(&done);
            undo_folders(placed);
            return Err(e);
        }
    }

    let entry = match plan.undoes {
        Some(id) => log
            .mark_undone(id, now)
            .ok_or(WriteError::EntryNotFound(id))?,
        None => {
            let entry = ActivityEntry {
                id,
                at: now,
                summary: plan.summary.clone(),
                steps: plan.steps.clone(),
                files,
                folders: plan.folders.clone(),
                undone_at: None,
            };
            log.push(entry.clone());
            entry
        }
    };
    if let Err(e) = log.save() {
        roll_back(&done);
        undo_folders(placed);
        return Err(e);
    }
    for done in placed {
        folders::finish(done);
    }
    Ok(entry)
}

/// Works out the plan that undoes Activity entry `id`.
pub(crate) fn plan_undo(data_dir: &Path, id: u64) -> Result<Plan, WriteError> {
    let log = ActivityLog::load(data_dir)?;
    let entry = log.entry(id).ok_or(WriteError::EntryNotFound(id))?;
    if entry.undone_at.is_some() {
        return Err(WriteError::AlreadyUndone(id));
    }
    let mut undo_folders = Vec::new();
    for folder in entry.folders.iter().rev() {
        let changed = || WriteError::ChangedSince {
            file: folder.at().shown.clone(),
        };
        let reversed = match folder.clone() {
            FolderWrite::AddFolder { at, hash, .. } => FolderWrite::RemoveFolder { at, hash },
            FolderWrite::AddLink { at, target } => FolderWrite::RemoveLink { at, target },
            // Only Install adds folders, and Undo isn't undone.
            FolderWrite::RemoveFolder { .. } | FolderWrite::RemoveLink { .. } => {
                return Err(changed());
            }
        };
        if !folders::still_possible(&reversed) {
            return Err(changed());
        }
        undo_folders.push(reversed);
    }
    let mut files = Vec::new();
    for file in &entry.files {
        let changed = || WriteError::ChangedSince {
            file: file.file.shown.clone(),
        };
        let current = read_optional(&file.file.path)?;
        let written = file
            .written
            .as_deref()
            .map(|relative| read_backup(&log.backup_path(relative)))
            .transpose()?;
        let after = if current == written {
            // Nothing changed it since: put back the exact bytes.
            file.backup
                .as_deref()
                .map(|relative| read_backup(&log.backup_path(relative)))
                .transpose()?
        } else {
            // Later changes touched it: reverse only this entry's keys.
            let doc = ConfigDoc::parse(file.format, current.as_deref()).map_err(|_| changed())?;
            for edit in file.edits.iter().rev() {
                doc.reverse(edit).map_err(|_| changed())?;
            }
            Some(doc.text())
        };
        if file.format == Format::Lines
            && after.as_deref() == Some(current.as_deref().unwrap_or(""))
        {
            // The line is gone already: nothing to undo here.
            continue;
        }
        files.push(FileWrite {
            file: file.file.clone(),
            format: file.format,
            before: current,
            after,
            edits: file.edits.iter().rev().map(reversed).collect(),
        });
    }
    let mut kept: Vec<PathBuf> = Vec::new();
    for write in files.iter().filter(|write| write.format == Format::Lines) {
        if exclude_still_needed(&log, entry, &files, &write.file.path)? {
            kept.push(write.file.path.clone());
        }
    }
    files.retain(|write| !kept.contains(&write.file.path));
    Ok(Plan {
        summary: format!("Undo: {}", entry.summary),
        steps: entry
            .steps
            .iter()
            .map(|step| Step {
                change: step.change.reversed(),
                ..step.clone()
            })
            .collect(),
        files,
        folders: undo_folders,
        undoes: Some(id),
    })
}

/// Whether undoing `entry` (as `undo` writes it) must leave its line in the
/// git exclude list `exclude`, because a Just-me setting in that repo would
/// otherwise be offered for commit: later settings in the same file stay, or
/// another change that wasn't undone wrote a file there (a worktree's own).
fn exclude_still_needed(
    log: &ActivityLog,
    entry: &ActivityEntry,
    undo: &[FileWrite],
    exclude: &Path,
) -> Result<bool, WriteError> {
    let just_me_files = |of: &ActivityEntry| -> Vec<PathBuf> {
        of.steps
            .iter()
            .filter(|step| step.sharing == Some(Sharing::JustMe))
            .map(|step| step.file.path.clone())
            .filter(|path| git_ignore::exclude_file_for(path).as_deref() == Some(exclude))
            .collect()
    };
    let after_undo = |path: &Path| undo.iter().find(|write| write.file.path == path);
    for path in just_me_files(entry) {
        let Some(after) = after_undo(&path).and_then(|write| write.after.as_ref()) else {
            continue;
        };
        let before = entry
            .files
            .iter()
            .find(|file| file.file.path == path)
            .and_then(|file| file.backup.as_deref())
            .map(|relative| read_backup(&log.backup_path(relative)))
            .transpose()?;
        if before.as_ref() != Some(after) {
            return Ok(true);
        }
    }
    let stays = |path: &PathBuf| match after_undo(path) {
        Some(write) => write.after.is_some(),
        None => path.exists(),
    };
    Ok(log
        .newest_first()
        .iter()
        .filter(|other| other.id != entry.id && other.undone_at.is_none())
        .any(|other| just_me_files(other).iter().any(stays)))
}

fn reversed(edit: &KeyEdit) -> KeyEdit {
    KeyEdit {
        path: edit.path.clone(),
        before: edit.after.clone(),
        after: edit.before.clone(),
        index: None,
        created_parents: 0,
        element: edit.element,
    }
}

/// Writes `bytes` to `path` atomically: into a temporary file in the same
/// folder, flushed to disk, then renamed over `path`. A link is followed, so
/// the file it points to is replaced and the link stays. Keeps the file's
/// permissions.
pub(crate) fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), WriteError> {
    let io = |e: std::io::Error| WriteError::Io {
        file: path.display().to_string(),
        reason: e.to_string(),
    };
    let target = real_path(path).map_err(io)?;
    let folder = target
        .parent()
        .ok_or_else(|| io(std::io::Error::other("no parent folder")))?;
    fs::create_dir_all(folder).map_err(io)?;
    let mut temp = tempfile::Builder::new()
        .prefix(".iskillo-")
        .suffix(".tmp")
        .tempfile_in(folder)
        .map_err(io)?;
    temp.write_all(bytes).map_err(io)?;
    temp.as_file().sync_all().map_err(io)?;
    if let Ok(metadata) = fs::metadata(&target) {
        fs::set_permissions(temp.path(), metadata.permissions()).map_err(io)?;
    }
    temp.persist(&target).map_err(|e| io(e.error))?;
    Ok(())
}

/// Where writing to `path` really lands: the target of a link, else `path`.
fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::canonicalize(path),
        _ => Ok(path.to_path_buf()),
    }
}

/// Writes `text` to `path`, or removes the file when `text` is `None`.
fn put(path: &Path, text: Option<&str>) -> Result<(), WriteError> {
    match text {
        Some(text) => write_atomic(path, text.as_bytes()),
        None => match fs::remove_file(path) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(WriteError::Io {
                file: path.display().to_string(),
                reason: e.to_string(),
            }),
        },
    }
}

/// Reads a file back after writing: it must be exactly the planned text and
/// valid in its format.
fn check_written(write: &FileWrite) -> Result<(), WriteError> {
    let now = read_optional(&write.file.path)?;
    if now != write.after {
        return Err(WriteError::Io {
            file: write.file.shown.clone(),
            reason: "it didn't read back as written".to_owned(),
        });
    }
    if let Some(text) = &now {
        config_doc::validate(write.format, text).map_err(|reason| WriteError::Invalid {
            file: write.file.shown.clone(),
            reason,
        })?;
    }
    Ok(())
}

/// Puts each written file back as it was before the plan, best effort.
fn roll_back(done: &[&FileWrite]) {
    for write in done.iter().rev() {
        let _ = put(&write.file.path, write.before.as_deref());
    }
}

/// A file's text, or `None` when it doesn't exist.
pub(crate) fn read_optional(path: &Path) -> Result<Option<String>, WriteError> {
    match fs::read(path) {
        Ok(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| WriteError::Io {
                file: path.display().to_string(),
                reason: "it isn't UTF-8 text".to_owned(),
            }),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
        Err(e) => Err(WriteError::Io {
            file: path.display().to_string(),
            reason: e.to_string(),
        }),
    }
}

fn read_backup(path: &Path) -> Result<String, WriteError> {
    read_optional(path)?.ok_or_else(|| WriteError::Io {
        file: path.display().to_string(),
        reason: "the backup is missing".to_owned(),
    })
}
