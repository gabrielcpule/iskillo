//! Clear history (#45): the one way iskillo's backups ever go.
//!
//! iskillo never prunes backups on its own, so every Activity entry stays
//! undoable (the owner's decision on #45). Settings offers Clear history:
//! [`Iskillo::plan_clear_history`](crate::Iskillo::plan_clear_history) is
//! the preview (how many entries, roughly how many bytes, which entries stay
//! and why) and [`Iskillo::clear_history`](crate::Iskillo::clear_history)
//! works it out again under the data folder's lock and clears only if it's
//! the same, else [`ClearHistoryError::ChangedSinceShown`].
//!
//! What goes is everything in `backups/<id>/` of each finished entry: its
//! files' `.before` and `.after` copies, its `undo/` snapshots and the
//! folders Uninstall and Unpin kept (`folders/<n>-<name>`), plus folders in
//! `backups/` no Activity entry owns any more (a change put back entirely,
//! or one stopped before it was logged) and what an earlier Clear history
//! couldn't remove. The Activity list stays: each cleared entry is marked
//! [`ActivityEntry::history_cleared_at`](crate::ActivityEntry), and its Undo
//! is refused as [`WriteError::HistoryCleared`]. An entry iskillo didn't
//! finish (`unfinished`) or didn't finish undoing (`undoing`) keeps its
//! backups: its Undo needs them to put back what was written. An entry
//! without backups (one that only made or removed links) is left as it is,
//! undoable. Clearing can't itself be undone, and it isn't an Activity entry.
//!
//! The order keeps Activity true whatever stops it: each entry's folder is
//! first renamed aside (`backups/.clearing-<id>-<n>`, or
//! `.clearing-orphan-<n>` for one no entry owns; one rename, so it's all
//! there or all still in place; any refusal moves back what moved and clears
//! nothing), then the log marks the entries cleared, and only then is what
//! was set aside deleted. What can't be deleted (in use, not writable, a
//! read-only drive) is named in [`ClearedHistory::not_removed`] and cleared
//! by the next Clear history. If a refusal can't move everything back
//! either (Windows holding a folder), that's
//! [`ClearHistoryError::Stopped`], naming the folders left aside; their
//! entries are marked cleared, as nothing can undo them now. If iskillo stops after setting a
//! folder aside but before marking its entry, the next Clear history counts
//! that entry as one to clear (its backups are already out of reach).
//!
//! Deleting never follows a link: each path is looked at with
//! `symlink_metadata`, and a link (a symlink, or a junction on Windows,
//! which a kept Skill folder can hold) is removed as a link, so what it
//! leads to, inside the data folder or out of it, stays. On Windows a
//! read-only file is made writable first, and a removal another program
//! briefly holds up is tried again for a moment (see [`crate::atomic`]).

use crate::activity::ActivityLog;
use crate::{WriteError, folders};
use serde::{Deserialize, Serialize};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The folder in iskillo's data folder that holds every entry's backups.
const BACKUPS: &str = "backups";
/// How a folder set aside for deleting starts: `.clearing-<id>-<n>` for an
/// entry's own folder, [`ORPHAN`] for one no entry owns.
const CLEARING: &str = ".clearing-";
/// How a folder no entry owns is set aside: `.clearing-orphan-<n>`, a name
/// no entry's id can take, so a later entry that reuses the orphan's number
/// never counts it as its backups.
const ORPHAN: &str = ".clearing-orphan-";

/// What Clear history would remove: the confirmation shows it, and
/// [`Iskillo::clear_history`](crate::Iskillo::clear_history) takes it back.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearHistory {
    /// The Activity entries whose backups go, oldest first. None of them can
    /// be undone afterwards.
    pub entries: Vec<u64>,
    /// Roughly how many bytes it frees: the files in what it removes (links
    /// count as nothing; nothing is followed).
    pub bytes: u64,
    /// Entries left alone, with why, oldest first.
    pub left: Vec<LeftAlone>,
}

/// An Activity entry Clear history leaves alone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct LeftAlone {
    pub id: u64,
    pub reason: LeftReason,
}

/// Why an entry keeps its backups.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum LeftReason {
    /// iskillo stopped partway through the change: its Undo needs them.
    Unfinished,
    /// iskillo stopped partway through undoing it: undoing again finishes
    /// it, from them.
    Undoing,
}

/// What Clear history did.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ClearedHistory {
    /// The entries cleared, oldest first: none can be undone any more.
    pub entries: Vec<u64>,
    /// Roughly how many bytes it set out to free.
    pub bytes: u64,
    /// Entries left alone, with why.
    pub left: Vec<LeftAlone>,
    /// What it couldn't delete, relative to the data folder (in use, not
    /// writable, or on a read-only drive): the entries are cleared all the
    /// same, and the next Clear history tries these again.
    pub not_removed: Vec<String>,
}

/// Why Clear history removed nothing.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ClearHistoryError {
    #[error(
        "Activity changed since this was shown (another change was made or finished), so nothing was cleared. Look again and retry."
    )]
    ChangedSinceShown,
    /// Setting a folder aside was refused, and folders set aside before it
    /// couldn't all be moved back (another program holds them on Windows).
    /// The entries whose backups stayed aside are marked cleared, as their
    /// Undo can't reach them; the next Clear history deletes the folders.
    #[error(
        "couldn't clear history ({reason}), and {} couldn't be moved back in iskillo's data folder, so the changes whose backups they hold can no longer be undone. Clear history again to finish removing them.",
        .not_put_back.join(", ")
    )]
    Stopped {
        reason: String,
        /// The entries marked cleared.
        entries: Vec<u64>,
        /// The folders left set aside, relative to the data folder.
        not_put_back: Vec<String>,
    },
    #[error(transparent)]
    Write(#[from] WriteError),
}

/// The preview and the folders in `backups/` it removes.
struct Clearing {
    shown: ClearHistory,
    /// Names in `backups/`.
    folders: Vec<String>,
}

/// Works out what Clear history removes now. Reads only.
pub(crate) fn plan(data_dir: &Path) -> Result<ClearHistory, WriteError> {
    Ok(clearing(data_dir)?.shown)
}

fn clearing(data_dir: &Path) -> Result<Clearing, WriteError> {
    let log = ActivityLog::load(data_dir)?;
    let backups = data_dir.join(BACKUPS);
    let names = names_in(&backups)?;
    // An entry's folder, or, for an entry that names backups but whose
    // folder is gone, what a Clear history that stopped before marking it
    // (iskillo killed) set aside: that entry is cleared now, so its Undo
    // says why it can't. An entry with no backups at all (links only) never
    // counts a set-aside folder, whatever its name.
    let has_backups = |entry: &crate::ActivityEntry| {
        let own = entry.id.to_string();
        let set_aside = format!("{CLEARING}{own}-");
        names.contains(&own)
            || (names_backups(entry) && names.iter().any(|name| name.starts_with(&set_aside)))
    };
    let mut entries = Vec::new();
    let mut left = Vec::new();
    let mut folders = Vec::new();
    for entry in log.entries() {
        let reason = if entry.undone_at.is_some() {
            None
        } else if entry.unfinished {
            Some(LeftReason::Unfinished)
        } else if entry.undoing {
            Some(LeftReason::Undoing)
        } else {
            None
        };
        if let Some(reason) = reason {
            left.push(LeftAlone {
                id: entry.id,
                reason,
            });
        } else if has_backups(entry) {
            if entry.history_cleared_at.is_none() {
                entries.push(entry.id);
            }
            // A folder set aside is cleared with the leftovers below.
            if names.contains(&entry.id.to_string()) {
                folders.push(entry.id.to_string());
            }
        }
    }
    // No entry owns these: a change put back entirely, one that stopped
    // before it was logged, or what an earlier Clear history set aside.
    for name in &names {
        let owned = name
            .parse::<u64>()
            .is_ok_and(|id| log.entries().iter().any(|entry| entry.id == id));
        let ours = name.parse::<u64>().is_ok() || name.starts_with(CLEARING);
        if ours && !owned {
            folders.push(name.clone());
        }
    }
    let bytes = folders
        .iter()
        .map(|name| size_of(&backups.join(name)))
        .sum();
    Ok(Clearing {
        shown: ClearHistory {
            entries,
            bytes,
            left,
        },
        folders,
    })
}

/// Clears exactly what `shown` says, with the data folder already held
/// (see the module docs). `now` stamps the cleared entries.
pub(crate) fn clear(
    data_dir: &Path,
    now: &str,
    shown: &ClearHistory,
) -> Result<ClearedHistory, ClearHistoryError> {
    let clearing = clearing(data_dir)?;
    if clearing.shown.entries != shown.entries || clearing.shown.left != shown.left {
        return Err(ClearHistoryError::ChangedSinceShown);
    }
    let backups = data_dir.join(BACKUPS);
    let io = |path: &Path, e: io::Error| WriteError::Io {
        file: path.display().to_string(),
        reason: e.to_string(),
    };

    // Set aside first: one rename each, so each folder is either all still
    // in place or all aside, and a refusal puts back what moved.
    let mut aside: Vec<PathBuf> = Vec::new();
    let mut moved: Vec<(PathBuf, PathBuf)> = Vec::new();
    let mut log = ActivityLog::load(data_dir)?;
    for name in &clearing.folders {
        let from = backups.join(name);
        if name.starts_with(CLEARING) {
            aside.push(from);
            continue;
        }
        let own = name
            .parse::<u64>()
            .is_ok_and(|id| log.entries().iter().any(|entry| entry.id == id));
        let to = free_name(&backups, if own { name } else { "" });
        before_removing(&from);
        if let Err(e) = crate::atomic::rename(&from, &to) {
            return Err(stopped(&mut log, now, &moved, io(&from, e)));
        }
        moved.push((from, to.clone()));
        aside.push(to);
    }

    // The log as it was, for moving back what moved if saving fails (not
    // read again: a log that can't be read must not keep folders aside).
    let mut unmarked = log.clone();
    log.mark_history_cleared(&clearing.shown.entries, now);
    if let Err(e) = log.save() {
        return Err(stopped(&mut unmarked, now, &moved, e));
    }

    let mut not_removed = Vec::new();
    for folder in &aside {
        if remove_tree(folder).is_err() {
            let name = folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_default();
            not_removed.push(format!("{BACKUPS}/{name}"));
        }
    }
    folders::remove_if_empty(&backups);
    Ok(ClearedHistory {
        entries: clearing.shown.entries,
        bytes: clearing.shown.bytes,
        left: clearing.shown.left,
        not_removed,
    })
}

/// The names in `backups`; none when it isn't there.
fn names_in(backups: &Path) -> Result<Vec<String>, WriteError> {
    let entries = match fs::read_dir(backups) {
        Ok(entries) => entries,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Vec::new()),
        Err(e) => {
            return Err(WriteError::Io {
                file: backups.display().to_string(),
                reason: e.to_string(),
            });
        }
    };
    let mut names: Vec<String> = entries
        .flatten()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    names.sort();
    Ok(names)
}

/// Whether `entry` names anything in `backups/`: a file's copy, or a folder
/// it kept (its `undo/` snapshots exist only beside its files' copies).
fn names_backups(entry: &crate::ActivityEntry) -> bool {
    entry
        .files
        .iter()
        .any(|file| file.backup.is_some() || file.written.is_some())
        || entry
            .folders
            .iter()
            .any(|folder| matches!(folder, crate::FolderWrite::MoveAside { kept: Some(_), .. }))
}

/// A name in `backups` nothing has, for setting aside the entry folder
/// `name`, or (with `""`) a folder no entry owns.
fn free_name(backups: &Path, name: &str) -> PathBuf {
    (0u32..)
        .map(|n| match name {
            "" => backups.join(format!("{ORPHAN}{n}")),
            name => backups.join(format!("{CLEARING}{name}-{n}")),
        })
        .find(|path| fs::symlink_metadata(path).is_err())
        .expect("a free name")
}

/// After a refusal (`error`): moves back what was set aside. What can't be
/// moved back is reported, and the entries whose backups stayed aside are
/// marked cleared (best effort), as their Undo can't reach them any more.
fn stopped(
    log: &mut ActivityLog,
    now: &str,
    moved: &[(PathBuf, PathBuf)],
    error: WriteError,
) -> ClearHistoryError {
    let mut stuck = Vec::new();
    for (from, to) in moved.iter().rev() {
        if crate::atomic::rename(to, from).is_err() {
            stuck.push((from, to));
        }
    }
    if stuck.is_empty() {
        return error.into();
    }
    let entries: Vec<u64> = stuck
        .iter()
        .filter_map(|(from, _)| from.file_name()?.to_str()?.parse::<u64>().ok())
        .filter(|id| log.entries().iter().any(|entry| entry.id == *id))
        .collect();
    log.mark_history_cleared(&entries, now);
    let _ = log.save();
    let not_put_back = stuck
        .iter()
        .filter_map(|(_, to)| to.file_name())
        .map(|name| format!("{BACKUPS}/{}", name.to_string_lossy()))
        .collect();
    ClearHistoryError::Stopped {
        reason: error.to_string(),
        entries,
        not_put_back,
    }
}

/// Whether `path` is a link (or a junction on Windows), by its own metadata.
fn is_link(path: &Path, metadata: &fs::Metadata) -> bool {
    metadata.file_type().is_symlink() || folders::is_link(path)
}

/// The bytes of the files at and under `path`, never following a link.
fn size_of(path: &Path) -> u64 {
    let Ok(metadata) = fs::symlink_metadata(path) else {
        return 0;
    };
    if is_link(path, &metadata) {
        return 0;
    }
    if metadata.is_dir() {
        return fs::read_dir(path)
            .map(|entries| entries.flatten().map(|entry| size_of(&entry.path())).sum())
            .unwrap_or(0);
    }
    metadata.len()
}

/// Deletes `path` and everything under it, never following a link: a link
/// (a junction on Windows) is removed as a link, and what it leads to stays.
/// Carries on past what it can't remove, and fails with the first refusal.
/// Not `std::fs::remove_dir_all`, which also doesn't follow links: this one
/// makes read-only files and folders removable, retries on Windows, and
/// lets the caller report what stayed (`not_removed`).
fn remove_tree(path: &Path) -> io::Result<()> {
    before_removing(path);
    let metadata = fs::symlink_metadata(path)?;
    if is_link(path, &metadata) {
        return crate::atomic::retried(|| folders::remove_link(path));
    }
    if metadata.is_dir() {
        // A folder its owner can't write to (0555, kept from a Skill folder)
        // can't have what's in it removed: it's going, so it's opened up.
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = metadata.permissions().mode();
            if mode & 0o700 != 0o700 {
                let _ = fs::set_permissions(path, fs::Permissions::from_mode(mode | 0o700));
            }
        }
        let mut refused = None;
        for entry in fs::read_dir(path)? {
            if let Err(e) = entry.and_then(|entry| remove_tree(&entry.path())) {
                refused.get_or_insert(e);
            }
        }
        if let Some(e) = refused {
            return Err(e);
        }
        return crate::atomic::retried(|| fs::remove_dir(path));
    }
    remove_file(path)
}

/// Removes the file `path`. On Windows a read-only file (a copied git
/// object, say) refuses deleting, so it's made writable first.
fn remove_file(path: &Path) -> io::Result<()> {
    #[cfg(windows)]
    make_writable(path)?;
    crate::atomic::retried(|| fs::remove_file(path))
}

/// Clears the read-only attribute of `path`, and nothing else: that's all
/// it is on Windows (on Unix it would make the file world-writable, hence
/// the lint).
#[cfg(windows)]
#[allow(clippy::permissions_set_readonly_false)]
fn make_writable(path: &Path) -> io::Result<()> {
    let mut permissions = fs::symlink_metadata(path)?.permissions();
    if permissions.readonly() {
        permissions.set_readonly(false);
        fs::set_permissions(path, permissions)?;
    }
    Ok(())
}

/// Called with what's about to be set aside or removed.
#[cfg(test)]
type RemoveHook = Box<dyn FnMut(&Path)>;

#[cfg(test)]
thread_local! {
    static BEFORE_REMOVING: std::cell::RefCell<Option<RemoveHook>> =
        const { std::cell::RefCell::new(None) };
}

/// Test seam: `hook` runs right before each folder is set aside and each
/// path is removed, in this thread, until [`stop_watching`].
#[cfg(test)]
fn watch_removing(hook: impl FnMut(&Path) + 'static) {
    BEFORE_REMOVING.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

#[cfg(test)]
fn stop_watching() {
    BEFORE_REMOVING.with(|h| *h.borrow_mut() = None);
}

fn before_removing(_path: &Path) {
    #[cfg(test)]
    BEFORE_REMOVING.with(|h| {
        if let Some(hook) = h.borrow_mut().as_mut() {
            hook(_path);
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Environment, Harness, Iskillo, Scope};
    use iskillo_testkit::FakeHome;
    use std::cell::RefCell;
    use std::fs::{OpenOptions, TryLockError};
    use std::rc::Rc;

    /// Whether another process would find the data folder held right now:
    /// a lock taken through a new handle is refused.
    fn held(data_dir: &Path) -> bool {
        let file = OpenOptions::new()
            .write(true)
            .open(data_dir.join(crate::DATA_LOCK_FILE))
            .expect("the lock file is there");
        match file.try_lock() {
            Ok(()) => false,
            Err(TryLockError::WouldBlock) => true,
            Err(TryLockError::Error(e)) => panic!("locking: {e}"),
        }
    }

    #[test]
    fn the_data_folder_is_held_from_the_first_folder_set_aside_to_the_last_file_removed() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        for on in [false, true] {
            let plan = iskillo
                .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, on)
                .expect("plans");
            iskillo.apply(&plan).expect("applies");
        }
        let uninstall = iskillo.plan_uninstall("legacy-deploy").expect("plans");
        iskillo.uninstall(&uninstall).expect("uninstalls");
        let preview = iskillo.plan_clear_history().expect("previews");
        let data_dir = iskillo.data_dir().to_path_buf();
        let seen: Rc<RefCell<Vec<(PathBuf, bool)>>> = Rc::default();
        let record = Rc::clone(&seen);

        watch_removing(move |path| {
            record
                .borrow_mut()
                .push((path.to_path_buf(), held(&data_dir)));
        });
        let cleared = iskillo.clear_history(&preview);
        stop_watching();

        assert!(cleared.is_ok(), "{cleared:?}");
        let seen = seen.borrow();
        assert!(seen.len() > 6, "it set aside and removed: {seen:?}");
        let unheld: Vec<_> = seen.iter().filter(|(_, held)| !held).collect();
        assert!(unheld.is_empty(), "removed without the lock: {unheld:?}");
        assert!(!held(iskillo.data_dir()), "let go once done");
    }

    fn two_changes(home: &FakeHome) -> Iskillo {
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        for on in [false, true] {
            let plan = iskillo
                .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, on)
                .expect("plans");
            iskillo.apply(&plan).expect("applies");
        }
        iskillo
    }

    #[test]
    fn a_folder_no_entry_owns_is_set_aside_under_a_name_no_entry_can_take() {
        let home = FakeHome::machine();
        let iskillo = two_changes(&home);
        let backups = iskillo.data_dir().join(BACKUPS);
        fs::create_dir_all(backups.join("9")).unwrap();
        fs::write(backups.join("9/0-settings.json.before"), "{}").unwrap();
        let preview = iskillo.plan_clear_history().expect("previews");
        let seen: Rc<RefCell<Vec<String>>> = Rc::default();
        let record = Rc::clone(&seen);

        watch_removing(move |path| {
            if path.parent().and_then(Path::file_name) == Some(BACKUPS.as_ref()) {
                record
                    .borrow_mut()
                    .push(path.file_name().unwrap().to_string_lossy().into_owned());
            }
        });
        iskillo.clear_history(&preview).expect("clears");
        stop_watching();

        let seen = seen.borrow();
        assert!(seen.contains(&".clearing-1-0".to_owned()), "{seen:?}");
        assert!(seen.contains(&".clearing-orphan-0".to_owned()), "{seen:?}");
        assert!(
            !seen.iter().any(|name| name.starts_with(".clearing-9")),
            "{seen:?}"
        );
    }

    #[test]
    fn a_refusal_that_cant_move_everything_back_says_so_and_marks_those_entries() {
        let home = FakeHome::machine();
        let iskillo = two_changes(&home);
        let preview = iskillo.plan_clear_history().expect("previews");
        let backups = iskillo.data_dir().join(BACKUPS);
        // The second folder is gone when it's set aside, and a folder with
        // something in it now sits where the first one was, so it can't be
        // moved back. (Not a file: Windows' rename replaces a file with a
        // folder; no OS's rename replaces a folder that isn't empty.)
        let mut calls = 0;
        let first = backups.join("1");
        watch_removing(move |path| {
            calls += 1;
            if calls == 2 {
                fs::remove_dir_all(path).unwrap();
                fs::create_dir(&first).unwrap();
                fs::write(first.join("in-the-way"), "x").unwrap();
            }
        });
        let refused = iskillo.clear_history(&preview);
        stop_watching();

        let Err(ClearHistoryError::Stopped {
            entries,
            not_put_back,
            ..
        }) = &refused
        else {
            panic!("{refused:?}");
        };
        assert_eq!(entries, &vec![1]);
        assert_eq!(not_put_back, &vec!["backups/.clearing-1-0".to_owned()]);
        let words = refused.unwrap_err().to_string();
        assert!(words.contains("backups/.clearing-1-0"), "{words}");
        assert!(words.contains("can no longer be undone"), "{words}");
        let activity = iskillo.activity().unwrap();
        let cleared = |id: u64| {
            activity
                .iter()
                .find(|entry| entry.id == id)
                .unwrap()
                .history_cleared_at
                .is_some()
        };
        assert!(cleared(1), "its backups are out of reach");
        assert!(!cleared(2));
        assert_eq!(iskillo.undo(1), Err(WriteError::HistoryCleared(1)));
    }

    /// Found in review: the log unreadable after a failed save still has
    /// every folder moved back.
    #[test]
    fn a_log_that_cant_be_saved_or_read_again_still_has_every_folder_moved_back() {
        let home = FakeHome::machine();
        let iskillo = two_changes(&home);
        let preview = iskillo.plan_clear_history().expect("previews");
        let data_dir = iskillo.data_dir().to_path_buf();
        let backups = data_dir.join(BACKUPS);
        let before = names_in(&backups).unwrap();
        let mut calls = 0;
        let dd = data_dir.clone();
        // The log becomes a folder: saving it fails, and so would reading it.
        watch_removing(move |_| {
            calls += 1;
            if calls == 2 {
                let log = dd.join("activity.json");
                fs::remove_file(&log).unwrap();
                fs::create_dir(&log).unwrap();
                fs::write(log.join("x"), "x").unwrap();
            }
        });
        let refused = iskillo.clear_history(&preview);
        stop_watching();

        assert!(refused.is_err(), "{refused:?}");
        let after = names_in(&backups).unwrap();
        assert_eq!(after, before, "folders left aside: {after:?}");
    }

    #[test]
    fn a_folder_that_cant_be_set_aside_puts_back_what_moved_and_clears_nothing() {
        let home = FakeHome::machine();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        for on in [false, true] {
            let plan = iskillo
                .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, on)
                .expect("plans");
            iskillo.apply(&plan).expect("applies");
        }
        let preview = iskillo.plan_clear_history().expect("previews");
        let backups = iskillo.data_dir().join(BACKUPS);
        let before = names_in(&backups).unwrap();
        // The second folder is gone by the time it's set aside (as if
        // another program held it): renaming it is refused.
        let mut calls = 0;
        watch_removing(move |path| {
            calls += 1;
            if calls == 2 {
                fs::remove_dir_all(path).unwrap();
            }
        });
        let refused = iskillo.clear_history(&preview);
        stop_watching();

        assert!(
            matches!(
                refused,
                Err(ClearHistoryError::Write(WriteError::Io { .. }))
            ),
            "{refused:?}"
        );
        // The first folder is back in place; nothing is marked cleared.
        let after = names_in(&backups).unwrap();
        assert_eq!(after, before[..1], "nothing is left set aside");
        assert!(
            backups
                .join(&before[0])
                .join("0-settings.json.before")
                .is_file()
        );
        assert!(
            iskillo
                .activity()
                .unwrap()
                .iter()
                .all(|entry| entry.history_cleared_at.is_none())
        );
    }
}
