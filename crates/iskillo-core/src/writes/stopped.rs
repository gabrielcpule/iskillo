//! However a change stops (iskillo killed, the computer off), it is already
//! in Activity before its first write, so it can be undone: the Undo of an
//! entry that didn't finish puts back exactly the files it got to, byte for
//! byte. An Undo that stops can be finished by undoing again. Each change is
//! stopped dead before every write it makes and before it's marked finished.

use super::just_me_order::{CHANGES, LOCAL, MakePlan, Setup, files, setup, stop_at};
use crate::{Format, Harness, Plan, Scope, Sharing};
use std::fs;
use std::path::{Path, PathBuf};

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

/// A Skill on in the Project's Just-me file, turned off Shared via git: the
/// change writes the shared file and the Just-me one (and git's exclude list).
fn shared_off(setup: &Setup) -> Plan {
    fs::create_dir_all(setup.dir.join(".claude")).unwrap();
    fs::write(
        setup.dir.join(LOCAL),
        "{\"skillOverrides\":{\"csv-wrangler\":\"on\"}}\n",
    )
    .unwrap();
    setup
        .iskillo
        .plan_turn_as(
            "csv-wrangler",
            Harness::ClaudeCode,
            Scope::Project(setup.dir.clone()),
            false,
            Sharing::SharedViaGit,
        )
        .expect("plans")
}

/// Adds a key to the Project's shared settings file, as another tool would.
fn edit_shared_elsewhere(setup: &Setup) {
    let path = setup.dir.join(".claude").join("settings.json");
    let text = fs::read_to_string(&path).expect("the shared file");
    let edited = text.replacen('{', "{\n  \"model\": \"opus\",", 1);
    assert_ne!(edited, text);
    fs::write(&path, edited).unwrap();
}

/// The text files under the home (iskillo writes no other kind), with paths
/// relative to it and the home's own path taken out of their text, to
/// compare two homes. Of git's own files only its exclude list counts: the
/// rest name commits made at different times.
fn relative_files(setup: &Setup) -> Vec<(PathBuf, String)> {
    let home = setup.home.path().to_string_lossy().into_owned();
    // A JSON or TOML file holds the home as an escaped string: on Windows
    // its `\` doubled (`C:\\Users\\...`).
    let quoted = serde_json::to_string(&home).unwrap();
    let escaped = &quoted[1..quoted.len() - 1];
    let exclude = Path::new(".git").join("info").join("exclude");
    files(setup)
        .into_iter()
        .filter_map(|(path, bytes)| {
            let path = path.strip_prefix(setup.home.path()).unwrap().to_path_buf();
            let in_git = path.components().any(|part| part.as_os_str() == ".git");
            if in_git && !path.ends_with(&exclude) {
                return None;
            }
            let text = String::from_utf8(bytes).ok()?;
            Some((path, text.replace(escaped, "~").replace(&home, "~")))
        })
        .collect()
}

#[test]
fn an_undo_that_stops_after_a_later_edit_is_finished_by_undoing_again() {
    // Where an Undo that isn't stopped leaves everything.
    let reference = setup();
    let entry = reference
        .iskillo
        .apply(&shared_off(&reference))
        .expect("applies");
    edit_shared_elsewhere(&reference);
    reference.iskillo.undo(entry.id).expect("undoes");
    let expected = relative_files(&reference);

    let mut stopped = 0;
    for stop in 0..20 {
        let setup = setup();
        let entry = setup.iskillo.apply(&shared_off(&setup)).expect("applies");
        edit_shared_elsewhere(&setup);
        let undo = setup.iskillo.plan_undo(entry.id).expect("plans the undo");
        assert!(undo.files.len() >= 2);
        if !stop_at(&setup, &undo, stop) {
            break;
        }
        stopped += 1;

        let undone = setup.iskillo.undo(entry.id);

        assert!(
            undone.is_ok(),
            "Undo stopped before write {stop}: {undone:?}"
        );
        assert_eq!(
            relative_files(&setup),
            expected,
            "Undo stopped before write {stop}"
        );
    }
    assert!(stopped >= 2, "stopped at each write ({stopped})");
}

#[test]
fn the_undo_of_a_change_that_stopped_leaves_alone_a_file_it_never_wrote() {
    let theirs = "{\"skillOverrides\":{\"csv-wrangler\":\"off\"},\"theirs\":true}\n";
    let mut checked = 0;
    for stop in 1..20 {
        let setup = setup();
        let plan = shared_off(&setup);
        let mut expected = files(&setup);
        if !stop_at(&setup, &plan, stop) {
            break;
        }
        // The files the change hadn't got to yet; someone else then edits one.
        let not_reached: Vec<PathBuf> = plan
            .files
            .iter()
            .filter(|write| write.format != Format::Lines)
            .filter(|write| fs::read_to_string(&write.file.path).ok() == write.before)
            .map(|write| write.file.path.clone())
            .collect();
        let Some(edited) = not_reached.first() else {
            continue;
        };
        checked += 1;
        fs::write(edited, theirs).unwrap();
        expected.retain(|(path, _)| path != edited);
        expected.push((edited.clone(), theirs.as_bytes().to_vec()));
        expected.sort();

        let undone = setup.iskillo.undo(setup.iskillo.activity().unwrap()[0].id);

        assert!(undone.is_ok(), "stopped before write {stop}: {undone:?}");
        assert_eq!(files(&setup), expected, "stopped before write {stop}");
    }
    assert!(
        checked >= 1,
        "stopped before a settings file it hadn't written"
    );
}
