//! The Uninstall dialog's UI tests answer `plan_uninstall` with
//! `app/ui/tests/fixtures/uninstall-plans.json`: what the core returns for
//! the testkit's machine fixture (`FakeHome::machine`), by item id, with the
//! temporary home shown as `/home/sam` and `/` separators, and each link's
//! target as the folder it leads to (a Unix link holds a relative path, a
//! Windows junction an absolute one). Each file's text
//! before and after (which holds the home's real path inside settings) is
//! left out: the dialog never shows it, and the app gets the core's own plan
//! back. This test keeps the rest honest.
//!
//! After changing Uninstall's plan, regenerate it with
//! `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_uninstall_fixtures`.

use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::FakeHome;
use serde_json::{Map, Value};
use std::path::{Component, Path, PathBuf};

const SAM: &str = "/home/sam";

/// The library skills the dialog's tests open.
const ITEMS: [&str; 2] = [
    "npx-skills:acme-labs/agent-skills/release-notes",
    "npx-skills:acme-labs/agent-skills/sql-formatter",
];

/// `value` with every path inside `homes` rewritten under `/home/sam`, with
/// `/` separators, so the fixture reads the same on every OS.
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

/// The folder a link at `at` holding `target` leads to: a relative target is
/// taken from the link's own folder, `..` resolved without touching the disk.
fn led_to(at: &str, target: &str) -> String {
    let target = Path::new(target);
    if target.is_absolute() {
        return target.display().to_string();
    }
    let mut out = PathBuf::new();
    for component in Path::new(at).parent().unwrap().join(target).components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out.display().to_string()
}

fn fixture() -> Value {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let homes = [
        home.path().display().to_string(),
        dunce::canonicalize(home.path())
            .unwrap()
            .display()
            .to_string(),
    ];
    let mut plans = Map::new();
    for id in ITEMS {
        let plan = iskillo.plan_uninstall(id).expect("plans");
        let mut value = serde_json::to_value(plan).unwrap();
        for file in value["plan"]["files"].as_array_mut().unwrap() {
            file["before"] = Value::Null;
            file["after"] = Value::Null;
            file["edits"] = Value::Array(Vec::new());
        }
        for folder in value["plan"]["folders"].as_array_mut().unwrap() {
            let led = match (folder["at"]["path"].as_str(), folder["target"].as_str()) {
                (Some(at), Some(target)) => led_to(at, target),
                _ => continue,
            };
            folder["target"] = Value::from(led);
        }
        plans.insert(id.to_owned(), portable(value, &homes));
    }
    Value::Object(plans)
}

#[test]
fn the_uninstall_plans_fixture_matches_the_core() {
    let actual = fixture();
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures/uninstall-plans.json");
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
        "{} is out of date; regenerate it with UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_uninstall_fixtures",
        path.display()
    );
}
