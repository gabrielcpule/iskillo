//! The UI tests stand in for the Safety Check commands with fixture files in
//! `app/ui/tests/fixtures/`. This test keeps them honest: each must be
//! exactly what the commands return for the testkit's reference repositories.
//!
//! After changing the engine or the commands, regenerate them with
//! `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_fixtures`.

use iskillo_app_lib::checks::Checks;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// What `check_source` returns for `repo`, plus what `read_checked_file`
/// returns for each of its files.
fn fixture_for(repo: &FakeRepo) -> Value {
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let checks = Checks::default();
    let result = checks.run(&iskillo, &repo.link()).expect("checks");
    let mut contents = Map::new();
    for path in &result.files {
        let file = checks.read_file(&result.id, path).expect("reads");
        contents.insert(path.clone(), serde_json::to_value(file).unwrap());
    }
    json!({ "result": result, "contents": contents })
}

fn check_fixture(name: &str, repo: FakeRepo) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ui/tests/fixtures")
        .join(format!("{name}.json"));
    let actual = fixture_for(&repo);
    if std::env::var_os("UPDATE_UI_FIXTURES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = serde_json::to_string_pretty(&actual).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let saved: Value = serde_json::from_str(&text).expect("valid JSON");
    assert!(
        saved == actual,
        "{} is out of date; regenerate it with UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_fixtures",
        path.display()
    );
}

#[test]
fn the_known_risky_fixture_matches_the_commands() {
    check_fixture("known-risky", FakeRepo::known_risky());
}

#[test]
fn the_known_clean_fixture_matches_the_commands() {
    check_fixture("known-clean", FakeRepo::known_clean());
}
