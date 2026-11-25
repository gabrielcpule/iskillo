//! The MCP servers tab's UI tests answer `list_inventory` with fixture files
//! in `app/ui/tests/fixtures/`: what the core returns for the testkit's
//! machine fixture (`FakeHome::machine`), Everywhere and in acme-web, with
//! the temporary home shown as `/home/sam` and `/` separators. This test
//! keeps them honest.
//!
//! After changing the MCP inventory, regenerate them with
//! `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_mcp_fixtures`.

use iskillo_core::{Environment, Iskillo, Scope};
use iskillo_testkit::{FakeHome, names};
use serde_json::{Value, json};
use std::path::PathBuf;

const SAM: &str = "/home/sam";

/// `value` with every path inside `home` rewritten under `/home/sam`, with
/// `/` separators, so the fixture reads the same on every OS.
fn portable(value: Value, home: &str) -> Value {
    match value {
        Value::String(s) => {
            if let Some(rest) = s.strip_prefix(home) {
                Value::from(format!("{SAM}{}", rest.replace('\\', "/")))
            } else if s.starts_with('~') {
                Value::from(s.replace('\\', "/"))
            } else {
                Value::String(s)
            }
        }
        Value::Array(items) => Value::Array(items.into_iter().map(|v| portable(v, home)).collect()),
        Value::Object(map) => Value::Object(
            map.into_iter()
                .map(|(k, v)| (k, portable(v, home)))
                .collect(),
        ),
        other => other,
    }
}

fn fixture(scope: impl Fn(&FakeHome) -> Scope) -> Value {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let inventory = serde_json::to_value(iskillo.inventory(scope(&home))).unwrap();
    let only_mcp = json!({
        "scope": inventory["scope"],
        "harnesses": inventory["harnesses"],
        "skills": [],
        "mcpServers": inventory["mcpServers"],
        "problems": [],
        "seenTwice": [],
    });
    portable(only_mcp, &home.path().display().to_string())
}

fn check(name: &str, actual: Value) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ui/tests/fixtures")
        .join(format!("{name}.json"));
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
        "{} is out of date; regenerate it with UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_mcp_fixtures",
        path.display()
    );
}

#[test]
fn the_mcp_everywhere_fixture_matches_the_core() {
    check("mcp-everywhere", fixture(|_| Scope::Global));
}

#[test]
fn the_mcp_acme_web_fixture_matches_the_core() {
    check(
        "mcp-acme-web",
        fixture(|home| Scope::Project(home.join(names::ACME_WEB))),
    );
}

#[test]
fn no_secret_from_the_machine_fixture_is_in_the_ui_fixtures() {
    for scope in [
        fixture(|_| Scope::Global),
        fixture(|home| Scope::Project(home.join(names::ACME_WEB))),
    ] {
        let text = scope.to_string();
        assert!(!text.contains("fixture-secret"), "{text}");
    }
}
