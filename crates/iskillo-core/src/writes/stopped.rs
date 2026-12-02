//! However a change stops (iskillo killed, the computer off), it is already
//! in Activity before its first write, so it can be undone: the Undo of an
//! entry that didn't finish puts back exactly the files it got to, byte for
//! byte. An Undo that stops can be finished by undoing again. Each change is
//! stopped dead before every write it makes and before it's marked finished.

use super::just_me_order::{CHANGES, MakePlan, Setup, files, setup, stop_at};
use crate::{Harness, Plan, Scope};

fn skill_off_everywhere(setup: &Setup) -> Plan {
    setup
        .iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
        .expect("plans")
}

fn codex_skill_off(setup: &Setup) -> Plan {
    setup
        .iskillo
        .plan_turn("release-notes", Harness::Codex, Scope::Global, false)
        .expect("plans")
}

fn every_change() -> Vec<(&'static str, MakePlan)> {
    let mut changes: Vec<(&str, MakePlan)> = vec![
        ("a Skill turned off everywhere", skill_off_everywhere),
        ("a Codex Skill turned off", codex_skill_off),
    ];
    changes.extend(CHANGES);
    changes
}

#[test]
fn a_change_that_stops_is_in_activity_and_its_undo_puts_every_file_back() {
    for (what, make) in every_change() {
        let mut stopped = 0;
        for stop in 0..20 {
            let setup = setup();
            let original = files(&setup);
            if !stop_at(&setup, &make(&setup), stop) {
                break;
            }
            stopped += 1;

            let activity = setup.iskillo.activity().expect("reads Activity");
            assert_eq!(activity.len(), 1, "{what}, stopped before write {stop}");
            assert!(
                activity[0].unfinished,
                "{what}, stopped before write {stop}"
            );
            let undone = setup.iskillo.undo(activity[0].id);

            assert!(
                undone.is_ok(),
                "{what}, stopped before write {stop}: {undone:?}"
            );
            assert_eq!(
                files(&setup),
                original,
                "{what}, stopped before write {stop}"
            );
        }
        assert!(stopped >= 2, "{what}: stopped at each write ({stopped})");
    }
}

#[test]
fn an_undo_that_stops_is_finished_by_undoing_again() {
    for (what, make) in every_change() {
        let mut stopped = 0;
        for stop in 0..20 {
            let setup = setup();
            let original = files(&setup);
            let entry = setup.iskillo.apply(&make(&setup)).expect("applies");
            let undo = setup.iskillo.plan_undo(entry.id).expect("plans the undo");
            if !stop_at(&setup, &undo, stop) {
                break;
            }
            stopped += 1;

            let activity = setup.iskillo.activity().expect("reads Activity");
            assert_eq!(
                activity.len(),
                1,
                "{what}, Undo stopped before write {stop}"
            );
            assert!(
                activity[0].undoing,
                "{what}, Undo stopped before write {stop}"
            );
            assert_eq!(activity[0].undone_at, None);
            let undone = setup.iskillo.undo(entry.id);

            assert!(
                undone.is_ok(),
                "{what}, Undo stopped before write {stop}: {undone:?}"
            );
            assert!(!undone.unwrap().undoing);
            assert_eq!(
                files(&setup),
                original,
                "{what}, Undo stopped before write {stop}"
            );
        }
        assert!(stopped >= 2, "{what}: stopped at each write ({stopped})");
    }
}
