//! Where the data folder's lock and Activity's "started" entry (#59) meet the
//! Project fence checked right before each write (#58), for a bulk change
//! (#22): a Project folder that becomes a link leading outside the Project
//! after the change has started writing is refused at that write, with the
//! lock still held, and the change is put back byte for byte and taken out of
//! Activity.

use super::{WriteError, apply_watched};
use crate::data_lock::DATA_LOCK_FILE;
use crate::{Environment, Format, Harness, Iskillo, Scope};
use iskillo_testkit::{FakeHome, LinkTarget, names};
use std::fs::{self, TryLockError};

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
