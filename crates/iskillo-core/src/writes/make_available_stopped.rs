//! Make available in Codex (#37) under the roll-back protocol: every write
//! it makes (Codex's switch, the folder made for links, each link, the
//! record in iskillo's data folder), and every write of the fix that removes
//! a link its owner left dangling, is stopped dead before each write and
//! before the change is marked finished. The Undo of the entry left behind
//! puts every file, link and folder back exactly, the record too; an Undo
//! that stops is finished by undoing again.

use super::apply_watched;
use crate::{Environment, Iskillo, Plan, SetupFindingKind};
use iskillo_testkit::FakeHome;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

const CHART_STORE: &str = ".orchestra/skills/01-data-tools/chart-maker";

fn machine() -> FakeHome {
    FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .orchestra()
        .build()
}

/// Codex has no skills folder of its own: the change makes it.
fn no_codex_folder() -> FakeHome {
    let home = machine();
    fs::remove_dir_all(home.join(".codex/skills")).unwrap();
    home
}

fn make_available(iskillo: &Iskillo) -> Plan {
    let asked = ["orchestra/chart-maker", "orchestra/csv-wrangler"].map(str::to_owned);
    iskillo
        .plan_make_available(&asked)
        .expect("plans making them available")
        .plan
}

/// Made available, then Orchestra uninstalled chart-maker.
fn left_dangling() -> FakeHome {
    let home = machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    iskillo.apply(&make_available(&iskillo)).expect("applies");
    fs::remove_dir_all(home.join(CHART_STORE)).unwrap();
    home
}

fn remove_dangling(iskillo: &Iskillo) -> Plan {
    let found = iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| {
            matches!(
                &f.kind,
                SetupFindingKind::DanglingLink {
                    made_available: Some(_),
                    ..
                }
            )
        })
        .expect("the broken link finding");
    iskillo.plan_setup_fix(&found.id).expect("plans the fix")
}

/// A fake home, and the plan to stop part way.
type Setup = (&'static str, fn() -> FakeHome, fn(&Iskillo) -> Plan);

const SETUPS: [Setup; 3] = [
    ("into Codex's folder", machine, make_available),
    ("with Codex's folder made", no_codex_folder, make_available),
    ("the dangling link removed", left_dangling, remove_dangling),
];

/// Everything under the home except iskillo's data folder: each file's
/// bytes, each link's target as written, each empty folder.
fn snapshot(home: &FakeHome, data_dir: &Path) -> Vec<(PathBuf, String)> {
    fn walk(at: &Path, skip: &Path, out: &mut Vec<(PathBuf, String)>) {
        let mut entries: Vec<_> = fs::read_dir(at).unwrap().map(Result::unwrap).collect();
        if entries.is_empty() {
            out.push((at.to_path_buf(), "<empty folder>".to_owned()));
        }
        entries.sort_by_key(|e| e.path());
        for entry in entries {
            let path = entry.path();
            if path == skip {
                continue;
            }
            if iskillo_testkit::is_link(&path) {
                let target = fs::read_link(&path).unwrap_or_default();
                out.push((path, format!("link to {}", target.display())));
            } else if path.is_dir() {
                walk(&path, skip, out);
            } else {
                let bytes = fs::read(&path).unwrap();
                out.push((path, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
    }
    let mut out = Vec::new();
    walk(home.path(), data_dir, &mut out);
    out
}

/// Applies `plan`, stopping dead right before write `stop` (from 0). Whether
/// it got that far.
fn stop_at(iskillo: &Iskillo, plan: &Plan, stop: usize) -> bool {
    let mut writes = 0;
    let mut before_write = || {
        if writes == stop {
            // Unwinds without the panic message a failing test prints.
            std::panic::resume_unwind(Box::new("crash"));
        }
        writes += 1;
    };
    catch_unwind(AssertUnwindSafe(|| {
        apply_watched(
            iskillo.data_dir(),
            iskillo.home(),
            "now".to_owned(),
            plan,
            &mut before_write,
        )
        .expect("applies")
    }))
    .is_err()
}

#[test]
fn a_change_that_stops_at_any_write_leaves_an_entry_whose_undo_puts_everything_back() {
    for (what, make, plan_it) in SETUPS {
        let mut stopped = 0;
        for stop in 0..20 {
            let home = make();
            let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
            let before = snapshot(&home, iskillo.data_dir());
            let recorded = iskillo.made_available();
            let entries = iskillo.activity().expect("reads Activity").len();
            let plan = plan_it(&iskillo);
            if !stop_at(&iskillo, &plan, stop) {
                break;
            }
            stopped += 1;

            let activity = iskillo.activity().expect("reads Activity");
            assert_eq!(
                activity.len(),
                entries + 1,
                "{what}: stopped before write {stop}"
            );
            assert!(
                activity[0].unfinished,
                "{what}: stopped before write {stop}"
            );
            let undone = iskillo.undo(activity[0].id);

            assert!(
                undone.is_ok(),
                "{what}: stopped before write {stop}: {undone:?}"
            );
            assert_eq!(
                snapshot(&home, iskillo.data_dir()),
                before,
                "{what}: stopped before write {stop}"
            );
            assert_eq!(
                iskillo.made_available(),
                recorded,
                "{what}: stopped before write {stop}"
            );
        }
        assert!(stopped >= 3, "{what}: stopped at each write ({stopped})");
    }
}

#[test]
fn an_undo_that_stops_at_any_write_is_finished_by_undoing_again() {
    for (what, make, plan_it) in SETUPS {
        let mut stopped = 0;
        for stop in 0..20 {
            let home = make();
            let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
            let before = snapshot(&home, iskillo.data_dir());
            let recorded = iskillo.made_available();
            let entry = iskillo.apply(&plan_it(&iskillo)).expect("applies");
            let undo = iskillo.plan_undo(entry.id).expect("plans the undo");
            if !stop_at(&iskillo, &undo, stop) {
                break;
            }
            stopped += 1;

            let undone = iskillo.undo(entry.id);

            assert!(
                undone.is_ok(),
                "{what}: Undo stopped before write {stop}: {undone:?}"
            );
            assert_eq!(
                snapshot(&home, iskillo.data_dir()),
                before,
                "{what}: Undo stopped before write {stop}"
            );
            assert_eq!(
                iskillo.made_available(),
                recorded,
                "{what}: Undo stopped before write {stop}"
            );
        }
        assert!(stopped >= 3, "{what}: stopped at each write ({stopped})");
    }
}
