//! iskillo's data folder is locked for the whole of a change (its check, its
//! writes and its Activity entry), so two iskillo processes (two app windows,
//! or the app and the CLI) never take the same Activity id, mix each other's
//! backups or drop an entry. The lock is the OS's own file lock, so it goes
//! when a process dies.
//!
//! The two-process tests run this test binary again as the other processes:
//! [`child`] does the work when [`CHILD`] is set, and is a no-op otherwise.

use iskillo_core::inventory::Scope;
use iskillo_core::{ActivityEntry, DATA_LOCK_FILE, Environment, Harness, Iskillo, WriteError};
use iskillo_testkit::FakeHome;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::time::Duration;

/// Set (to the fake home, a Harness and a count) in a child process.
const CHILD: &str = "ISKILLO_DATA_LOCK_CHILD";
/// How many times each child turns its Skill off and on again.
const ROUNDS: usize = 12;

fn open(home: &Path) -> Iskillo {
    Iskillo::new(Environment::stand_in(home)).expect("opens")
}

/// The Skill each child switches, each in its own Harness's settings file,
/// so the two never plan against each other's files: only the data folder is
/// shared.
fn skill_of(harness: Harness) -> &'static str {
    match harness {
        Harness::ClaudeCode => "csv-wrangler",
        _ => "release-notes",
    }
}

/// The child: turns its Skill off and on [`ROUNDS`] times, as fast as it can.
#[test]
fn child() {
    let Ok(spec) = std::env::var(CHILD) else {
        return;
    };
    let mut parts = spec.split('|');
    let home = PathBuf::from(parts.next().expect("a home"));
    let harness = match parts.next().expect("a harness") {
        "claude" => Harness::ClaudeCode,
        _ => Harness::Codex,
    };
    let iskillo = open(&home);
    let skill = skill_of(harness);
    for _ in 0..ROUNDS {
        for on in [false, true] {
            let plan = iskillo
                .plan_turn(skill, harness, Scope::Global, on)
                .unwrap_or_else(|e| panic!("planning {skill}: {e}"));
            iskillo
                .apply(&plan)
                .unwrap_or_else(|e| panic!("applying {skill}: {e}"));
        }
    }
}

/// Runs [`child`] in another process over `home`.
fn spawn_child(home: &Path, harness: &str) -> Child {
    Command::new(std::env::current_exe().expect("the test binary"))
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(CHILD, format!("{}|{harness}", home.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("starts the child")
}

/// Every file under the home with its bytes, leaving out iskillo's own data.
fn files(home: &Path, data_dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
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

fn backup(iskillo: &Iskillo, relative: &Option<String>) -> Option<Vec<u8>> {
    relative
        .as_ref()
        .map(|relative| fs::read(iskillo.data_dir().join(relative)).expect("the backup is there"))
}

#[test]
fn two_processes_changing_at_once_keep_every_activity_entry_and_its_own_backups() {
    let home = FakeHome::machine();
    let iskillo = open(home.path());
    let before = files(home.path(), iskillo.data_dir());

    let children = [
        spawn_child(home.path(), "claude"),
        spawn_child(home.path(), "codex"),
    ];
    for child in children {
        let output = child.wait_with_output().expect("the child ran");
        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }

    let mut activity = iskillo.activity().expect("reads Activity");
    activity.reverse();
    let ids: Vec<u64> = activity.iter().map(|entry| entry.id).collect();
    let expected: Vec<u64> = (1..=(4 * ROUNDS) as u64).collect();
    assert_eq!(ids, expected, "every change has its own entry");
    assert!(activity.iter().all(|entry| !entry.unfinished));
    // Each file's backups chain: every change starts from exactly what the
    // one before it left, so none was lost and no backup is another's.
    for harness in [Harness::ClaudeCode, Harness::Codex] {
        let of_harness: Vec<&ActivityEntry> = activity
            .iter()
            .filter(|entry| entry.steps.iter().any(|step| step.harness == Some(harness)))
            .collect();
        assert_eq!(of_harness.len(), 2 * ROUNDS, "{harness}");
        let file = &of_harness[0].files[0].file;
        let original = before
            .iter()
            .find(|(path, _)| *path == file.path)
            .map(|(_, bytes)| bytes.clone());
        let mut last = original.clone();
        for entry in &of_harness {
            assert_eq!(entry.files.len(), 1);
            assert_eq!(entry.files[0].file, *file);
            assert_eq!(
                backup(&iskillo, &entry.files[0].backup),
                last,
                "#{}",
                entry.id
            );
            last = backup(&iskillo, &entry.files[0].written);
        }
        assert_eq!(last, original, "{harness}: off and on again");
    }

    for entry in activity.iter().rev() {
        iskillo
            .undo(entry.id)
            .unwrap_or_else(|e| panic!("undoing #{}: {e}", entry.id));
    }
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
}

/// Holds the data folder's lock as another iskillo process would.
fn hold_lock(iskillo: &Iskillo) -> fs::File {
    fs::create_dir_all(iskillo.data_dir()).unwrap();
    let file = fs::OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(iskillo.data_dir().join(DATA_LOCK_FILE))
        .unwrap();
    file.lock().unwrap();
    file
}

fn open_waiting(home: &Path, wait: Duration) -> Iskillo {
    Iskillo::new(Environment {
        busy_wait: wait,
        ..Environment::stand_in(home)
    })
    .expect("opens")
}

#[test]
fn a_change_while_another_window_holds_the_data_folder_is_refused_as_busy_and_writes_nothing() {
    let home = FakeHome::machine();
    let iskillo = open_waiting(home.path(), Duration::from_millis(200));
    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");
    let before = files(home.path(), iskillo.data_dir());
    let held = hold_lock(&iskillo);

    let refused = iskillo.apply(&plan);

    assert_eq!(refused, Err(WriteError::Busy));
    assert!(
        refused
            .unwrap_err()
            .to_string()
            .contains("another iskillo window or command")
    );
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
    assert!(iskillo.activity().expect("reads Activity").is_empty());

    drop(held);
    assert!(iskillo.apply(&plan).is_ok(), "goes through once it's free");
}

#[test]
fn undo_and_install_wait_for_the_data_folder_too() {
    let home = FakeHome::machine();
    let iskillo = open_waiting(home.path(), Duration::from_millis(200));
    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");
    let entry = iskillo.apply(&plan).expect("applies");
    let held = hold_lock(&iskillo);

    assert_eq!(iskillo.undo(entry.id), Err(WriteError::Busy));
    let replanned = iskillo.apply_replanning(&plan, |iskillo| {
        iskillo.plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
    });
    assert_eq!(replanned, Err(WriteError::Busy));

    drop(held);
    assert!(iskillo.undo(entry.id).is_ok());
}

#[test]
fn a_change_waits_a_moment_for_another_window_to_finish() {
    let home = FakeHome::machine();
    let iskillo = open_waiting(home.path(), Duration::from_secs(10));
    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");
    let held = hold_lock(&iskillo);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });

    let applied = iskillo.apply(&plan);

    release.join().unwrap();
    assert!(applied.is_ok(), "{applied:?}");
}

/// The child that holds the lock and is then killed, as a crash would.
#[test]
fn holder() {
    let Ok(home) = std::env::var(HOLDER) else {
        return;
    };
    let iskillo = open(Path::new(&home));
    let _held = hold_lock(&iskillo);
    println!("holding");
    std::thread::sleep(Duration::from_secs(60));
}

const HOLDER: &str = "ISKILLO_DATA_LOCK_HOLDER";

#[test]
fn a_window_that_crashes_while_changing_leaves_the_data_folder_free() {
    use std::io::{BufRead, BufReader};
    let home = FakeHome::machine();
    let iskillo = open_waiting(home.path(), Duration::from_millis(200));
    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");
    let mut holder = Command::new(std::env::current_exe().expect("the test binary"))
        .args(["--exact", "holder", "--nocapture", "--test-threads=1"])
        .env(HOLDER, home.path())
        .stdout(Stdio::piped())
        .spawn()
        .expect("starts the holder");
    let mut lines = BufReader::new(holder.stdout.take().unwrap()).lines();
    assert!(
        lines.any(|line| line.is_ok_and(|line| line.contains("holding"))),
        "the holder took the lock"
    );
    assert_eq!(iskillo.apply(&plan), Err(WriteError::Busy));

    holder.kill().expect("stops the holder");
    holder.wait().unwrap();

    // Windows may take a moment to let go of a dead process's locks.
    let patient = open_waiting(home.path(), Duration::from_secs(10));
    assert!(patient.apply(&plan).is_ok(), "the lock went with it");
}
