//! Clear history (#45): iskillo never prunes its backups on its own, so every
//! Activity entry stays undoable until the user clears the history in
//! Settings. Clearing removes the backups of finished entries (the files'
//! before and after copies, the `undo/` snapshots and the Skill folders
//! Uninstall and Unpin kept) and keeps the Activity list, each cleared entry
//! marked so its Undo is refused for that reason. An entry iskillo didn't
//! finish (or didn't finish undoing) keeps its backups. It holds the data
//! folder's lock throughout and never follows a link out of the data folder.

use iskillo_core::{
    ActivityEntry, ClearHistoryError, DATA_LOCK_FILE, Environment, FolderWrite, Harness, Iskillo,
    LeftReason, Scope, SetupFindingKind, WriteError,
};
use iskillo_testkit::{FakeHome, LinkTarget};
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

const LEGACY: &str = "legacy-deploy";

fn machine() -> (FakeHome, Iskillo) {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    (home, iskillo)
}

fn turn(iskillo: &Iskillo, skill: &str, on: bool) -> ActivityEntry {
    let plan = iskillo
        .plan_turn(skill, Harness::ClaudeCode, Scope::Global, on)
        .unwrap_or_else(|e| panic!("planning {skill}: {e}"));
    iskillo
        .apply(&plan)
        .unwrap_or_else(|e| panic!("applying {skill}: {e}"))
}

fn uninstall(iskillo: &Iskillo, skill: &str) -> ActivityEntry {
    let plan = iskillo.plan_uninstall(skill).expect("plans the uninstall");
    iskillo.uninstall(&plan).expect("uninstalls")
}

/// The folder an Uninstall entry kept in the data folder.
fn kept_folder(iskillo: &Iskillo, entry: &ActivityEntry) -> PathBuf {
    entry
        .folders
        .iter()
        .find_map(|folder| match folder {
            FolderWrite::MoveAside {
                kept: Some(kept), ..
            } => Some(
                kept.split('/')
                    .fold(iskillo.data_dir().to_path_buf(), |p, part| p.join(part)),
            ),
            _ => None,
        })
        .expect("the uninstall kept the folder")
}

/// Every backup an entry names, relative to the data folder.
fn backups_of(entry: &ActivityEntry) -> Vec<String> {
    entry
        .files
        .iter()
        .flat_map(|file| [file.backup.clone(), file.written.clone()])
        .flatten()
        .collect()
}

/// Everything under the home except iskillo's data folder, with bytes.
fn outside_data(home: &Path, data_dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(at: &Path, skip: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(at).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path == skip {
                continue;
            }
            if path.is_dir() && !iskillo_testkit::is_link(&path) {
                walk(&path, skip, out);
            } else {
                out.push((path.clone(), fs::read(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(home, data_dir, &mut out);
    out.sort();
    out
}

/// Sets `field` on Activity entry `id` in the log on disk, as iskillo does
/// when it stops partway through a change (`unfinished`) or its Undo
/// (`undoing`).
fn mark(iskillo: &Iskillo, id: u64, field: &str) {
    let path = iskillo.data_dir().join("activity.json");
    let mut log: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&path).unwrap()).unwrap();
    for entry in log["entries"].as_array_mut().unwrap() {
        if entry["id"] == id {
            entry[field] = serde_json::Value::Bool(true);
        }
    }
    fs::write(&path, serde_json::to_string_pretty(&log).unwrap()).unwrap();
}

#[test]
fn clearing_history_removes_every_backup_and_kept_folder_and_keeps_activity() {
    let (home, iskillo) = machine();
    let off = turn(&iskillo, "csv-wrangler", false);
    let on = turn(&iskillo, "csv-wrangler", true);
    let removed = uninstall(&iskillo, LEGACY);
    let undone = turn(&iskillo, "csv-wrangler", false);
    iskillo.undo(undone.id).expect("undoes");
    let kept = kept_folder(&iskillo, &removed);
    assert!(kept.join("SKILL.md").is_file(), "the uninstall kept it");
    let before = outside_data(home.path(), iskillo.data_dir());

    let preview = iskillo.plan_clear_history().expect("previews");

    assert_eq!(preview.entries, vec![off.id, on.id, removed.id, undone.id]);
    assert!(preview.left.is_empty());
    assert!(preview.bytes > 0, "it frees the backups' bytes");

    let cleared = iskillo.clear_history(&preview).expect("clears");

    assert_eq!(cleared.entries, preview.entries);
    assert_eq!(cleared.bytes, preview.bytes);
    assert!(cleared.not_removed.is_empty(), "{:?}", cleared.not_removed);
    assert!(!kept.exists(), "the kept folder is gone");
    for entry in [&off, &on, &removed, &undone] {
        for backup in backups_of(entry) {
            assert!(
                !iskillo.data_dir().join(&backup).exists(),
                "#{}: {backup}",
                entry.id
            );
        }
    }
    let left: Vec<String> = fs::read_dir(iskillo.data_dir().join("backups"))
        .map(|entries| {
            entries
                .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
                .collect()
        })
        .unwrap_or_default();
    assert!(left.is_empty(), "left in backups: {left:?}");
    assert_eq!(
        outside_data(home.path(), iskillo.data_dir()),
        before,
        "nothing outside the data folder changed"
    );

    let activity = iskillo.activity().expect("reads Activity");
    assert_eq!(activity.len(), 4, "every entry is still listed");
    assert!(activity.iter().all(|e| e.history_cleared_at.is_some()));
    assert_eq!(
        activity
            .iter()
            .find(|e| e.id == undone.id)
            .and_then(|e| e.undone_at.clone()),
        iskillo.activity().unwrap()[0].undone_at,
        "an undone entry stays undone"
    );
    for entry in [&off, &on, &removed] {
        let refused = iskillo.undo(entry.id);
        assert_eq!(refused, Err(WriteError::HistoryCleared(entry.id)));
        assert_eq!(
            iskillo.plan_undo(entry.id),
            Err(WriteError::HistoryCleared(entry.id))
        );
    }
    let words = WriteError::HistoryCleared(removed.id).to_string();
    assert!(words.contains("history was cleared"), "{words}");
    assert_eq!(
        iskillo.undo(undone.id),
        Err(WriteError::AlreadyUndone(undone.id))
    );
}

#[test]
fn changes_after_clearing_are_backed_up_and_undoable_again() {
    let (home, iskillo) = machine();
    turn(&iskillo, "csv-wrangler", false);
    let preview = iskillo.plan_clear_history().expect("previews");
    iskillo.clear_history(&preview).expect("clears");
    let settings = fs::read(home.join(".claude/settings.json")).unwrap();

    let on = turn(&iskillo, "csv-wrangler", true);

    assert!(on.id > preview.entries[0], "ids keep counting up");
    iskillo.undo(on.id).expect("the new change undoes");
    assert_eq!(
        fs::read(home.join(".claude/settings.json")).unwrap(),
        settings
    );
    let again = iskillo.plan_clear_history().expect("previews");
    assert_eq!(again.entries, vec![on.id], "only the new entry is left");
}

#[test]
fn an_unfinished_or_undoing_entry_keeps_its_backups_and_its_undo() {
    let (_home, iskillo) = machine();
    let finished = turn(&iskillo, "csv-wrangler", false);
    let stopped = uninstall(&iskillo, LEGACY);
    let undoing = turn(&iskillo, "csv-wrangler", true);
    mark(&iskillo, stopped.id, "unfinished");
    mark(&iskillo, undoing.id, "undoing");
    let kept = kept_folder(&iskillo, &stopped);

    let preview = iskillo.plan_clear_history().expect("previews");

    assert_eq!(preview.entries, vec![finished.id]);
    let left: Vec<(u64, LeftReason)> = preview.left.iter().map(|l| (l.id, l.reason)).collect();
    assert_eq!(
        left,
        vec![
            (stopped.id, LeftReason::Unfinished),
            (undoing.id, LeftReason::Undoing)
        ]
    );

    let cleared = iskillo.clear_history(&preview).expect("clears");

    assert_eq!(cleared.left, preview.left);
    assert!(
        kept.join("SKILL.md").is_file(),
        "the unfinished entry's folder stays"
    );
    for entry in [&stopped, &undoing] {
        for backup in backups_of(entry) {
            assert!(
                iskillo.data_dir().join(&backup).is_file(),
                "#{}: {backup}",
                entry.id
            );
        }
    }
    let activity = iskillo.activity().unwrap();
    for entry in &activity {
        assert_eq!(
            entry.history_cleared_at.is_some(),
            entry.id == finished.id,
            "#{}",
            entry.id
        );
    }
    iskillo
        .undo(undoing.id)
        .expect("finishing the stopped Undo still works");
    iskillo
        .undo(stopped.id)
        .expect("the unfinished uninstall is still undone");
    assert!(iskillo.home().join(".agents/skills").join(LEGACY).is_dir());
}

#[test]
fn a_link_inside_a_kept_folder_is_removed_as_a_link_and_what_it_leads_to_survives() {
    let (home, iskillo) = machine();
    let removed = uninstall(&iskillo, LEGACY);
    let kept = kept_folder(&iskillo, &removed);
    let precious = home.write("outside/precious/notes.md", "keep me\n");
    let in_home = kept
        .strip_prefix(home.path())
        .expect("the data folder is in the fake home");
    let in_home = in_home.to_string_lossy().replace('\\', "/");
    // A directory link (a junction on Windows) inside the kept Skill folder,
    // leading out of the data folder.
    let link = home.link_dir(
        &format!("{in_home}/linked"),
        LinkTarget::InHome("outside/precious"),
    );
    assert!(iskillo_testkit::is_link(&link));
    assert!(link.join("notes.md").is_file(), "the link leads out");

    let preview = iskillo.plan_clear_history().expect("previews");
    let cleared = iskillo.clear_history(&preview).expect("clears");

    assert!(cleared.not_removed.is_empty(), "{:?}", cleared.not_removed);
    assert!(!kept.exists(), "the kept folder is gone");
    assert_eq!(fs::read_to_string(&precious).unwrap(), "keep me\n");
    assert!(precious.parent().unwrap().is_dir());
}

#[cfg(unix)]
#[test]
fn a_file_link_inside_a_kept_folder_is_removed_without_touching_its_target() {
    let (home, iskillo) = machine();
    let removed = uninstall(&iskillo, LEGACY);
    let kept = kept_folder(&iskillo, &removed);
    let precious = home.write("outside/secret.txt", "keep me too\n");
    std::os::unix::fs::symlink(&precious, kept.join("secret.txt")).unwrap();
    // The kept folder itself replaced by a link leading out: removed as a
    // link, never walked.
    let elsewhere = home.write("outside/tree/inner.md", "and me\n");
    let folders = kept.parent().unwrap().to_path_buf();
    fs::rename(&kept, folders.join("real")).unwrap();
    std::os::unix::fs::symlink(elsewhere.parent().unwrap(), &kept).unwrap();

    let preview = iskillo.plan_clear_history().expect("previews");
    iskillo.clear_history(&preview).expect("clears");

    assert!(!folders.exists());
    assert_eq!(fs::read_to_string(&precious).unwrap(), "keep me too\n");
    assert_eq!(fs::read_to_string(&elsewhere).unwrap(), "and me\n");
}

#[test]
fn clearing_while_another_window_holds_the_data_folder_is_refused_and_removes_nothing() {
    let (_home, iskillo) = machine();
    let iskillo = Iskillo::new(Environment {
        busy_wait: Duration::from_millis(200),
        ..Environment::stand_in(iskillo.home())
    })
    .expect("opens");
    let off = turn(&iskillo, "csv-wrangler", false);
    let preview = iskillo.plan_clear_history().expect("previews");
    let held = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(iskillo.data_dir().join(DATA_LOCK_FILE))
        .unwrap();
    held.lock().unwrap();

    let refused = iskillo.clear_history(&preview);

    assert_eq!(refused, Err(ClearHistoryError::Write(WriteError::Busy)));
    for backup in backups_of(&off) {
        assert!(iskillo.data_dir().join(&backup).is_file(), "{backup}");
    }
    assert!(iskillo.activity().unwrap()[0].history_cleared_at.is_none());
    drop(held);
    iskillo.undo(off.id).expect("still undoable");
}

#[test]
fn clearing_after_history_changed_since_the_preview_is_refused_and_removes_nothing() {
    let (_home, iskillo) = machine();
    let off = turn(&iskillo, "csv-wrangler", false);
    let preview = iskillo.plan_clear_history().expect("previews");
    let on = turn(&iskillo, "csv-wrangler", true);

    let refused = iskillo.clear_history(&preview);

    assert_eq!(refused, Err(ClearHistoryError::ChangedSinceShown));
    for backup in backups_of(&off).into_iter().chain(backups_of(&on)) {
        assert!(iskillo.data_dir().join(&backup).is_file(), "{backup}");
    }
    assert!(
        iskillo
            .activity()
            .unwrap()
            .iter()
            .all(|e| e.history_cleared_at.is_none())
    );
}

#[test]
fn an_undo_planned_before_clearing_is_refused_once_the_history_is_cleared() {
    let (home, iskillo) = machine();
    let off = turn(&iskillo, "csv-wrangler", false);
    let plan = iskillo.plan_undo(off.id).expect("plans the undo");
    let settings = fs::read(home.join(".claude/settings.json")).unwrap();
    let preview = iskillo.plan_clear_history().expect("previews");
    iskillo.clear_history(&preview).expect("clears");

    assert_eq!(
        iskillo.apply(&plan),
        Err(WriteError::HistoryCleared(off.id))
    );
    assert_eq!(
        fs::read(home.join(".claude/settings.json")).unwrap(),
        settings
    );
}

#[test]
fn with_nothing_to_clear_the_preview_says_so_and_clearing_changes_nothing() {
    let (_home, iskillo) = machine();

    let preview = iskillo.plan_clear_history().expect("previews");

    assert!(preview.entries.is_empty());
    assert_eq!(preview.bytes, 0);
    let cleared = iskillo.clear_history(&preview).expect("clears nothing");
    assert!(cleared.entries.is_empty());
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn leftover_backups_no_entry_owns_are_cleared_too() {
    let (home, iskillo) = machine();
    let off = turn(&iskillo, "csv-wrangler", false);
    // A change that stopped before it was logged, or one put back entirely,
    // leaves backups no Activity entry names.
    home.write(
        &format!(
            "{}/backups/9/0-settings.json.before",
            iskillo
                .data_dir()
                .strip_prefix(home.path())
                .unwrap()
                .to_string_lossy()
                .replace('\\', "/")
        ),
        "{}\n",
    );

    let preview = iskillo.plan_clear_history().expect("previews");

    assert_eq!(preview.entries, vec![off.id], "only real entries count");
    iskillo.clear_history(&preview).expect("clears");
    assert!(!iskillo.data_dir().join("backups/9").exists());
}

#[test]
fn an_entry_set_aside_by_a_clear_history_that_stopped_is_cleared_by_the_next_one() {
    let (_home, iskillo) = machine();
    let off = turn(&iskillo, "csv-wrangler", false);
    let on = turn(&iskillo, "csv-wrangler", true);
    // iskillo was killed after setting #1's backups aside, before it marked
    // the entry cleared.
    let backups = iskillo.data_dir().join("backups");
    fs::rename(
        backups.join(off.id.to_string()),
        backups.join(format!(".clearing-{}-0", off.id)),
    )
    .unwrap();

    let preview = iskillo.plan_clear_history().expect("previews");

    assert_eq!(preview.entries, vec![off.id, on.id]);
    iskillo.clear_history(&preview).expect("clears");
    assert!(!backups.exists() || fs::read_dir(&backups).unwrap().next().is_none());
    assert_eq!(
        iskillo.undo(off.id),
        Err(WriteError::HistoryCleared(off.id))
    );
}

/// A leftover set-aside folder named for an id (from an earlier iskillo, or
/// one Windows wouldn't let go of) never makes a later entry that took the
/// same id count as having backups: an entry with none at all (Fix
/// duplicates: links only) stays undoable. Found in review.
#[test]
fn a_stale_set_aside_folder_marks_a_links_only_entry_that_reused_its_id() {
    let (_home, iskillo) = machine();
    let found = iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| matches!(f.kind, SetupFindingKind::SeenTwice { .. }))
        .expect("seen twice");
    let plan = iskillo.plan_setup_fix(&found.id).expect("plans");
    assert!(plan.files.is_empty(), "links only: {:?}", plan.files.len());
    let backups = iskillo.data_dir().join("backups");
    // The id the fix will take, left over from an orphan an earlier clear set
    // aside but couldn't delete.
    fs::create_dir_all(backups.join(".clearing-1-0")).unwrap();
    fs::write(backups.join(".clearing-1-0/0-settings.json.before"), "{}").unwrap();
    let fix = iskillo.apply(&plan).expect("fixes");
    assert_eq!(fix.id, 1);
    assert!(!backups.join("1").exists(), "the fix has no backups");

    let preview = iskillo.plan_clear_history().unwrap();
    iskillo.clear_history(&preview).unwrap();

    assert_eq!(preview.entries, Vec::<u64>::new(), "wrongly listed");
    assert!(!backups.join(".clearing-1-0").exists(), "the leftover goes");
    assert!(iskillo.undo(fix.id).is_ok());
}

#[cfg(unix)]
#[test]
fn a_read_only_folder_inside_a_kept_folder_is_still_removed() {
    use std::os::unix::fs::PermissionsExt;
    let (_home, iskillo) = machine();
    let removed = uninstall(&iskillo, LEGACY);
    let kept = kept_folder(&iskillo, &removed);
    let locked = kept.join("locked");
    fs::create_dir_all(&locked).unwrap();
    fs::write(locked.join("inside.md"), "x").unwrap();
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555)).unwrap();

    let preview = iskillo.plan_clear_history().expect("previews");
    let cleared = iskillo.clear_history(&preview).expect("clears");

    assert!(cleared.not_removed.is_empty(), "{:?}", cleared.not_removed);
    assert!(!kept.exists());
}
