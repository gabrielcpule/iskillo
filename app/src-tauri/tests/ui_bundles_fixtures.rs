//! The Bundles tab's UI tests answer `list_bundles` with
//! `app/ui/tests/fixtures/bundles-everywhere.json`: what the command returns
//! for the testkit's machine fixture with the four known tools and the two
//! guessed ones installed (`iskillo_testkit::bundles::with_bundles`), with
//! the temporary home shown as `/home/sam` and `/` separators. This test
//! keeps it honest.
//!
//! After changing Bundles, regenerate it with
//! `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_bundles_fixtures`.

use iskillo_app_lib::bundles::bundles_in;
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::bundles as fixture;
use serde_json::Value;
use std::path::PathBuf;

const SAM: &str = "/home/sam";

/// `value` with every path inside one of `homes` rewritten under
/// `/home/sam`, with `/` separators, so the fixture reads the same on every
/// OS.
fn portable(value: Value, homes: &[String]) -> Value {
    match value {
        Value::String(s) => {
            if let Some(rest) = homes.iter().find_map(|home| s.strip_prefix(home.as_str())) {
                Value::from(format!("{SAM}{}", rest.replace('\\', "/")))
            } else if s.starts_with('~') {
                Value::from(s.replace('\\', "/"))
            } else {
                Value::String(s)
            }
        }
        Value::Array(items) => {
            Value::Array(items.into_iter().map(|v| portable(v, homes)).collect())
        }
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, portable(v, homes)))
                .collect(),
        ),
        other => other,
    }
}

fn everywhere() -> Value {
    let home = fixture::with_bundles();
    let iskillo = Iskillo::new(Environment {
        program_folders: vec![home.join(fixture::PATH_FOLDER)],
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let bundles = serde_json::to_value(bundles_in(&iskillo, None)).unwrap();
    let mut homes = vec![home.path().display().to_string()];
    if let Ok(real) = dunce::canonicalize(home.path()) {
        homes.insert(0, real.display().to_string());
    }
    portable(bundles, &homes)
}

#[test]
fn the_bundles_everywhere_fixture_matches_the_command() {
    let actual = everywhere();
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ui/tests/fixtures/bundles-everywhere.json");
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
        "{} is out of date; regenerate it with UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_bundles_fixtures",
        path.display()
    );
}
