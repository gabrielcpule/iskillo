//! Where the data folder's lock and Activity's "started" entry (#59) meet the
//! Project fence checked right before each write (#58), for a bulk change
//! (#22): a Project folder that becomes a link leading outside the Project
//! after the change has started writing is refused at that write, with the
//! lock still held, and the change is put back byte for byte and taken out of
//! Activity. An Undo tried again after one that stopped keeps Activity's
//! record of what the first try put back when the fence refuses it, so it can
//! still be finished.

use super::{WriteError, apply_watched};
use crate::activity::ActivityLog;
use crate::data_lock::DATA_LOCK_FILE;
use crate::{Environment, Format, Harness, Iskillo, Scope, Sharing};
use iskillo_testkit::{FakeHome, LinkTarget, names};
use std::fs::{self, TryLockError};
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

const LOCAL: &str = "code/acme-web/.claude/settings.local.json";
const EXCLUDE: &str = "code/acme-web/.git/info/exclude";

#[test]
fn a_project_folder_linked_outside_mid_change_is_refused_at_its_write_with_the_lock_held() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let bulk = iskillo.plan_bulk_turn(
        &[
            ("csv-wrangler".to_owned(), Harness::ClaudeCode),
            ("flaky-test-hunter".to_owned(), Harness::ClaudeCode),
        ],
        Scope::Project(home.join(names::ACME_WEB)),
        false,
    );
    assert_eq!(bulk.changes.len(), 2, "{bulk:?}");
    let plan = bulk.plan;
    // git's exclude list is written first, then the Just-me file.
    assert_eq!(plan.files.len(), 2);
    let lines = plan
        .files
        .iter()
        .filter(|f| f.format == Format::Lines)
        .count();
    assert_eq!(lines, 1);
    let local_before = fs::read(home.join(LOCAL)).unwrap();
    let exclude_before = fs::read(home.join(EXCLUDE)).unwrap();

    let writing = iskillo.start_writing().expect("takes the locks");
    let mut writes = 0;
    let mut lock_held = Vec::new();
    let mut logged = Vec::new();
    let mut before_write = || {
        // Another process can't take the data folder now.
        let other = fs::OpenOptions::new()
            .write(true)
            .open(iskillo.data_dir().join(DATA_LOCK_FILE))
            .unwrap();
        lock_held.push(matches!(other.try_lock(), Err(TryLockError::WouldBlock)));
        // The change is in Activity before each write.
        let log = crate::activity::ActivityLog::load(iskillo.data_dir()).unwrap();
        logged.push(log.newest_first().first().is_some_and(|e| e.unfinished));
        if writes == lines {
            // Right before the Just-me file: its folder moves out of the
            // Project and a link to it takes its place.
            fs::rename(
                home.join("code/acme-web/.claude"),
                home.join("elsewhere-claude"),
            )
            .unwrap();
            home.link_dir(
                "code/acme-web/.claude",
                LinkTarget::InHome("elsewhere-claude"),
            );
        }
        writes += 1;
    };

    let refused = apply_watched(
        iskillo.data_dir(),
        iskillo.home(),
        "now".to_owned(),
        &plan,
        &mut before_write,
    );
    drop(writing);

    match refused {
        Err(WriteError::OutsideProject { file }) => {
            assert!(file.ends_with("settings.local.json"), "{file}");
        }
        other => panic!("not refused at the fenced write: {other:?}"),
    }
    assert_eq!(writes, lines + 1, "stopped at the Just-me file");
    assert!(lock_held.iter().all(|held| *held), "{lock_held:?}");
    assert!(logged.iter().all(|logged| *logged), "{logged:?}");
    assert_eq!(
        fs::read(home.join(EXCLUDE)).unwrap(),
        exclude_before,
        "the exclude line put back"
    );
    assert_eq!(
        fs::read(home.join("elsewhere-claude/settings.local.json")).unwrap(),
        local_before,
        "nothing written through the link"
    );
    assert!(
        iskillo.activity().expect("reads Activity").is_empty(),
        "put back entirely, so taken out of Activity"
    );
}

// --- An Undo the fence refuses, after an earlier Undo stopped (#59 × #58) ------

const OPENCODE: &str = "code/acme-web/opencode.json";
const INFO: &str = "code/acme-web/.git/info";
const ELSEWHERE_INFO: &str = "elsewhere-info";

/// Every file under the home with its bytes, leaving out iskillo's own data.
fn files(home: &FakeHome, iskillo: &Iskillo) -> Vec<(PathBuf, Vec<u8>)> {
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
    walk(home.path(), iskillo.data_dir(), &mut out);
    out.sort();
    out
}

/// A bulk change in acme-web: csv-wrangler in Claude Code (Just me, so git's
/// exclude list too) and release-notes in OpenCode (Shared via git, chosen):
/// three files. Applied; with the files as they were before it.
fn applied_bulk(home: &FakeHome, iskillo: &Iskillo) -> (u64, Vec<(PathBuf, Vec<u8>)>) {
    let original = files(home, iskillo);
    let bulk = iskillo.plan_bulk_turn_as(
        &[
            ("csv-wrangler".to_owned(), Harness::ClaudeCode, None),
            (
                "release-notes".to_owned(),
                Harness::OpenCode,
                Some(Sharing::SharedViaGit),
            ),
        ],
        Scope::Project(home.join(names::ACME_WEB)),
        false,
    );
    assert_eq!(bulk.changes.len(), 2, "{bulk:?}");
    let mut written: Vec<_> = bulk
        .plan
        .files
        .iter()
        .map(|f| f.file.path.clone())
        .collect();
    written.sort();
    let mut expected = vec![home.join(EXCLUDE), home.join(LOCAL), home.join(OPENCODE)];
    expected.sort();
    assert_eq!(written, expected);
    let entry = iskillo.apply(&bulk.plan).expect("applies");
    (entry.id, original)
}

/// The files of entry `id` an Undo has put back so far, as Activity says.
fn put_back(iskillo: &Iskillo, id: u64) -> Vec<PathBuf> {
    let log = ActivityLog::load(iskillo.data_dir()).unwrap();
    let entry = log.entry(id).expect("the entry").clone();
    entry
        .files
        .iter()
        .filter(|f| f.undone)
        .map(|f| f.file.path.clone())
        .collect()
}

fn is_undoing(iskillo: &Iskillo, id: u64) -> bool {
    let log = ActivityLog::load(iskillo.data_dir()).unwrap();
    log.entry(id).expect("the entry").undoing
}

/// Undoes entry `id`, stopping dead (as a crash would) once Activity says
/// one file is put back. Which one.
fn undo_stopping_after_one(iskillo: &Iskillo, id: u64) -> PathBuf {
    let plan = iskillo.plan_undo(id).expect("plans the Undo");
    let mut before_write = || {
        if !put_back(iskillo, id).is_empty() {
            // Unwinds without the panic message a failing test prints.
            std::panic::resume_unwind(Box::new("crash"));
        }
    };
    let stopped = catch_unwind(AssertUnwindSafe(|| {
        apply_watched(
            iskillo.data_dir(),
            iskillo.home(),
            "now".to_owned(),
            &plan,
            &mut before_write,
        )
    }));
    assert!(stopped.is_err(), "the Undo stopped");
    assert!(is_undoing(iskillo, id));
    let back = put_back(iskillo, id);
    assert_eq!(back.len(), 1, "{back:?}");
    back[0].clone()
}

/// Moves acme-web's git `info` folder out of the Project and puts a link to
/// it in its place.
fn link_info_outside(home: &FakeHome) {
    fs::rename(home.join(INFO), home.join(ELSEWHERE_INFO)).unwrap();
    home.link_dir(INFO, LinkTarget::InHome(ELSEWHERE_INFO));
}

/// Undoes [`link_info_outside`].
fn unlink_info(home: &FakeHome) {
    let link = home.join(INFO);
    if fs::remove_file(&link).is_err() {
        // A junction on Windows.
        fs::remove_dir(&link).unwrap();
    }
    fs::rename(home.join(ELSEWHERE_INFO), link).unwrap();
}

/// Turns the Project's file `path` into a link to a copy outside the
/// Project. The copy's path.
#[cfg(unix)]
fn link_outside(home: &FakeHome, path: &Path) -> PathBuf {
    let outside = home.join(&format!(
        "outside-{}",
        path.file_name().unwrap().to_string_lossy()
    ));
    fs::rename(path, &outside).unwrap();
    std::os::unix::fs::symlink(&outside, path).unwrap();
    outside
}

/// (a) An Undo that stopped is tried again, and the fence refuses it right
/// before its first write: nothing was written, so Activity must still say
/// it's being undone, with the file the first try put back, and the Undo
/// finishes once the link is gone.
#[cfg(unix)]
#[test]
fn a_retried_undo_refused_at_its_first_write_can_still_be_finished() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let (id, original) = applied_bulk(&home, &iskillo);
    let first = undo_stopping_after_one(&iskillo, id);
    let next = [home.join(LOCAL), home.join(OPENCODE)]
        .into_iter()
        .find(|p| *p != first)
        .expect("a Project file not put back yet");

    let plan = iskillo.plan_undo(id).expect("plans the Undo again");
    let mut outside = None;
    let mut before_write = || {
        if outside.is_none() {
            outside = Some(link_outside(&home, &next));
        }
    };
    let refused = apply_watched(
        iskillo.data_dir(),
        iskillo.home(),
        "now".to_owned(),
        &plan,
        &mut before_write,
    );

    assert!(
        matches!(refused, Err(WriteError::OutsideProject { .. })),
        "{refused:?}"
    );
    assert!(is_undoing(&iskillo, id), "still being undone");
    assert_eq!(
        put_back(&iskillo, id),
        vec![first],
        "the first try's record kept"
    );
    fs::remove_file(&next).unwrap();
    fs::rename(outside.unwrap(), &next).unwrap();
    iskillo.undo(id).expect("the Undo finishes");
    assert_eq!(files(&home, &iskillo), original, "byte for byte");
}

/// (b) A change the fence refuses at its first file wrote nothing, so
/// Activity is as it was.
#[test]
fn a_change_refused_at_its_first_file_leaves_activity_as_it_was() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let earlier = iskillo
        .plan_turn("release-notes", Harness::Codex, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&earlier).expect("applies");
    let bulk = iskillo.plan_bulk_turn(
        &[
            ("csv-wrangler".to_owned(), Harness::ClaudeCode),
            ("flaky-test-hunter".to_owned(), Harness::ClaudeCode),
        ],
        Scope::Project(home.join(names::ACME_WEB)),
        false,
    );
    assert_eq!(bulk.changes.len(), 2, "{bulk:?}");
    let activity = iskillo.activity().expect("reads Activity");
    let exclude_before = fs::read(home.join(EXCLUDE)).unwrap();
    let mut writes = 0;
    let mut before_write = || {
        // git's exclude list comes first.
        if writes == 0 {
            link_info_outside(&home);
        }
        writes += 1;
    };

    let refused = apply_watched(
        iskillo.data_dir(),
        iskillo.home(),
        "now".to_owned(),
        &bulk.plan,
        &mut before_write,
    );

    assert!(
        matches!(refused, Err(WriteError::OutsideProject { .. })),
        "{refused:?}"
    );
    assert_eq!(writes, 1, "refused at its first file");
    assert_eq!(iskillo.activity().expect("reads Activity"), activity);
    assert_eq!(
        fs::read(home.join(ELSEWHERE_INFO).join("exclude")).unwrap(),
        exclude_before,
        "nothing written through the link"
    );
    unlink_info(&home);
}

/// (c) An Undo tried again after one that stopped is refused in the middle,
/// after it put another file back: that file goes back as the change left
/// it, Activity still says it's being undone (with the first try's file),
/// and the Undo finishes later.
#[test]
fn a_retried_undo_refused_in_the_middle_can_still_be_finished() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let (id, original) = applied_bulk(&home, &iskillo);
    let first = undo_stopping_after_one(&iskillo, id);

    let plan = iskillo.plan_undo(id).expect("plans the Undo again");
    let mut linked = false;
    let mut before_write = || {
        // Once this try put the other Project file back too, before git's
        // exclude list (put back last).
        if !linked && put_back(&iskillo, id).len() == 2 {
            link_info_outside(&home);
            linked = true;
        }
    };
    let refused = apply_watched(
        iskillo.data_dir(),
        iskillo.home(),
        "now".to_owned(),
        &plan,
        &mut before_write,
    );

    assert!(linked, "refused in the middle");
    assert!(
        matches!(refused, Err(WriteError::OutsideProject { .. })),
        "{refused:?}"
    );
    assert!(is_undoing(&iskillo, id), "still being undone");
    assert_eq!(
        put_back(&iskillo, id),
        vec![first],
        "the file this try put back went back; the first try's stays"
    );
    unlink_info(&home);
    iskillo.undo(id).expect("the Undo finishes");
    assert_eq!(files(&home, &iskillo), original, "byte for byte");
}
