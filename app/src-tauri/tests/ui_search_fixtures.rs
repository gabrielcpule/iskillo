//! Search and add's UI tests answer `search` with a fixture file,
//! `app/ui/tests/fixtures/search-pdf.json`: what the core returns for the
//! testkit's canned catalog answers (`iskillo_testkit::catalogs`) on an
//! empty home. This test keeps it honest.
//!
//! After changing search, regenerate it with
//! `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_search_fixtures`.

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::{FakeHome, catalogs};
use serde_json::Value;
use std::path::PathBuf;

fn results() -> Value {
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(catalogs::answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    serde_json::to_value(iskillo.search(catalogs::QUERY)).unwrap()
}

#[test]
fn the_search_fixture_matches_the_core() {
    let actual = results();
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures/search-pdf.json");
    if std::env::var_os("UPDATE_UI_FIXTURES").is_some() {
        let text = serde_json::to_string_pretty(&actual).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let saved: Value = serde_json::from_str(&text).expect("valid JSON");
    assert!(
        saved == actual,
        "{} is out of date; regenerate it with UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_search_fixtures",
        path.display()
    );
}
