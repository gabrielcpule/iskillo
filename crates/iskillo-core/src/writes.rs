//! The safe-write pipeline every change goes through.
//!
//! Applying a [`Plan`]:
//!
//! 1. checks each file still has exactly the text it had when the plan was
//!    made, and refuses otherwise (another tool or a person changed it);
//! 2. checks each new text is valid in the file's format;
//! 3. backs up each file, before and after, in iskillo's data folder;
//! 4. logs the change in Activity as started (`unfinished`; for an Undo
//!    plan, marks the entry `undoing`);
//! 5. writes each file atomically (a temporary file in the same folder, then
//!    a rename), following a settings file that is a link to its target,
//!    unless it's a Project's file that leads outside the Project (see
//!    [`crate::read::Fence`]): that's refused in step 1 and again right
//!    before writing, at Undo too;
//! 6. reads each file back and checks it parses and is exactly what was
//!    planned, putting every file back (and taking the entry out) if not;
//! 7. marks the entry finished (or, for an Undo plan, undone).
//!
//! A plan's folders and links (see [`crate::folders`]) are checked in step 1
//! (what it adds isn't there yet; what it removes is exactly what was added);
//! a folder it removes is moved aside and only deleted once everything else
//! succeeded, so a failure puts it all back. The order keeps a Skill off
//! wherever it's meant to be off, even if iskillo stops halfway, and a Just-me
//! value out of git: lines in git's exclude list are written first (and
//! taken out last); then a change
//! that adds folders writes the switches that turn off first, then the
//! folders and links, then the rest (other switches and the lock); Undo
//! removes the folders first, then puts the files back, except that an Undo
//! with folders writes a switch that turns a Skill off before them (undoing
//! Unpin, the Library entry goes off in Codex before the pinned copy is
//! back), and that a folder the change made (`RemoveEmptyFolder`) goes last,
//! once the files it put there are back (Install's marketplace catalogue).
//!
//! Step 4 is there so a change that stopped halfway (iskillo killed, the
//! computer off) can be undone: the entry records each file as the change
//! reaches it (saved right before writing it), and its Undo looks only at
//! those, so a file it never wrote stays as whoever changed it since left it.
//! It also clears away a folder copy the change left half made or moved
//! aside. An Undo records each file it put back (saved right after), so one
//! that stopped is finished by undoing again, even where it had to reverse
//! keys rather than restore bytes. A change that fails and can't all be put
//! back stays in Activity, unfinished. The caller holds the data folder's
//! lock (`data_lock`) for all of it.
//!
//! Undo of an entry restores the exact bytes from its backup when the file
//! hasn't changed since. When later changes touched the same file, it
//! reverses only that entry's keys and keeps the rest; if one of those keys
//! changed since, it refuses rather than overwrite the newer change. A line
//! added to git's exclude list for a Just-me file stays while another Just-me
//! setting still depends on it.

use crate::Harness;
use crate::ShownPath;
use crate::activity::{ActivityEntry, ActivityFile, ActivityLog};
use crate::config_doc::{self, ConfigDoc, Format, KeyEdit};
use crate::folders;
use crate::git_ignore;
use crate::plan::{Change, FileWrite, FolderWrite, Plan, Sharing, Step};
use crate::read::{Fence, Refused};
use std::fs;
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
    #[error(
        "{item} was turned on or off in {harness} after it was installed, so undoing the install would overwrite that. Undo that change first (in Activity), or switch it back in My setup, then undo the install. Nothing was changed."
    )]
    SwitchedSince { item: String, harness: Harness },
    #[error(
        "{file} is shared through git, so it can't hold a Just-me setting. Nothing was changed."
    )]
    SharedThroughGit { file: String },
    #[error(
        "{file} is in the project but leads outside it through a link, so iskillo won't write there. Nothing was changed."
    )]
    OutsideProject { file: String },
    #[error(
        "{folder} changed after this change was planned, so nothing was copied from it or written. Look again and retry."
    )]
    FolderChangedSincePlanned { folder: String },
    #[error("the new {file} wouldn't be valid ({reason}), so nothing was written")]
    Invalid { file: String, reason: String },
    #[error("couldn't write {file}: {reason}")]
    Io { file: String, reason: String },
    #[error("there's no Activity entry {0}")]
    EntryNotFound(u64),
    #[error("Activity entry {0} was already undone")]
    AlreadyUndone(u64),
    #[error(
        "Activity entry {0} can't be undone: its history was cleared, so its backups are gone. Nothing was changed."
    )]
    HistoryCleared(u64),
    #[error("couldn't read the Activity log {file}: {reason}")]
    ActivityUnreadable { file: String, reason: String },
    #[error(
        "another iskillo window or command is making a change right now, so nothing was changed. Try again in a moment."
    )]
    Busy,
    #[error(
        "iskillo's data folder {folder} can't be locked ({reason}), so changes are refused: without the lock, two iskillo windows or commands could overwrite each other's changes. Nothing was changed."
    )]
    CantLock { folder: String, reason: String },
}

/// Applies `plan` (see the module docs), stamping Activity with `now`.
/// `home` is the user's home, for where each Project's files must stay.
pub(crate) fn apply(
    data_dir: &Path,
    home: &Path,
    now: String,
    plan: &Plan,
) -> Result<ActivityEntry, WriteError> {
    apply_watched(data_dir, home, now, plan, &mut || {})
}

/// [`apply`], calling `before_write` right before each thing it does to the
/// user's files (and, in an Undo, right before recording each file as put
/// back), so tests can stop it there as a crash would.
fn apply_watched(
    data_dir: &Path,
    home: &Path,
    now: String,
    plan: &Plan,
    before_write: &mut dyn FnMut(),
) -> Result<ActivityEntry, WriteError> {
    let fences = fences(home, &plan.steps);
    let mut log = ActivityLog::load(data_dir)?;
    // The folders an entry that stopped halfway added, whose leftovers its
    // Undo clears away.
    let mut leftovers = Vec::new();
    // An earlier Undo of it stopped halfway: its record of the files it put
    // back stays, whatever happens to this one.
    let mut was_undoing = false;
    if let Some(id) = plan.undoes {
        let entry = log.entry(id).ok_or(WriteError::EntryNotFound(id))?;
        if entry.undone_at.is_some() {
            return Err(WriteError::AlreadyUndone(id));
        }
        // Planned before Clear history removed its backups.
        if entry.history_cleared_at.is_some() {
            return Err(WriteError::HistoryCleared(id));
        }
        was_undoing = entry.undoing;
        if entry.unfinished || entry.undoing {
            for folder in &entry.folders {
                if let FolderWrite::AddFolder { at, hash, .. } = folder {
                    leftovers.push((at.path.clone(), hash.clone()));
                }
            }
        }
    }

    for (n, folder) in plan.folders.iter().enumerate() {
        if !folders::still_possible_after(folder, &plan.folders[..n], data_dir) {
            return Err(WriteError::ChangedSincePlanned {
                file: folder.at().shown.clone(),
            });
        }
        // The folder a copy is made from (a Pin's Library folder, an
        // install's checked copy) is checked before anything is written, so
        // the refusal names it (#82); copying checks it again.
        if let FolderWrite::AddFolder { from, hash, .. } = folder
            && folders::tree_hash(from).ok().as_ref() != Some(hash)
        {
            let real_home = dunce::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
            return Err(WriteError::FolderChangedSincePlanned {
                folder: crate::detect::shown_from_home(&real_home, from),
            });
        }
    }
    for write in &plan.files {
        fenced_write(&fences, write)?;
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
            if write.format == Format::Jsonc
                && crate::parse::adds_stand_in(write.before.as_deref(), after)
            {
                return Err(WriteError::Invalid {
                    file: write.file.shown.clone(),
                    reason: "it would hold a stand-in iskillo reads an {env:…} value through"
                        .to_owned(),
                });
            }
        }
    }
    git_ignore::check(plan)?;

    let (id, backup_dir) = match plan.undoes {
        Some(id) => (id, format!("backups/{id}/undo")),
        None => {
            let id = log.next_id();
            (id, format!("backups/{id}"))
        }
    };
    // Only a change that stopped before it was logged can have left
    // anything here (the data folder is locked): none of it is anyone's.
    let _ = fs::remove_dir_all(log.backup_path(&backup_dir));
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
            not_reached: plan.undoes.is_none(),
            undone: false,
        });
    }

    // A folder moved aside is kept with this entry's backups.
    let plan_folders: Vec<FolderWrite> = plan
        .folders
        .iter()
        .enumerate()
        .map(|(n, folder)| match folder {
            FolderWrite::MoveAside {
                at,
                hash,
                kept: None,
            } => {
                let name = at
                    .path
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_else(|| "folder".to_owned());
                FolderWrite::MoveAside {
                    at: at.clone(),
                    hash: hash.clone(),
                    kept: Some(format!("{backup_dir}/folders/{n}-{name}")),
                }
            }
            other => other.clone(),
        })
        .collect();
    let mut entry = ActivityEntry {
        id,
        at: now.clone(),
        summary: plan.summary.clone(),
        steps: plan.steps.clone(),
        files,
        folders: plan_folders.clone(),
        unfinished: true,
        undoing: false,
        undone_at: None,
        history_cleared_at: None,
        notes: plan.notes.clone(),
    };
    // In Activity before the first write, so a change that stops halfway
    // can be undone, and an Undo that stops can be finished.
    match plan.undoes {
        Some(id) => log.set_undoing(id, true),
        None => log.push(entry.clone()),
    }
    log.save()?;
    // After a failure: a change put back entirely leaves Activity as it was;
    // one that couldn't be stays, unfinished or being undone, so it can still
    // be undone or finished. A file an Undo put back and then restored again
    // no longer counts as put back; an Undo tried again after one that
    // stopped stays being undone, keeping what the earlier try put back. An
    // Undo that moved a kept folder back and then moved it into the data
    // folder again stays being undone too: the folder may have changed as it
    // moved (another program wrote into it), so the next Undo moves back
    // what's kept now rather than refuse it for differing from the record.
    let take_back = |log: &mut ActivityLog, rolled: RolledBack| {
        match plan.undoes {
            Some(id) => {
                for path in &rolled.files {
                    log.update_file(id, path, |file| file.undone = false);
                }
                log.set_undoing(id, !rolled.all || was_undoing || rolled.moved_back);
            }
            None if rolled.all => log.remove(id),
            None => log.mark_unfinished(id),
        }
        let _ = log.save();
    };

    let mut done = Vec::new();
    for write in in_order(plan, &plan_folders) {
        before_write();
        let result = match write {
            // Fenced again right before writing, as a link may have appeared
            // since. Refused there, the file was never touched: there's
            // nothing of it to put back, so a change put back otherwise
            // leaves Activity as it was.
            Pending::File(write) => fenced_write(&fences, write).and_then(|()| {
                let path = &write.file.path;
                // Recorded before writing: once the change got this far, its
                // Undo looks at the file (and finds it either way, as each
                // write is atomic).
                let reached = match plan.undoes {
                    None => {
                        log.update_file(id, path, |file| file.not_reached = false);
                        log.save()
                    }
                    Some(_) => Ok(()),
                };
                let written = reached
                    .and_then(|()| put(path, write.after.as_deref()))
                    .and_then(|()| check_written(write));
                // Even a failed write may have to be put back.
                done.push(Done::File(write));
                // Recorded after writing: an Undo finished later skips it.
                written.and_then(|()| match plan.undoes {
                    Some(_) => {
                        before_write();
                        log.update_file(id, path, |file| file.undone = true);
                        log.save()
                    }
                    None => Ok(()),
                })
            }),
            Pending::Folder(folder) => {
                match folders::perform(folder, data_dir) {
                    Ok(placed) => {
                        done.push(Done::Folder(placed));
                        Ok(())
                    }
                    // What it did before it stopped is put back (or kept in
                    // Activity) with the rest.
                    Err(stopped) => {
                        done.extend(stopped.done.map(|folder| Done::Folder(*folder)));
                        Err(stopped.error)
                    }
                }
            }
        };
        if let Err(e) = result {
            let rolled = roll_back(done, &fences);
            take_back(&mut log, rolled);
            return Err(e);
        }
    }

    before_write();
    let recorded = match plan.undoes {
        Some(id) => log
            .mark_undone(id, now)
            .ok_or(WriteError::EntryNotFound(id)),
        None => {
            entry.unfinished = false;
            entry
                .files
                .iter_mut()
                .for_each(|file| file.not_reached = false);
            log.remove(id);
            log.push(entry.clone());
            Ok(entry)
        }
    };
    let saved = recorded.and_then(|entry| log.save().map(|()| entry));
    match saved {
        Ok(entry) => {
            for done in done {
                if let Done::Folder(placed) = done {
                    folders::finish(placed);
                }
            }
            for (at, hash) in &leftovers {
                folders::clear_leftovers(at, hash);
            }
            // A folder an Undo left alone only because a folder it removed
            // was still set aside in it (Install's Codex cache, #31).
            if plan.undoes.is_some() {
                for folder in &plan_folders {
                    if let FolderWrite::RemoveEmptyFolder { at } = folder {
                        folders::remove_if_empty(&at.path);
                    }
                }
            }
            Ok(entry)
        }
        Err(e) => {
            let rolled = roll_back(done, &fences);
            take_back(&mut log, rolled);
            Err(e)
        }
    }
}

/// One thing a plan writes.
enum Pending<'a> {
    File(&'a FileWrite),
    Folder(&'a FolderWrite),
}

/// One thing that was written, so it can be put back.
enum Done<'a> {
    File(&'a FileWrite),
    Folder(folders::Done),
}

/// Everything `plan` writes, in the order that keeps Skills off wherever
/// they're meant to be off (see the module docs).
fn in_order<'a>(plan: &'a Plan, folders: &'a [FolderWrite]) -> Vec<Pending<'a>> {
    // An Undo with folders too (Unpin's puts a pinned copy back): its own
    // switch that turns a Skill off goes before the folders, so the copy
    // never comes back while the Library entry is still on.
    let turns_off = |write: &FileWrite| {
        (plan.undoes.is_none() || !plan.folders.is_empty())
            && plan.steps.iter().any(|step| {
                step.file.path == write.file.path && matches!(step.change, Change::TurnOff { .. })
            })
    };
    // Before any value they hide; Undo has its own order for these.
    let hides = |write: &FileWrite| plan.undoes.is_none() && write.format == Format::Lines;
    let (lines, files): (Vec<_>, Vec<_>) = plan.files.iter().partition(|write| hides(write));
    let (first, rest): (Vec<_>, Vec<_>) = files.into_iter().partition(|write| turns_off(write));
    // An Undo takes away a folder the change made only once the files it
    // put there are gone again (Install's marketplace catalogue, #31).
    let (emptied, folders): (Vec<_>, Vec<_>) = folders.iter().partition(|folder| {
        plan.undoes.is_some() && matches!(folder, FolderWrite::RemoveEmptyFolder { .. })
    });
    lines
        .into_iter()
        .chain(first)
        .map(Pending::File)
        .chain(folders.into_iter().map(Pending::Folder))
        .chain(rest.into_iter().map(Pending::File))
        .chain(emptied.into_iter().map(Pending::Folder))
        .collect()
}

/// Works out the plan that undoes Activity entry `id`. `home` is the user's
/// home, for where each Project's files must stay.
pub(crate) fn plan_undo(data_dir: &Path, home: &Path, id: u64) -> Result<Plan, WriteError> {
    let log = ActivityLog::load(data_dir)?;
    let entry = log.entry(id).ok_or(WriteError::EntryNotFound(id))?;
    let fences = fences(home, &entry.steps);
    if entry.undone_at.is_some() {
        return Err(WriteError::AlreadyUndone(id));
    }
    if entry.history_cleared_at.is_some() {
        return Err(WriteError::HistoryCleared(id));
    }
    // It, or an earlier Undo of it, stopped halfway: what's already as it
    // was before is left alone.
    let stopped = entry.unfinished || entry.undoing;
    let mut undo_folders = Vec::new();
    for folder in entry.folders.iter().rev() {
        let changed = || WriteError::ChangedSince {
            file: folder.at().shown.clone(),
        };
        let reversed = match folder.clone() {
            FolderWrite::AddFolder { at, hash, .. } => FolderWrite::RemoveFolder { at, hash },
            FolderWrite::AddLink { at, target } => FolderWrite::RemoveLink { at, target },
            // A link removed (Uninstall, Fix duplicates) is made again,
            // holding exactly what it held.
            FolderWrite::RemoveLink { at, target } => FolderWrite::AddLink { at, target },
            FolderWrite::MakeFolder { at } => FolderWrite::RemoveEmptyFolder { at },
            // A change that stopped may have stopped because the folder
            // changed as it moved: what's kept in the data folder is still
            // what was at its place, so that's what goes back.
            FolderWrite::MoveAside {
                at,
                hash,
                kept: Some(kept),
            } => {
                let now = || folders::tree_hash(&folders::kept_path(data_dir, &kept)).ok();
                let hash = if stopped { now().unwrap_or(hash) } else { hash };
                FolderWrite::MoveBack { at, hash, kept }
            }
            // Only Install's Undo removes folders, and Undo isn't undone.
            FolderWrite::MoveAside { kept: None, .. }
            | FolderWrite::RemoveFolder { .. }
            | FolderWrite::MoveBack { .. }
            | FolderWrite::RemoveEmptyFolder { .. } => {
                return Err(changed());
            }
        };
        // It stopped before this one: nothing was added, removed or moved.
        if stopped && folders::already_done(&reversed, data_dir) {
            continue;
        }
        if !folders::still_possible_after(&reversed, &undo_folders, data_dir) {
            return Err(changed());
        }
        undo_folders.push(reversed);
    }
    let mut files = Vec::new();
    for file in &entry.files {
        // The change stopped before it wrote this file, or an earlier Undo
        // already put it back: whatever it holds now isn't this change's.
        if file.not_reached || (entry.undoing && file.undone) {
            continue;
        }
        // An installed Skill's switch that can't be put back was switched.
        let switched = entry.steps.iter().find_map(|step| match &step.change {
            Change::TurnOn { item } | Change::TurnOff { item }
                if !entry.folders.is_empty() && step.file.path == file.file.path =>
            {
                step.harness.map(|harness| WriteError::SwitchedSince {
                    item: item.clone(),
                    harness,
                })
            }
            _ => None,
        });
        let changed = || {
            switched.clone().unwrap_or(WriteError::ChangedSince {
                file: file.file.shown.clone(),
            })
        };
        fenced(&fences, &file.file)?;
        let current = read_optional(&file.file.path)?;
        let before = || {
            file.backup
                .as_deref()
                .map(|relative| read_backup(&log.backup_path(relative)))
                .transpose()
        };
        if stopped && current == before()? {
            // It (or its Undo) stopped before this one.
            continue;
        }
        let written = file
            .written
            .as_deref()
            .map(|relative| read_backup(&log.backup_path(relative)))
            .transpose()?;
        let after = if current == written {
            // Nothing changed it since: put back the exact bytes.
            before()?
        } else {
            // Later changes touched it: reverse only this entry's keys.
            let doc = ConfigDoc::parse(file.format, current.as_deref()).map_err(|_| changed())?;
            // An earlier Undo put its keys back but stopped before it could
            // record that: every key already holds its value from before.
            let already_back = entry.undoing
                && !file.edits.is_empty()
                && file
                    .edits
                    .iter()
                    .all(|edit| edit.element.is_none() && doc.get(&edit.path) == edit.before);
            if already_back {
                continue;
            }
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
    // A line hiding a Just-me file goes only after the setting in it.
    files.sort_by_key(|write| write.format == Format::Lines);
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
        notes: Vec::new(),
    })
}

/// Whether undoing `entry` (as `undo` writes it) must leave its line in the
/// git exclude list `exclude`, because a Just-me setting in that repo would
/// otherwise be offered for commit: the undo puts one back, later settings in
/// the same file stay, or another change that wasn't undone wrote a file
/// there (a worktree's own).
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
        let Some(write) = after_undo(&path) else {
            continue;
        };
        if git_ignore::puts_value(write) {
            return Ok(true);
        }
        let Some(after) = &write.after else {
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
/// folder, flushed to disk, then renamed over `path` (see [`crate::atomic`]:
/// on Windows, also while another program is reading it). A link is
/// followed, so the file it points to is replaced and the link stays. Keeps
/// the file's permissions.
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
    crate::atomic::replace_file(&target, bytes).map_err(io)
}

/// Where writing to `path` really lands: the target of a link, else `path`.
fn real_path(path: &Path) -> std::io::Result<PathBuf> {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => fs::canonicalize(path),
        _ => Ok(path.to_path_buf()),
    }
}

/// The fences around the Projects `steps` change (see [`Fence`]).
fn fences(home: &Path, steps: &[Step]) -> Vec<Fence> {
    let mut projects: Vec<&Path> = Vec::new();
    for step in steps {
        if let Some(project) = &step.project
            && !projects.contains(&project.path.as_path())
        {
            projects.push(&project.path);
        }
    }
    projects
        .into_iter()
        .map(|project| Fence::of(home, project))
        .collect()
}

/// Refuses `file` when it's a Project's file that leads outside the Project.
fn fenced(fences: &[Fence], file: &ShownPath) -> Result<(), WriteError> {
    for fence in fences {
        fence.check(&file.path).map_err(|refused| match refused {
            Refused::LeadsOutside => WriteError::OutsideProject {
                file: file.shown.clone(),
            },
            other => WriteError::Io {
                file: file.shown.clone(),
                reason: other.to_string(),
            },
        })?;
    }
    Ok(())
}

/// [`put`] for one of a plan's files, once [`fenced`] allows it: checked
/// again right before writing, as a link may have appeared since.
fn put_fenced(fences: &[Fence], write: &FileWrite, text: Option<&str>) -> Result<(), WriteError> {
    fenced_write(fences, write)?;
    put(&write.file.path, text)
}

/// [`fenced`] for one of a plan's files. A line in git's exclude list is
/// never written through a link (the file, or its `info` folder): git's
/// folder may be someone else's, and its files may lead anywhere.
fn fenced_write(fences: &[Fence], write: &FileWrite) -> Result<(), WriteError> {
    fenced(fences, &write.file)?;
    if write.format == Format::Lines {
        let path = &write.file.path;
        let linked = |at: &Path| fs::symlink_metadata(at).is_ok_and(|m| m.is_symlink());
        if linked(path) || path.parent().is_some_and(linked) {
            return Err(WriteError::OutsideProject {
                file: write.file.shown.clone(),
            });
        }
    }
    Ok(())
}

/// The first of `plan`'s files that is a Project's file leading outside
/// the Project (see [`Fence`]), with why, so planning refuses it rather
/// than [`apply`].
pub(crate) fn outside_project(home: &Path, plan: &Plan) -> Option<(String, String)> {
    let fences = fences(home, &plan.steps);
    plan.files.iter().find_map(|write| {
        fenced_write(&fences, write)
            .err()
            .map(|_| (write.file.shown.clone(), Refused::LeadsOutside.to_string()))
    })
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

/// What [`roll_back`] managed.
struct RolledBack {
    /// Whether everything went back.
    all: bool,
    /// The files that went back.
    files: Vec<PathBuf>,
    /// Whether a folder an Undo moved back went into the data folder again.
    moved_back: bool,
}

/// Puts everything written back as it was before the plan, last first, best
/// effort, never outside a Project.
fn roll_back(done: Vec<Done<'_>>, fences: &[Fence]) -> RolledBack {
    let mut rolled = RolledBack {
        all: true,
        files: Vec::new(),
        moved_back: false,
    };
    for done in done.into_iter().rev() {
        let back = match done {
            Done::File(write) => {
                let back = put_fenced(fences, write, write.before.as_deref()).is_ok();
                if back {
                    rolled.files.push(write.file.path.clone());
                }
                back
            }
            Done::Folder(placed) => {
                rolled.moved_back |= matches!(placed, folders::Done::MovedBack { .. });
                folders::roll_back(placed)
            }
        };
        rolled.all &= back;
    }
    rolled
}

/// A file's text, or `None` when it doesn't exist. Read through
/// [`crate::read`]: only a regular file, up to a settings file's limit.
pub(crate) fn read_optional(path: &Path) -> Result<Option<String>, WriteError> {
    crate::read::text(path, crate::read::settings_limit(path)).map_err(|refused| WriteError::Io {
        file: path.display().to_string(),
        reason: refused.to_string(),
    })
}

/// A backup iskillo made, of any file it writes (Claude Code's state file is
/// the largest).
fn read_backup(path: &Path) -> Result<String, WriteError> {
    let backup =
        crate::read::text(path, crate::read::CLAUDE_STATE).map_err(|refused| WriteError::Io {
            file: path.display().to_string(),
            reason: refused.to_string(),
        })?;
    backup.ok_or_else(|| WriteError::Io {
        file: path.display().to_string(),
        reason: "the backup is missing".to_owned(),
    })
}

#[cfg(test)]
mod just_me_order;

#[cfg(test)]
mod stopped;

#[cfg(test)]
mod fenced_mid_change;

#[cfg(test)]
mod duplicates_stopped;

#[cfg(test)]
mod make_available_stopped;

#[cfg(test)]
mod install_stopped;

#[cfg(test)]
mod pin_stopped;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::stand_in::CannedSources;
    use crate::{
        Environment, HarnessChoice, InstallChoices, Iskillo, SafetyCheck, Scope, inventory::State,
    };
    use iskillo_testkit::FakeHome;
    use iskillo_testkit::github::FakeRepo;
    use std::panic::{AssertUnwindSafe, catch_unwind};

    const SKILL: &str = "habit-tracker";

    /// A machine with all three Harnesses, and a checked high-risk Skill.
    fn machine() -> (FakeHome, Iskillo, SafetyCheck) {
        let home = FakeHome::builder()
            .claude_code()
            .codex()
            .opencode()
            .library()
            .build();
        let repo = FakeRepo::risky_skill();
        let iskillo = Iskillo::new(Environment {
            sources: Box::new(CannedSources::new().answer_all(repo.answers())),
            ..Environment::stand_in(home.path())
        })
        .expect("opens");
        let check = iskillo.check_source(&repo.link()).expect("checks");
        (home, iskillo, check)
    }

    /// Installs, stopping dead right before write `stop` (from 0). Whether it
    /// got that far.
    fn crash_at(
        iskillo: &Iskillo,
        check: &SafetyCheck,
        choices: &InstallChoices,
        stop: usize,
    ) -> bool {
        let plan = iskillo
            .plan_install(&check.copy, choices)
            .expect("plans")
            .plan;
        let mut writes = 0;
        let mut before_write = || {
            if writes == stop {
                // Unwinds without the panic message a failing test prints.
                std::panic::resume_unwind(Box::new("crash"));
            }
            writes += 1;
        };
        let applied = catch_unwind(AssertUnwindSafe(|| {
            apply_watched(
                iskillo.data_dir(),
                iskillo.home(),
                "now".to_owned(),
                &plan,
                &mut before_write,
            )
        }));
        applied.is_err()
    }

    /// The Harnesses that would load the Skill now.
    fn on_in(iskillo: &Iskillo) -> Vec<Harness> {
        iskillo
            .inventory(Scope::Global)
            .all_skills()
            .filter(|item| item.name == SKILL)
            .flat_map(|item| item.harnesses.clone())
            .filter(|entry| entry.state == State::On)
            .map(|entry| entry.harness)
            .collect()
    }

    /// Every file under the home with its text, leaving out iskillo's own data.
    fn files(home: &FakeHome, data_dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
        fn walk(at: &Path, skip: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
            for entry in fs::read_dir(at).unwrap().map(Result::unwrap) {
                let path = entry.path();
                if path == skip {
                    continue;
                }
                if path.is_dir() && !iskillo_testkit::is_link(&path) {
                    walk(&path, skip, out);
                } else {
                    let bytes = fs::read(&path).unwrap_or_default();
                    out.push((path, bytes));
                }
            }
        }
        let mut out = Vec::new();
        walk(home.path(), data_dir, &mut out);
        out.sort();
        out
    }

    #[test]
    fn a_crash_during_an_install_kept_off_never_leaves_the_skill_on() {
        let claude_only = InstallChoices {
            harnesses: Some(vec![HarnessChoice {
                harness: Harness::ClaudeCode,
                sharing: None,
            }]),
            ..InstallChoices::default()
        };
        for choices in [InstallChoices::default(), claude_only] {
            let mut stopped = 0;
            for stop in 0..20 {
                let (_home, iskillo, check) = machine();
                if !crash_at(&iskillo, &check, &choices, stop) {
                    break;
                }
                stopped += 1;
                assert_eq!(on_in(&iskillo), [], "stopped before write {stop}");
            }
            assert!(stopped >= 6, "stopped at each write ({stopped})");
        }
    }

    #[test]
    fn a_crash_during_an_install_leaves_an_activity_entry_whose_undo_puts_everything_back() {
        for stop in 0..20 {
            let (home, iskillo, check) = machine();
            let before = files(&home, iskillo.data_dir());
            if !crash_at(&iskillo, &check, &InstallChoices::default(), stop) {
                assert!(stop >= 6, "stopped at each write ({stop})");
                return;
            }

            let activity = iskillo.activity().expect("reads Activity");
            assert_eq!(activity.len(), 1, "stopped before write {stop}");
            assert!(activity[0].unfinished);
            let undone = iskillo.undo(activity[0].id);

            assert!(undone.is_ok(), "stopped before write {stop}: {undone:?}");
            assert_eq!(
                files(&home, iskillo.data_dir()),
                before,
                "stopped before write {stop}"
            );
        }
    }

    #[test]
    fn an_install_that_fails_partway_puts_everything_back_and_leaves_no_activity_entry() {
        let (home, iskillo, check) = machine();
        // Claude Code's Skills folder can't be made: a file is in its place.
        fs::rename(home.join(".claude/skills"), home.join(".claude/old")).unwrap();
        let mut plan = iskillo
            .plan_install(&check.copy, &InstallChoices::default())
            .expect("plans")
            .plan;
        home.write(".claude/skills", "in the way");
        let before = files(&home, iskillo.data_dir());
        plan.summary.push(' ');

        let failed = iskillo.apply(&plan);

        assert!(matches!(failed, Err(WriteError::Io { .. })), "{failed:?}");
        assert_eq!(files(&home, iskillo.data_dir()), before);
        assert!(iskillo.activity().expect("reads Activity").is_empty());
    }

    #[test]
    fn a_folder_that_changes_while_an_uninstall_moves_it_stays_kept_until_undo_puts_it_back() {
        let home = FakeHome::builder()
            .claude_code()
            .codex()
            .opencode()
            .library()
            .build();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let skill = fs::read(home.join(".agents/skills/legacy-deploy/SKILL.md")).unwrap();
        let plan = iskillo.plan_uninstall("legacy-deploy").expect("plans").plan;
        // Another program writes into the folder as it's moved, then makes
        // it again where it was, so it can't be moved back.
        folders::after_moving(|kept, at| {
            fs::write(kept.join("NEW.md"), "written while it moved").unwrap();
            fs::create_dir_all(at).unwrap();
            fs::write(at.join("SKILL.md"), "another skill").unwrap();
        });

        let failed = iskillo.apply(&plan);

        assert!(
            matches!(failed, Err(WriteError::ChangedSince { .. })),
            "{failed:?}"
        );
        let activity = iskillo.activity().expect("reads Activity");
        assert_eq!(activity.len(), 1, "the entry stays, pointing at the folder");
        assert!(activity[0].unfinished);
        let id = activity[0].id;
        // A later change doesn't take its place in the data folder.
        let later = iskillo
            .plan_uninstall("release-notes")
            .map(|p| iskillo.apply(&p.plan));
        assert!(matches!(later, Ok(Ok(_))), "{later:?}");
        // Once what's in the way is gone, Undo puts the folder back.
        fs::remove_dir_all(home.join(".agents/skills/legacy-deploy")).unwrap();
        let undone = iskillo.undo(id);

        assert!(undone.is_ok(), "{undone:?}");
        assert_eq!(
            fs::read(home.join(".agents/skills/legacy-deploy/SKILL.md")).unwrap(),
            skill
        );
        assert!(home.join(".agents/skills/legacy-deploy/NEW.md").exists());
    }

    /// Uninstalls `legacy-deploy`, stopping dead right before write `stop`
    /// (from 0). Whether it got that far.
    fn uninstall_crashing_at(iskillo: &Iskillo, stop: usize) -> bool {
        let plan = iskillo.plan_uninstall("legacy-deploy").expect("plans").plan;
        let mut writes = 0;
        let mut before_write = || {
            if writes == stop {
                std::panic::resume_unwind(Box::new("crash"));
            }
            writes += 1;
        };
        catch_unwind(AssertUnwindSafe(|| {
            apply_watched(
                iskillo.data_dir(),
                iskillo.home(),
                "now".to_owned(),
                &plan,
                &mut before_write,
            )
        }))
        .is_err()
    }

    #[test]
    fn a_crash_during_an_uninstall_leaves_an_activity_entry_whose_undo_puts_everything_back() {
        for stop in 0..20 {
            let home = FakeHome::builder()
                .claude_code()
                .codex()
                .opencode()
                .library()
                .build();
            let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
            let before = files(&home, iskillo.data_dir());
            let links =
                |home: &FakeHome| fs::read_link(home.join(".claude/skills/legacy-deploy")).ok();
            let link = links(&home);
            if !uninstall_crashing_at(&iskillo, stop) {
                assert!(stop >= 5, "stopped at each write ({stop})");
                return;
            }

            let activity = iskillo.activity().expect("reads Activity");
            assert_eq!(activity.len(), 1, "stopped before write {stop}");
            assert!(activity[0].unfinished);
            let undone = iskillo.undo(activity[0].id);

            assert!(undone.is_ok(), "stopped before write {stop}: {undone:?}");
            assert_eq!(
                files(&home, iskillo.data_dir()),
                before,
                "stopped before write {stop}"
            );
            assert_eq!(links(&home), link, "stopped before write {stop}");
        }
        panic!("never got to the end");
    }

    fn library_home() -> (FakeHome, Iskillo) {
        let home = FakeHome::builder()
            .claude_code()
            .codex()
            .opencode()
            .library()
            .build();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        (home, iskillo)
    }

    #[test]
    fn an_undo_stopped_because_the_folder_changed_as_it_moved_back_can_be_tried_again() {
        let (home, iskillo) = library_home();
        let skill = fs::read(home.join(".agents/skills/legacy-deploy/SKILL.md")).unwrap();
        let plan = iskillo.plan_uninstall("legacy-deploy").expect("plans").plan;
        let id = iskillo.apply(&plan).expect("uninstalls").id;
        // Another program writes into the folder as Undo moves it back.
        folders::after_moving(|at, _kept| {
            fs::write(at.join("NEW.md"), "written while it moved").unwrap();
        });

        let failed = iskillo.undo(id);

        assert!(
            matches!(failed, Err(WriteError::ChangedSince { .. })),
            "{failed:?}"
        );
        assert!(!home.join(".agents/skills/legacy-deploy").exists());
        let entry = &iskillo.activity().expect("reads Activity")[0];
        assert!(entry.undone_at.is_none());
        assert!(entry.undoing, "the Undo didn't finish");
        // Nothing blocks it now: Undo brings the folder back, as it is.
        let undone = iskillo.undo(id);

        assert!(undone.is_ok(), "{undone:?}");
        assert_eq!(
            fs::read(home.join(".agents/skills/legacy-deploy/SKILL.md")).unwrap(),
            skill
        );
        assert!(home.join(".agents/skills/legacy-deploy/NEW.md").exists());
    }

    #[test]
    fn the_undo_of_a_finished_uninstall_is_refused_once_its_kept_folder_changed() {
        let (home, iskillo) = library_home();
        let before = files(&home, iskillo.data_dir());
        let plan = iskillo.plan_uninstall("legacy-deploy").expect("plans").plan;
        let entry = iskillo.apply(&plan).expect("uninstalls");
        let Some(FolderWrite::MoveAside {
            kept: Some(kept), ..
        }) = entry
            .folders
            .iter()
            .find(|f| matches!(f, FolderWrite::MoveAside { .. }))
        else {
            panic!("the folder is moved aside");
        };
        let kept = folders::kept_path(iskillo.data_dir(), kept);
        let after = files(&home, iskillo.data_dir());
        fs::write(kept.join("NEW.md"), "written since").unwrap();

        let refused = iskillo.undo(entry.id);

        assert!(
            matches!(refused, Err(WriteError::ChangedSince { .. })),
            "{refused:?}"
        );
        assert_eq!(files(&home, iskillo.data_dir()), after);
        // Put back as it was, it's undone exactly.
        fs::remove_file(kept.join("NEW.md")).unwrap();
        assert!(iskillo.undo(entry.id).is_ok());
        assert_eq!(files(&home, iskillo.data_dir()), before);
    }

    #[test]
    fn an_undo_of_an_uninstall_that_stops_at_any_write_is_finished_by_undoing_again() {
        let mut stopped = 0;
        for stop in 0..20 {
            let (home, iskillo) = library_home();
            let before = files(&home, iskillo.data_dir());
            let links =
                |home: &FakeHome| fs::read_link(home.join(".claude/skills/legacy-deploy")).ok();
            let link = links(&home);
            let plan = iskillo.plan_uninstall("legacy-deploy").expect("plans").plan;
            let entry = iskillo.apply(&plan).expect("uninstalls");
            let undo = iskillo.plan_undo(entry.id).expect("plans the undo");
            let mut writes = 0;
            let mut before_write = || {
                if writes == stop {
                    std::panic::resume_unwind(Box::new("crash"));
                }
                writes += 1;
            };
            let crashed = catch_unwind(AssertUnwindSafe(|| {
                apply_watched(
                    iskillo.data_dir(),
                    iskillo.home(),
                    "now".to_owned(),
                    &undo,
                    &mut before_write,
                )
            }))
            .is_err();
            if !crashed {
                break;
            }
            stopped += 1;

            let undone = iskillo.undo(entry.id);

            assert!(
                undone.is_ok(),
                "Undo stopped before write {stop}: {undone:?}"
            );
            assert_eq!(
                files(&home, iskillo.data_dir()),
                before,
                "Undo stopped before write {stop}"
            );
            assert_eq!(links(&home), link, "Undo stopped before write {stop}");
        }
        assert!(stopped >= 5, "stopped at each write ({stopped})");
    }

    #[test]
    fn a_finished_install_is_not_marked_unfinished() {
        let (_home, iskillo, check) = machine();
        let plan = iskillo
            .plan_install(&check.copy, &InstallChoices::default())
            .expect("plans");

        let entry = iskillo.install(&check.copy, &plan).expect("installs");

        assert!(!entry.unfinished);
        assert!(!iskillo.activity().expect("reads Activity")[0].unfinished);
    }
}
