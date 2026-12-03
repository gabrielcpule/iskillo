//! Where batch 3's tickets meet the bulk switch (#22): a bulk change is one
//! Plan applied through the same pipeline as a single switch, so it holds
//! iskillo's data folder for the whole change (#59); each Skill in it gets
//! its own switch's refusal for a Project (#57: Shared via git not chosen,
//! Codex's Everywhere-only switches); and it never reads a Project's files
//! endlessly or writes through a link leading out of the Project (#58).

use iskillo_core::inventory::Scope;
use iskillo_core::{
    BulkTurn, DATA_LOCK_FILE, Environment, Harness, Iskillo, Sharing, TurnError, WriteError,
};
use iskillo_testkit::{FakeHome, LinkTarget, names};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
#[cfg(unix)]
use std::sync::mpsc;
use std::time::Duration;

const ACME: &str = names::ACME_WEB;
const NOTES: &str = names::NOTES_CLI;
const NOTES_OPENCODE: &str = "code/notes-cli/opencode.jsonc";

fn open(home: &Path) -> Iskillo {
    Iskillo::new(Environment::stand_in(home)).expect("opens")
}

fn open_waiting(home: &Path, wait: Duration) -> Iskillo {
    Iskillo::new(Environment {
        busy_wait: wait,
        ..Environment::stand_in(home)
    })
    .expect("opens")
}

fn project(home: &FakeHome, rel: &str) -> Scope {
    Scope::Project(home.join(rel))
}

fn turns(asked: &[(&str, Harness)]) -> Vec<(String, Harness)> {
    asked.iter().map(|(s, h)| ((*s).to_owned(), *h)).collect()
}

/// Every file under the home with its bytes, leaving out iskillo's own data.
fn files(home: &Path, data_dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(at: &Path, skip: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(listing) = fs::read_dir(at) else {
            return;
        };
        for entry in listing.map(Result::unwrap) {
            let path = entry.path();
            if path == skip {
                continue;
            }
            if path.is_dir() && !iskillo_testkit::is_link(&path) {
                walk(&path, skip, out);
            } else if path.is_file() || iskillo_testkit::is_link(&path) {
                out.push((path.clone(), fs::read(&path).unwrap_or_default()));
            }
        }
    }
    let mut out = Vec::new();
    walk(home, data_dir, &mut out);
    out.sort();
    out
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

/// Runs `work` on its own thread, so an endless read fails the test instead
/// of hanging it.
#[cfg(unix)]
fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    finished
        .recv_timeout(Duration::from_secs(20))
        .expect("finishes in time")
}

/// Three Skills in two AI tools, everywhere: two settings files.
fn everywhere_bulk(iskillo: &Iskillo, on: bool) -> BulkTurn {
    iskillo.plan_bulk_turn(
        &turns(&[
            ("csv-wrangler", Harness::ClaudeCode),
            ("flaky-test-hunter", Harness::ClaudeCode),
            ("release-notes", Harness::Codex),
        ]),
        Scope::Global,
        on,
    )
}

// --- #22 × #59: the data folder's lock --------------------------------------

#[test]
fn a_bulk_change_while_another_window_holds_the_data_folder_is_refused_whole() {
    let home = FakeHome::machine();
    let iskillo = open_waiting(home.path(), Duration::from_millis(200));
    let bulk = everywhere_bulk(&iskillo, false);
    assert_eq!(bulk.changes.len(), 3, "{bulk:?}");
    assert_eq!(bulk.plan.files.len(), 2, "two settings files");
    let before = files(home.path(), iskillo.data_dir());
    let held = hold_lock(&iskillo);

    // Both ways a front end applies it: the CLI's and the app's (which plans
    // again under the lock).
    assert_eq!(iskillo.apply(&bulk.plan), Err(WriteError::Busy));
    let replanned = iskillo.apply_replanning(&bulk.plan, |iskillo| {
        Ok::<_, ()>(everywhere_bulk(iskillo, false).plan)
    });
    assert_eq!(replanned, Err(WriteError::Busy));
    assert_eq!(
        files(home.path(), iskillo.data_dir()),
        before,
        "no file of the bulk change written"
    );
    assert!(iskillo.activity().expect("reads Activity").is_empty());

    drop(held);
    let entry = iskillo.apply(&bulk.plan).expect("applies once it's free");
    assert_eq!(iskillo.activity().expect("reads Activity").len(), 1);
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
}

#[test]
fn a_bulk_change_waits_for_another_window_to_finish() {
    let home = FakeHome::machine();
    let iskillo = open_waiting(home.path(), Duration::from_secs(10));
    let bulk = everywhere_bulk(&iskillo, false);
    let held = hold_lock(&iskillo);
    let release = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(300));
        drop(held);
    });

    let applied = iskillo.apply(&bulk.plan);

    release.join().unwrap();
    let entry = applied.expect("applies once the other window is done");
    assert_eq!(entry.files.len(), 2);
    assert!(!entry.unfinished);
}

/// Set (to the fake home and which change) in a child process.
const CHILD: &str = "ISKILLO_BULK_LOCK_CHILD";
/// How many times each child switches its Skills off and on again.
const ROUNDS: usize = 8;

/// The child: a bulk change of two Claude Code Skills, or single Codex
/// switches, off and on [`ROUNDS`] times, as fast as it can.
#[test]
fn child() {
    let Ok(spec) = std::env::var(CHILD) else {
        return;
    };
    let (home, which) = spec.split_once('|').expect("home|which");
    let iskillo = open(Path::new(home));
    for _ in 0..ROUNDS {
        for on in [false, true] {
            let plan = match which {
                "bulk" => {
                    iskillo
                        .plan_bulk_turn(
                            &turns(&[
                                ("csv-wrangler", Harness::ClaudeCode),
                                ("flaky-test-hunter", Harness::ClaudeCode),
                            ]),
                            Scope::Global,
                            on,
                        )
                        .plan
                }
                _ => iskillo
                    .plan_turn("release-notes", Harness::Codex, Scope::Global, on)
                    .unwrap_or_else(|e| panic!("planning: {e}")),
            };
            iskillo
                .apply(&plan)
                .unwrap_or_else(|e| panic!("applying ({which}): {e}"));
        }
    }
}

fn spawn_child(home: &Path, which: &str) -> Child {
    Command::new(std::env::current_exe().expect("the test binary"))
        .args(["--exact", "child", "--nocapture", "--test-threads=1"])
        .env(CHILD, format!("{}|{which}", home.display()))
        .stdout(Stdio::null())
        .stderr(Stdio::piped())
        .spawn()
        .expect("starts the child")
}

#[test]
fn a_bulk_change_and_another_process_changing_at_once_keep_every_entry_and_undo() {
    let home = FakeHome::machine();
    let iskillo = open(home.path());
    let before = files(home.path(), iskillo.data_dir());

    let children = [
        spawn_child(home.path(), "bulk"),
        spawn_child(home.path(), "single"),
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
    let bulk: Vec<_> = activity
        .iter()
        .filter(|entry| entry.steps.len() == 2)
        .collect();
    assert_eq!(bulk.len(), 2 * ROUNDS, "each bulk change is one entry");

    for entry in activity.iter().rev() {
        iskillo
            .undo(entry.id)
            .unwrap_or_else(|e| panic!("undoing #{}: {e}", entry.id));
    }
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
}

// --- #22 × #57: a Project's switches ------------------------------------------

#[test]
fn a_project_bulk_change_without_shared_via_git_chosen_writes_no_shared_file() {
    let home = FakeHome::machine();
    let iskillo = open(home.path());
    let notes = || project(&home, NOTES);
    let shared_before = fs::read(home.join(NOTES_OPENCODE)).unwrap();
    let before = files(home.path(), iskillo.data_dir());

    // Claude Code saves Just me here by default; OpenCode only in the
    // Project's shared file.
    let bulk = iskillo.plan_bulk_turn(
        &turns(&[
            ("csv-wrangler", Harness::ClaudeCode),
            ("release-notes", Harness::OpenCode),
            ("sql-formatter", Harness::OpenCode),
        ]),
        notes(),
        false,
    );

    // Per Skill, exactly as its own switch: the OpenCode ones are refused
    // with the file named, the Claude Code one goes ahead Just me.
    for skill in ["release-notes", "sql-formatter"] {
        let single = iskillo
            .plan_turn(skill, Harness::OpenCode, notes(), false)
            .expect_err("a single switch waits for Shared via git");
        assert!(matches!(single, TurnError::SharedNotChosen { .. }));
        let skipped = bulk
            .skipped
            .iter()
            .find(|s| s.name == skill)
            .unwrap_or_else(|| panic!("{skill} skipped: {bulk:?}"));
        assert_eq!(skipped.reason, single);
    }
    assert_eq!(
        bulk.changes
            .iter()
            .map(|c| (c.name.as_str(), c.harness))
            .collect::<Vec<_>>(),
        vec![("csv-wrangler", Harness::ClaudeCode)]
    );
    assert!(bulk.shared_files().is_empty(), "{:?}", bulk.shared_files());
    assert!(
        bulk.plan
            .files
            .iter()
            .all(|f| f.file.path != home.join(NOTES_OPENCODE))
    );

    let entry = iskillo.apply(&bulk.plan).expect("applies");
    assert_eq!(
        fs::read(home.join(NOTES_OPENCODE)).unwrap(),
        shared_before,
        "the team's file untouched"
    );
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
}

/// A Skill whose switch, planned over the change so far, would edit nothing
/// and that no other part of the change switches is skipped with its own
/// switch's refusal, `NothingToChange` (#57), not counted twice or as
/// "already that way". Here: csv-wrangler asked for twice, by its id and by
/// its name; the first changes it, the second edits nothing more.
#[test]
fn a_bulk_skill_whose_switch_would_edit_nothing_is_skipped_as_nothing_to_change() {
    let home = FakeHome::machine();
    let iskillo = open(home.path());
    let before = files(home.path(), iskillo.data_dir());

    let bulk = iskillo.plan_bulk_turn(
        &turns(&[
            ("orchestra/csv-wrangler", Harness::ClaudeCode),
            ("csv-wrangler", Harness::ClaudeCode),
        ]),
        Scope::Global,
        false,
    );

    assert_eq!(
        bulk.changes
            .iter()
            .map(|c| c.item.as_str())
            .collect::<Vec<_>>(),
        vec!["orchestra/csv-wrangler"]
    );
    assert!(bulk.unchanged.is_empty(), "{:?}", bulk.unchanged);
    assert!(
        matches!(
            &bulk.skipped[..],
            [skip] if skip.item == "csv-wrangler"
                && skip.reason == TurnError::NothingToChange {
                    item: "csv-wrangler".to_owned(),
                    harness: Harness::ClaudeCode,
                    on: false,
                }
        ),
        "{:?}",
        bulk.skipped
    );
    assert_eq!(bulk.plan.files.len(), 1);
    assert_eq!(bulk.plan.steps.len(), 1, "one step, not two");
    let entry = iskillo.apply(&bulk.plan).expect("applies");
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
}

#[test]
fn a_project_bulk_change_gets_codexs_project_refusals_as_a_single_switch_does() {
    let home = FakeHome::machine();
    // Codex sees `linted` everywhere through a link into the Project.
    home.write(
        "code/acme-web/tools/linted/SKILL.md",
        "---\nname: linted\ndescription: linted for tests.\n---\n",
    );
    home.link_dir(
        ".agents/skills/linted",
        LinkTarget::InHome("code/acme-web/tools/linted"),
    );
    // notes-cli, a known Project, follows acme-web's own Skill.
    home.link_dir(
        "code/notes-cli/.agents/skills/acme-lint",
        LinkTarget::InHome("code/acme-web/.agents/skills/acme-lint"),
    );
    let iskillo = open(home.path());
    let acme = || project(&home, ACME);
    let before = files(home.path(), iskillo.data_dir());
    let asked = ["linted", names::ACME_WEB_AGENTS_SKILL];

    let bulk = iskillo.plan_bulk_turn(
        &asked
            .iter()
            .map(|s| ((*s).to_owned(), Harness::Codex))
            .collect::<Vec<_>>(),
        acme(),
        false,
    );

    for skill in asked {
        let single = iskillo
            .plan_turn(skill, Harness::Codex, acme(), false)
            .expect_err("a single switch is refused");
        let skipped = bulk
            .skipped
            .iter()
            .find(|s| s.name == skill)
            .unwrap_or_else(|| panic!("{skill} skipped: {bulk:?}"));
        assert_eq!(skipped.reason, single, "{skill}");
    }
    assert!(matches!(
        bulk.skipped
            .iter()
            .find(|s| s.name == "linted")
            .unwrap()
            .reason,
        TurnError::NotForOneProject { .. }
    ));
    assert!(matches!(
        bulk.skipped
            .iter()
            .find(|s| s.name == names::ACME_WEB_AGENTS_SKILL)
            .unwrap()
            .reason,
        TurnError::AlsoInProject { .. }
    ));
    assert!(bulk.changes.is_empty());
    assert!(bulk.plan.files.is_empty());
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
}

// --- #22 × #58: untrusted Project files ---------------------------------------

/// notes-cli's `.claude` is a link to the user's own `~/.claude`: a Project
/// switch there would write the user's settings.
#[test]
fn a_bulk_change_through_a_project_folder_linked_outside_is_refused_like_a_single_switch() {
    let home = FakeHome::machine();
    home.link_dir(&format!("{NOTES}/.claude"), LinkTarget::InHome(".claude"));
    let iskillo = open(home.path());
    let notes = || project(&home, NOTES);
    let before = files(home.path(), iskillo.data_dir());
    let asked = ["csv-wrangler", "flaky-test-hunter"];

    let bulk = iskillo.plan_bulk_turn(
        &asked
            .iter()
            .map(|s| ((*s).to_owned(), Harness::ClaudeCode))
            .collect::<Vec<_>>(),
        notes(),
        false,
    );

    for skill in asked {
        let single = iskillo
            .plan_turn(skill, Harness::ClaudeCode, notes(), false)
            .expect_err("a single switch is refused when planning");
        assert!(
            single.to_string().contains("outside the project"),
            "{single}"
        );
        let skipped = bulk
            .skipped
            .iter()
            .find(|s| s.name == skill)
            .unwrap_or_else(|| panic!("{skill} skipped when planning: {bulk:?}"));
        assert_eq!(skipped.reason, single, "{skill}");
    }
    assert!(bulk.plan.files.is_empty(), "{:?}", bulk.plan.files);
    // Even applied as it is, nothing is written.
    let _ = iskillo.apply(&bulk.plan);
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
}

#[test]
fn a_bulk_change_whose_project_folder_is_linked_outside_before_applying_is_refused_whole() {
    let home = FakeHome::machine();
    let iskillo = open(home.path());
    let bulk = iskillo.plan_bulk_turn(
        &turns(&[
            ("csv-wrangler", Harness::ClaudeCode),
            ("flaky-test-hunter", Harness::ClaudeCode),
        ]),
        project(&home, NOTES),
        false,
    );
    assert_eq!(bulk.changes.len(), 2, "{bulk:?}");
    home.link_dir(&format!("{NOTES}/.claude"), LinkTarget::InHome(".claude"));
    let before = files(home.path(), iskillo.data_dir());

    let refused = iskillo.apply(&bulk.plan);

    assert!(
        matches!(refused, Err(WriteError::OutsideProject { .. })),
        "{refused:?}"
    );
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
    assert!(
        iskillo.activity().expect("reads Activity").is_empty(),
        "refused before it was logged"
    );
}

#[cfg(unix)]
#[test]
fn bulk_planning_never_reads_a_project_skill_md_endlessly() {
    let home = FakeHome::machine();
    fs::create_dir_all(home.join(&format!("{ACME}/.claude/skills/endless"))).unwrap();
    std::os::unix::fs::symlink(
        "/dev/zero",
        home.join(&format!("{ACME}/.claude/skills/endless/SKILL.md")),
    )
    .unwrap();
    let iskillo = open(home.path());
    let scope = project(&home, ACME);

    let bulk = in_time(move || {
        iskillo.plan_bulk_turn(
            &turns(&[
                ("endless", Harness::ClaudeCode),
                ("csv-wrangler", Harness::ClaudeCode),
            ]),
            scope,
            false,
        )
    });

    assert_eq!(
        bulk.changes
            .iter()
            .map(|c| c.name.as_str())
            .collect::<Vec<_>>(),
        vec!["csv-wrangler"]
    );
    assert!(
        bulk.skipped.iter().any(|s| s.item == "endless"),
        "{:?}",
        bulk.skipped
    );
}

#[test]
fn a_project_bulk_change_chosen_shared_via_git_is_fenced_and_holds_the_lock() {
    let home = FakeHome::machine();
    let iskillo = open_waiting(home.path(), Duration::from_millis(200));
    let notes = || project(&home, NOTES);
    let chosen: Vec<(String, Harness, Option<Sharing>)> = ["release-notes", "sql-formatter"]
        .iter()
        .map(|s| {
            (
                (*s).to_owned(),
                Harness::OpenCode,
                Some(Sharing::SharedViaGit),
            )
        })
        .collect();
    let bulk = iskillo.plan_bulk_turn_as(&chosen, notes(), false);
    assert_eq!(bulk.changes.len(), 2, "{bulk:?}");
    let before = files(home.path(), iskillo.data_dir());

    let held = hold_lock(&iskillo);
    assert_eq!(iskillo.apply(&bulk.plan), Err(WriteError::Busy));
    assert_eq!(files(home.path(), iskillo.data_dir()), before);
    drop(held);

    let entry = iskillo.apply(&bulk.plan).expect("applies");
    assert_ne!(files(home.path(), iskillo.data_dir()), before);
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(
        files(home.path(), iskillo.data_dir()),
        before,
        "byte for byte"
    );
}
