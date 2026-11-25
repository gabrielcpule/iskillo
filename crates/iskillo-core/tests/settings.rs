//! iskillo's own settings: kept in iskillo's data folder (ADR 0004: extras
//! only, never anything a Harness needs), read back on every open, and never
//! fatal: a file that can't be read falls back to the defaults and says why.

use iskillo_core::{Environment, Harness, Iskillo, Settings, SettingsError};
use iskillo_testkit::FakeHome;
use std::path::{Path, PathBuf};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

/// Every path under `dir` with its size, links not followed.
fn every_path(dir: &Path) -> Vec<(PathBuf, u64)> {
    let mut out = Vec::new();
    let mut todo = vec![dir.to_path_buf()];
    while let Some(next) = todo.pop() {
        for entry in std::fs::read_dir(&next).unwrap() {
            let path = entry.unwrap().path();
            let meta = std::fs::symlink_metadata(&path).unwrap();
            if meta.is_dir() {
                todo.push(path.clone());
            }
            out.push((path, meta.len()));
        }
    }
    out.sort();
    out
}

fn write_settings_file(iskillo: &Iskillo, text: &str) -> PathBuf {
    std::fs::create_dir_all(iskillo.data_folder()).unwrap();
    let file = iskillo.data_folder().join("settings.json");
    std::fs::write(&file, text).unwrap();
    file
}

#[test]
fn with_no_settings_file_the_defaults_apply_and_nothing_is_reported() {
    let home = FakeHome::empty();

    let loaded = open(&home).settings();

    assert_eq!(
        loaded.settings,
        Settings {
            explain_harness: None,
            check_for_updates: true,
        }
    );
    assert_eq!(loaded.problem, None);
    assert!(
        !open(&home).data_folder().exists(),
        "reading settings creates nothing"
    );
}

#[test]
fn saved_settings_are_there_after_reopening() {
    let home = FakeHome::empty();
    let chosen = Settings {
        explain_harness: Some(Harness::Codex),
        check_for_updates: false,
    };

    open(&home).save_settings(&chosen).expect("saves");
    let loaded = open(&home).settings();

    assert_eq!(loaded.settings, chosen);
    assert_eq!(loaded.problem, None);
}

#[test]
fn a_settings_file_that_isnt_json_falls_back_to_the_defaults_and_says_why() {
    let home = FakeHome::empty();
    let iskillo = open(&home);
    let file = write_settings_file(&iskillo, "{ \"checkForUpdates\": fals");

    let loaded = iskillo.settings();

    assert_eq!(loaded.settings, Settings::default());
    let problem = loaded.problem.expect("the problem is reported");
    assert_eq!(problem.file, file);
    assert!(!problem.reason.is_empty());
    assert_eq!(
        std::fs::read_to_string(&file).unwrap(),
        "{ \"checkForUpdates\": fals",
        "the unreadable file is left as it was until the user saves"
    );
}

#[test]
fn a_settings_file_with_a_wrong_kind_of_value_falls_back_to_the_defaults() {
    let home = FakeHome::empty();
    let iskillo = open(&home);
    write_settings_file(&iskillo, r#"{ "checkForUpdates": "sometimes" }"#);

    let loaded = iskillo.settings();

    assert_eq!(loaded.settings, Settings::default());
    assert!(loaded.problem.is_some());
}

#[test]
fn a_saved_choice_of_an_ai_tool_explain_this_cant_use_falls_back_to_automatic() {
    let home = FakeHome::empty();
    let iskillo = open(&home);
    write_settings_file(
        &iskillo,
        r#"{ "explainHarness": "opencode", "checkForUpdates": false }"#,
    );

    let loaded = iskillo.settings();

    assert_eq!(
        loaded.settings,
        Settings {
            explain_harness: None,
            check_for_updates: false,
        },
        "the rest of the file still counts"
    );
    assert!(
        loaded
            .problem
            .expect("reported")
            .reason
            .contains("OpenCode")
    );
}

#[test]
fn a_settings_file_missing_a_setting_uses_its_default() {
    let home = FakeHome::empty();
    let iskillo = open(&home);
    write_settings_file(&iskillo, r#"{ "explainHarness": "claude" }"#);

    let loaded = iskillo.settings();

    assert_eq!(
        loaded.settings,
        Settings {
            explain_harness: Some(Harness::ClaudeCode),
            check_for_updates: true,
        }
    );
    assert_eq!(loaded.problem, None);
}

#[test]
fn saving_over_an_unreadable_file_replaces_it_and_clears_the_problem() {
    let home = FakeHome::empty();
    let iskillo = open(&home);
    write_settings_file(&iskillo, "not json");

    iskillo.save_settings(&Settings::default()).expect("saves");

    assert_eq!(iskillo.settings().problem, None);
}

#[test]
fn choosing_opencode_for_explain_this_is_refused_and_nothing_is_saved() {
    let home = FakeHome::empty();
    let iskillo = open(&home);

    let refused = iskillo.save_settings(&Settings {
        explain_harness: Some(Harness::OpenCode),
        check_for_updates: true,
    });

    assert_eq!(
        refused,
        Err(SettingsError::NotOffered {
            harness: Harness::OpenCode
        })
    );
    assert!(!iskillo.data_folder().exists());
}

#[test]
fn settings_live_in_the_data_folder_the_environment_names_and_nowhere_in_the_home_folder() {
    let home = FakeHome::machine();
    let elsewhere = tempfile::tempdir().unwrap();
    let data_folder = elsewhere.path().join("iskillo");
    let before = every_path(home.path());
    let iskillo = Iskillo::new(Environment {
        data_folder: data_folder.clone(),
        ..Environment::stand_in(home.path())
    })
    .unwrap();

    iskillo
        .save_settings(&Settings {
            explain_harness: Some(Harness::ClaudeCode),
            check_for_updates: false,
        })
        .unwrap();

    let saved: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(data_folder.join("settings.json")).unwrap())
            .unwrap();
    assert_eq!(
        saved,
        serde_json::json!({ "explainHarness": "claude", "checkForUpdates": false })
    );
    assert_eq!(
        every_path(home.path()),
        before,
        "nothing in the home folder changed"
    );
}
