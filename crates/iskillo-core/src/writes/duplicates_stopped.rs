//! Fix duplicates (#36) under Uninstall's roll-back protocol (#33): every
//! folder write the fix makes (a link removed, the folder made for links, a
//! link made) is stopped dead before each write and before the change is
//! marked finished, and the Undo of the entry left behind puts every file,
//! link and folder back exactly. An Undo that stops can be finished by
//! undoing again.

use super::apply_watched;
use crate::{Environment, Iskillo, Plan, SetupFindingKind};
use iskillo_testkit::{FakeHome, LinkTarget};
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: {name}.\n---\n")
}

/// OpenCode's folder holds an extra link to the Library's alpha (removed by
/// the fix), and solo is only in Claude Code's folder (linked in).
fn extra_link_and_one_to_link_in() -> FakeHome {
    let home = FakeHome::empty();
    home.write(".config/opencode/opencode.jsonc", "{}\n");
    home.write(".agents/skills/alpha/SKILL.md", &skill_md("alpha"));
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::Relative("../../../.agents/skills/alpha"),
    );
    home.write(".claude/skills/solo/SKILL.md", &skill_md("solo"));
    home
}

/// OpenCode has no skills folder of its own: the fix makes it, for the
/// links it puts in it.
fn folder_to_make() -> FakeHome {
    let home = FakeHome::empty();
    home.write(".config/opencode/opencode.jsonc", "{}\n");
    home.write(".agents/skills/alpha/SKILL.md", &skill_md("alpha"));
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.write(".claude/skills/solo/SKILL.md", &skill_md("solo"));
    home.write(".claude/skills/duo/SKILL.md", &skill_md("duo"));
    home
}

/// Makes a fake home for one of the fix's shapes.
type MakeHome = fn() -> FakeHome;

const SETUPS: [(&str, MakeHome); 2] = [
    (
        "an extra link and one linked in",
        extra_link_and_one_to_link_in,
    ),
    ("OpenCode's folder made for links", folder_to_make),
];

fn fix(iskillo: &Iskillo) -> Plan {
    let found = iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| matches!(f.kind, SetupFindingKind::SeenTwice { .. }))
        .expect("the seen twice finding");
    let plan = iskillo.plan_setup_fix(&found.id).expect("plans the fix");
    assert!(!plan.folders.is_empty());
    plan
}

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
fn a_fix_that_stops_at_any_write_leaves_an_entry_whose_undo_puts_everything_back() {
    for (what, make) in SETUPS {
        let mut stopped = 0;
        for stop in 0..20 {
            let home = make();
            let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
            let before = snapshot(&home, iskillo.data_dir());
            let plan = fix(&iskillo);
            if !stop_at(&iskillo, &plan, stop) {
                break;
            }
            stopped += 1;

            let activity = iskillo.activity().expect("reads Activity");
            assert_eq!(activity.len(), 1, "{what}: stopped before write {stop}");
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
        }
        assert!(stopped >= 3, "{what}: stopped at each write ({stopped})");
    }
}

#[test]
fn an_undo_of_a_fix_that_stops_at_any_write_is_finished_by_undoing_again() {
    for (what, make) in SETUPS {
        let mut stopped = 0;
        for stop in 0..20 {
            let home = make();
            let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
            let before = snapshot(&home, iskillo.data_dir());
            let entry = iskillo.apply(&fix(&iskillo)).expect("applies");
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
        }
        assert!(stopped >= 3, "{what}: stopped at each write ({stopped})");
    }
}
