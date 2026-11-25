//! The safe-write pipeline, Activity and Undo: every change is backed up in
//! iskillo's data folder, written atomically, refused if the file changed
//! since it was planned, and logged with its own Undo that restores the exact
//! bytes of only that change.

use iskillo_core::inventory::Scope;
use iskillo_core::{ActivityEntry, Change, Environment, Harness, Iskillo, WriteError, stand_in};
use iskillo_testkit::FakeHome;
use std::fs;

const SETTINGS: &str = ".claude/settings.json";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn turn(iskillo: &Iskillo, skill: &str, on: bool) -> ActivityEntry {
    let plan = iskillo
        .plan_turn(skill, Harness::ClaudeCode, Scope::Global, on)
        .unwrap_or_else(|e| panic!("planning {skill}: {e}"));
    iskillo
        .apply(&plan)
        .unwrap_or_else(|e| panic!("applying {skill}: {e}"))
}

#[test]
fn a_change_is_backed_up_before_and_after_in_iskillos_data_folder() {
    let home = FakeHome::machine();
    let original = read(&home, SETTINGS);
    let iskillo = open(&home);

    let entry = turn(&iskillo, "csv-wrangler", false);

    assert!(
        iskillo.data_dir().starts_with(home.path()),
        "stand-in data stays in the fake home"
    );
    let file = &entry.files[0];
    let backup = iskillo
        .data_dir()
        .join(file.backup.as_deref().expect("a backup"));
    let written = iskillo
        .data_dir()
        .join(file.written.as_deref().expect("a copy"));
    assert_eq!(fs::read_to_string(backup).unwrap(), original);
    assert_eq!(fs::read_to_string(written).unwrap(), read(&home, SETTINGS));
}

#[test]
fn a_write_leaves_no_temporary_file_behind() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    turn(&iskillo, "csv-wrangler", false);

    let names: Vec<String> = fs::read_dir(home.join(".claude"))
        .unwrap()
        .map(|e| e.unwrap().file_name().to_string_lossy().into_owned())
        .collect();
    assert!(
        names.iter().all(|n| !n.ends_with(".tmp")),
        "left behind: {names:?}"
    );
}

#[cfg(unix)]
#[test]
fn a_write_keeps_the_files_permissions() {
    use std::os::unix::fs::PermissionsExt;
    let home = FakeHome::machine();
    fs::set_permissions(home.join(SETTINGS), fs::Permissions::from_mode(0o600)).unwrap();
    let iskillo = open(&home);

    turn(&iskillo, "csv-wrangler", false);

    let mode = fs::metadata(home.join(SETTINGS))
        .unwrap()
        .permissions()
        .mode();
    assert_eq!(mode & 0o777, 0o600);
}

#[test]
fn applying_a_plan_after_the_file_changed_writes_nothing() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");
    let edited = read(&home, SETTINGS).replace("\"opus\"", "\"sonnet\"");
    home.write(SETTINGS, &edited);

    let error = iskillo.apply(&plan).expect_err("refused");

    assert_eq!(
        error,
        WriteError::ChangedSincePlanned {
            file: plan.files[0].file.shown.clone()
        }
    );
    assert_eq!(read(&home, SETTINGS), edited);
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn each_change_is_one_activity_entry_that_survives_reopening() {
    let home = FakeHome::machine();
    {
        let iskillo = open(&home);
        turn(&iskillo, "csv-wrangler", false);
        turn(&iskillo, "legacy-deploy", true);
    }

    let activity = open(&home).activity().expect("reads");

    assert_eq!(activity.len(), 2);
    let (newest, oldest) = (&activity[0], &activity[1]);
    assert_eq!(oldest.id, 1);
    assert_eq!(
        oldest.summary,
        "Turn off csv-wrangler in Claude Code everywhere."
    );
    assert_eq!(oldest.at, stand_in::NOW);
    assert_eq!(oldest.undone_at, None);
    assert_eq!(
        oldest.steps[0].change,
        Change::TurnOff {
            item: "csv-wrangler".to_owned()
        }
    );
    assert_eq!(oldest.files.len(), 1);
    assert_eq!(oldest.files[0].file.path, home.join(SETTINGS));
    assert_eq!(newest.id, 2);
    assert_eq!(
        newest.steps[0].change,
        Change::TurnOn {
            item: "legacy-deploy".to_owned()
        }
    );
}

#[test]
fn undo_restores_the_exact_bytes_and_marks_the_entry_undone() {
    let home = FakeHome::machine();
    let original = read(&home, SETTINGS);
    let iskillo = open(&home);
    let entry = turn(&iskillo, "legacy-deploy", true);

    let undone = iskillo.undo(entry.id).expect("undoes");

    assert_eq!(read(&home, SETTINGS), original);
    assert_eq!(undone.undone_at.as_deref(), Some(stand_in::NOW));
    // Undone in place: no new entry.
    let activity = iskillo.activity().unwrap();
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].undone_at.as_deref(), Some(stand_in::NOW));
}

#[test]
fn undoing_an_older_change_keeps_the_later_ones() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let first = turn(&iskillo, "csv-wrangler", false);
    turn(&iskillo, "flaky-test-hunter", false);
    turn(&iskillo, "legacy-deploy", true);

    iskillo.undo(first.id).expect("undoes");

    assert_eq!(
        read(&home, SETTINGS),
        r#"{
  "$schema": "https://json.schemastore.org/claude-code-settings.json",
  "model": "opus",
  "permissions": {
    "allow": [
      "Bash(git status)"
    ]
  },
  "skillOverrides": {
    "chart-maker": "off",
    "flaky-test-hunter": "off"
  },
  "enabledPlugins": {
    "commit-helper@acme-tools": true,
    "pdf-kit@acme-tools": false,
    "eng-kit@acme-tools": true
  }
}
"#
    );
    let undone: Vec<u64> = iskillo
        .activity()
        .unwrap()
        .iter()
        .filter(|e| e.undone_at.is_some())
        .map(|e| e.id)
        .collect();
    assert_eq!(undone, [first.id]);
}

#[test]
fn undoing_a_turn_on_puts_the_key_back_where_it_was() {
    let home = FakeHome::machine();
    let original = read(&home, SETTINGS);
    let iskillo = open(&home);
    let first = turn(&iskillo, "legacy-deploy", true);
    let second = turn(&iskillo, "csv-wrangler", false);

    iskillo.undo(first.id).expect("undoes");
    iskillo.undo(second.id).expect("undoes");

    assert_eq!(read(&home, SETTINGS), original);
}

#[test]
fn undo_keeps_a_hand_edit_made_elsewhere_in_the_file() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let entry = turn(&iskillo, "csv-wrangler", false);
    let edited = read(&home, SETTINGS).replace("\"opus\"", "\"sonnet\"");
    home.write(SETTINGS, &edited);

    iskillo.undo(entry.id).expect("undoes");

    let now = read(&home, SETTINGS);
    assert!(now.contains("\"model\": \"sonnet\""), "{now}");
    assert!(!now.contains("csv-wrangler"), "{now}");
}

#[test]
fn undo_is_refused_when_its_own_setting_changed_since() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let entry = turn(&iskillo, "csv-wrangler", false);
    let edited = read(&home, SETTINGS).replace(
        "\"csv-wrangler\": \"off\"",
        "\"csv-wrangler\": \"name-only\"",
    );
    home.write(SETTINGS, &edited);

    let error = iskillo.undo(entry.id).expect_err("refused");

    assert_eq!(
        error,
        WriteError::ChangedSince {
            file: entry.files[0].file.shown.clone()
        }
    );
    assert!(error.to_string().contains("would overwrite a newer change"));
    assert_eq!(read(&home, SETTINGS), edited);
    assert_eq!(iskillo.activity().unwrap()[0].undone_at, None);
}

#[test]
fn undo_is_refused_when_the_file_is_gone() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let entry = turn(&iskillo, "csv-wrangler", false);
    fs::remove_file(home.join(SETTINGS)).unwrap();

    let error = iskillo.undo(entry.id).expect_err("refused");

    assert!(
        matches!(error, WriteError::ChangedSince { .. }),
        "{error:?}"
    );
    assert!(!home.join(SETTINGS).exists());
}

#[test]
fn an_entry_can_be_undone_only_once_and_only_if_it_exists() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let entry = turn(&iskillo, "csv-wrangler", false);
    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(
        iskillo.undo(entry.id).expect_err("refused"),
        WriteError::AlreadyUndone(entry.id)
    );
    assert_eq!(
        iskillo.undo(99).expect_err("refused"),
        WriteError::EntryNotFound(99)
    );
}

#[test]
fn undoing_the_change_that_created_the_settings_file_removes_it_again() {
    let home = FakeHome::empty();
    home.write(
        ".claude/skills/alpha/SKILL.md",
        "---\nname: alpha\ndescription: A.\n---\n",
    );
    let iskillo = open(&home);
    let entry = turn(&iskillo, "alpha", false);
    assert!(entry.files[0].backup.is_none());

    iskillo.undo(entry.id).expect("undoes");

    assert!(!home.join(SETTINGS).exists());
}

#[test]
fn the_undo_plan_says_what_it_will_do_and_writes_nothing() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let entry = turn(&iskillo, "csv-wrangler", false);
    let current = read(&home, SETTINGS);

    let plan = iskillo.plan_undo(entry.id).expect("plans");

    assert_eq!(
        plan.summary,
        "Undo: Turn off csv-wrangler in Claude Code everywhere."
    );
    assert_eq!(
        plan.steps[0].change,
        Change::TurnOn {
            item: "csv-wrangler".to_owned()
        }
    );
    assert_eq!(plan.undoes, Some(entry.id));
    assert_eq!(read(&home, SETTINGS), current);
}
