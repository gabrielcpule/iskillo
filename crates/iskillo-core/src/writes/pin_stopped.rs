//! Pin and Unpin (#26), and Remove the copy, Forget and Pin again (#82),
//! under the roll-back protocol (#33): each is stopped dead before every
//! write it makes (the link removed and the copy made, the copy moved aside
//! and the link made again, Codex's switch, the Pin record) and before the
//! change is marked finished. The Undo of the entry left
//! behind puts every file, link and folder back exactly, an Undo that stops
//! is finished by undoing again, and at no point does an AI tool load two
//! Skills of the same name.

use super::apply_watched;
use crate::inventory::State;
use crate::{Environment, Harness, Iskillo, Plan, Scope};
use iskillo_testkit::FakeHome;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

const SKILL: &str = "release-notes";
const LIBRARY_ID: &str = "npx-skills:acme-labs/agent-skills/release-notes";

fn machine() -> (FakeHome, Iskillo) {
    let home = FakeHome::builder().claude_code().codex().library().build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    (home, iskillo)
}

/// A change to stop: its name, what to do before it, and its plan.
type Shape = (&'static str, fn(&Iskillo), fn(&Iskillo) -> Plan);

fn nothing(_: &Iskillo) {}

/// Codex's own skills folder isn't there yet: the Pin makes it.
fn no_codex_skills_folder(iskillo: &Iskillo) {
    fs::remove_dir_all(iskillo.home().join(".codex/skills")).expect("removes it");
}

fn pinned_in_claude_code(iskillo: &Iskillo) {
    let plan = iskillo.plan_pin(SKILL, Harness::ClaudeCode).expect("plans");
    iskillo.apply(&plan).expect("pins");
}

fn pinned_in_codex(iskillo: &Iskillo) {
    let plan = iskillo.plan_pin(SKILL, Harness::Codex).expect("plans");
    iskillo.apply(&plan).expect("pins");
}

fn uninstall(iskillo: &Iskillo) {
    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    iskillo.uninstall(&plan).expect("uninstalls");
}

/// Pinned in Claude Code, then the Library's Skill uninstalled.
fn pinned_in_claude_code_then_uninstalled(iskillo: &Iskillo) {
    pinned_in_claude_code(iskillo);
    uninstall(iskillo);
}

/// Pinned in Codex, then the Library's Skill uninstalled.
fn pinned_in_codex_then_uninstalled(iskillo: &Iskillo) {
    pinned_in_codex(iskillo);
    uninstall(iskillo);
}

/// Pinned in Codex, then the copy deleted by hand.
fn pinned_in_codex_copy_deleted(iskillo: &Iskillo) {
    pinned_in_codex(iskillo);
    fs::remove_dir_all(iskillo.home().join(".codex/skills").join(SKILL)).expect("deletes it");
}

fn remove_in_claude_code(iskillo: &Iskillo) -> Plan {
    iskillo
        .plan_remove_pinned_copy("folder/release-notes", Harness::ClaudeCode)
        .expect("plans")
}

fn remove_in_codex(iskillo: &Iskillo) -> Plan {
    iskillo
        .plan_remove_pinned_copy("folder:codex/release-notes", Harness::Codex)
        .expect("plans")
}

fn forget_in_codex(iskillo: &Iskillo) -> Plan {
    iskillo
        .plan_forget_pin(LIBRARY_ID, Harness::Codex)
        .expect("plans")
}

fn pin_in_claude_code(iskillo: &Iskillo) -> Plan {
    iskillo.plan_pin(SKILL, Harness::ClaudeCode).expect("plans")
}

fn pin_in_codex(iskillo: &Iskillo) -> Plan {
    iskillo.plan_pin(SKILL, Harness::Codex).expect("plans")
}

fn unpin_in_claude_code(iskillo: &Iskillo) -> Plan {
    iskillo
        .plan_unpin(SKILL, Harness::ClaudeCode)
        .expect("plans")
}

fn unpin_in_codex(iskillo: &Iskillo) -> Plan {
    iskillo.plan_unpin(SKILL, Harness::Codex).expect("plans")
}

const SHAPES: [Shape; 9] = [
    ("Pin in Claude Code", nothing, pin_in_claude_code),
    ("Pin in Codex", nothing, pin_in_codex),
    (
        "Pin in Codex, making its skills folder",
        no_codex_skills_folder,
        pin_in_codex,
    ),
    (
        "Unpin in Claude Code",
        pinned_in_claude_code,
        unpin_in_claude_code,
    ),
    ("Unpin in Codex", pinned_in_codex, unpin_in_codex),
    (
        "Remove in Claude Code after Uninstall",
        pinned_in_claude_code_then_uninstalled,
        remove_in_claude_code,
    ),
    (
        "Remove in Codex after Uninstall",
        pinned_in_codex_then_uninstalled,
        remove_in_codex,
    ),
    (
        "Forget in Codex with the copy deleted",
        pinned_in_codex_copy_deleted,
        forget_in_codex,
    ),
    (
        "Pin again in Codex",
        pinned_in_codex_copy_deleted,
        pin_in_codex,
    ),
];

/// How many Skills named release-notes each AI tool loads (turned on).
fn loaded(iskillo: &Iskillo) -> Vec<(Harness, usize)> {
    let inventory = iskillo.inventory(Scope::Global);
    inventory
        .harnesses
        .iter()
        .map(|&harness| {
            let on = inventory
                .all_skills()
                .filter(|item| item.name == SKILL)
                .filter(|item| item.entry(harness).is_some_and(|e| e.state == State::On))
                .count();
            (harness, on)
        })
        .collect()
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

/// The Pin records, as iskillo keeps them.
fn records(iskillo: &Iskillo) -> Option<String> {
    fs::read_to_string(iskillo.data_dir().join(crate::PINS_FILE)).ok()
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
fn a_pin_or_unpin_that_stops_at_any_write_leaves_an_entry_whose_undo_puts_everything_back() {
    for (what, set_up, plan) in SHAPES {
        let mut stopped = 0;
        for stop in 0..20 {
            let (home, iskillo) = machine();
            set_up(&iskillo);
            let before = snapshot(&home, iskillo.data_dir());
            let kept = records(&iskillo);
            let earlier = iskillo.activity().expect("reads Activity").len();
            let plan = plan(&iskillo);
            if !stop_at(&iskillo, &plan, stop) {
                break;
            }
            stopped += 1;
            for (harness, on) in loaded(&iskillo) {
                assert!(
                    on <= 1,
                    "{what}: stopped before write {stop}: {harness} loads {on}"
                );
            }

            let activity = iskillo.activity().expect("reads Activity");
            assert_eq!(
                activity.len(),
                earlier + 1,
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
                records(&iskillo),
                kept,
                "{what}: stopped before write {stop}"
            );
        }
        assert!(stopped >= 3, "{what}: stopped at each write ({stopped})");
    }
}

#[test]
fn an_undo_of_a_pin_or_unpin_that_stops_at_any_write_is_finished_by_undoing_again() {
    for (what, set_up, plan) in SHAPES {
        let mut stopped = 0;
        for stop in 0..20 {
            let (home, iskillo) = machine();
            set_up(&iskillo);
            let before = snapshot(&home, iskillo.data_dir());
            let kept = records(&iskillo);
            let entry = iskillo.apply(&plan(&iskillo)).expect("applies");
            let undo = iskillo.plan_undo(entry.id).expect("plans the undo");
            if !stop_at(&iskillo, &undo, stop) {
                break;
            }
            stopped += 1;
            for (harness, on) in loaded(&iskillo) {
                assert!(
                    on <= 1,
                    "{what}: Undo stopped before write {stop}: {harness} loads {on}"
                );
            }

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
                records(&iskillo),
                kept,
                "{what}: Undo stopped before write {stop}"
            );
        }
        assert!(stopped >= 3, "{what}: stopped at each write ({stopped})");
    }
}
