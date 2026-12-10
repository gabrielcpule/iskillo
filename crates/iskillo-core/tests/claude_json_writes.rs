//! Writes to `~/.claude.json` still edit the whole file (#98): the keys
//! `claude_state::read` leaves out survive an MCP switch and an MCP install,
//! and Undo puts the file back byte for byte.

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, Harness, InstallChoices, Iskillo, Scope};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, names};
use serde_json::{Value, json};

fn state(home: &FakeHome) -> Value {
    serde_json::from_str(&std::fs::read_to_string(home.join(".claude.json")).unwrap()).unwrap()
}

fn add_claude_code_own_keys(home: &FakeHome) {
    let mut s = state(home);
    let acme = home.join(names::ACME_WEB).to_string_lossy().into_owned();
    s["tipsHistory"] = json!({ "memory": 12 });
    s["oauthAccount"] = json!({ "emailAddress": "someone@quickship.invalid" });
    s["projects"][&acme]["history"] = json!([{ "display": "fix the login" }]);
    s["projects"][&acme]["lastCost"] = json!(1.25);
    std::fs::write(
        home.join(".claude.json"),
        serde_json::to_string_pretty(&s).unwrap(),
    )
    .unwrap();
}

/// `after` with `strip` removed equals `before` with `strip` removed.
fn same_except(before: &Value, after: &Value, strip: impl Fn(&mut Value)) {
    let (mut b, mut a) = (before.clone(), after.clone());
    strip(&mut b);
    strip(&mut a);
    assert_eq!(b, a, "keys iskillo didn't edit are kept");
}

#[test]
fn an_mcp_switch_in_a_project_keeps_every_other_key_and_undo_is_byte_exact() {
    let home = FakeHome::machine();
    add_claude_code_own_keys(&home);
    let before_text = std::fs::read_to_string(home.join(".claude.json")).unwrap();
    let before = state(&home);
    let acme_path = home.join(names::ACME_WEB);
    let acme = acme_path.to_string_lossy().into_owned();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).unwrap();

    let plan = iskillo
        .plan_mcp_turn(
            "weather",
            Harness::ClaudeCode,
            Scope::Project(acme_path),
            false,
        )
        .expect("plans");
    let entry = iskillo.apply(&plan).expect("applies");

    let after = state(&home);
    assert!(
        after["projects"][&acme]["disabledMcpServers"]
            .as_array()
            .unwrap()
            .contains(&json!("weather"))
    );
    assert_eq!(after["oauthAccount"], before["oauthAccount"]);
    assert_eq!(
        after["projects"][&acme]["history"],
        before["projects"][&acme]["history"]
    );
    same_except(&before, &after, |v| {
        v["projects"][&acme]
            .as_object_mut()
            .unwrap()
            .remove("disabledMcpServers");
    });

    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(
        std::fs::read_to_string(home.join(".claude.json")).unwrap(),
        before_text
    );
}

fn server_repo() -> FakeRepo {
    FakeRepo::new("acme", "weather-mcp")
        .file("README.md", "# Weather\n\nAn MCP server for the weather.\n")
        .file(
            "server.json",
            r#"{
  "$schema": "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json",
  "name": "io.github.acme/forecast",
  "description": "The weather.",
  "version": "1.4.2",
  "packages": [ { "registryType": "npm", "identifier": "@acme/weather-mcp", "version": "1.4.2", "transport": { "type": "stdio" } } ]
}"#,
        )
        .file(
            "package.json",
            r#"{ "name": "@acme/weather-mcp", "version": "1.4.2" }"#,
        )
}

#[test]
fn an_mcp_install_in_a_project_keeps_every_other_key() {
    let repo = server_repo();
    let home = FakeHome::machine();
    add_claude_code_own_keys(&home);
    let before = state(&home);
    let acme_path = home.join(names::ACME_WEB);
    let acme = acme_path.to_string_lossy().into_owned();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..Environment::stand_in(home.path())
    })
    .unwrap();
    let check = iskillo.check_source(&repo.link()).expect("checks");
    let choices = InstallChoices {
        project: Some(acme_path),
        turn_on: true,
        harnesses: Some(vec![iskillo_core::HarnessChoice {
            harness: Harness::ClaudeCode,
            sharing: Some(iskillo_core::Sharing::JustMe),
        }]),
        ..InstallChoices::default()
    };
    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
    iskillo.install(&check.copy, &plan).expect("installs");

    let after = state(&home);
    assert!(
        after["projects"][&acme]["mcpServers"]
            .get("forecast")
            .is_some()
    );
    same_except(&before, &after, |v| {
        v["projects"][&acme]["mcpServers"]
            .as_object_mut()
            .unwrap()
            .remove("forecast");
    });
}
