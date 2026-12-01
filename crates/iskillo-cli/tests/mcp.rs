//! `iskillo list --mcp` and `iskillo off|on <server> --mcp --tool …`, driven
//! in-process over the core's stand-ins against a fake home. Nothing here
//! touches the real home folder, and no MCP Server is ever started.

use iskillo_core::Environment;
use iskillo_testkit::{FakeHome, names};
use std::fs;

fn iskillo(home: &FakeHome, args: &[&str]) -> (i32, String, String) {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = iskillo_cli::run(
        std::iter::once(&"iskillo").chain(args),
        || Ok(Environment::stand_in(home.path())),
        &mut stdout,
        &mut stderr,
    );
    (
        code,
        String::from_utf8(stdout).expect("utf-8"),
        String::from_utf8(stderr).expect("utf-8"),
    )
}

fn ok(home: &FakeHome, args: &[&str]) -> String {
    let (code, stdout, stderr) = iskillo(home, args);
    assert_eq!(code, 0, "{stderr}");
    stdout
}

#[test]
fn list_mcp_shows_each_server_how_it_runs_and_its_state_per_ai_tool() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["list", "--mcp"]);

    assert!(stdout.starts_with("MCP servers, everywhere"), "{stdout}");
    assert!(stdout.contains("weather"), "{stdout}");
    assert!(stdout.contains("runs npx -y weather-mcp@1.4.2"), "{stdout}");
    assert!(
        stdout.contains("talks to https://mcp.docs-search.example/mcp"),
        "{stdout}"
    );
    assert!(stdout.contains("pdf-kit plugin"), "{stdout}");
    assert!(stdout.contains("managed elsewhere"), "{stdout}");
    assert!(
        stdout.contains("Claude Code turns MCP servers off one project at a time"),
        "{stdout}"
    );
    for secret in ["wx-fixture-secret-0001", "docs-fixture-secret-0002"] {
        assert!(!stdout.contains(secret), "{secret} leaked: {stdout}");
    }
}

#[test]
fn list_mcp_json_has_the_groups_and_no_secrets() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["list", "--mcp", "--json"]);

    let json: serde_json::Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(json["mcpServers"][0]["source"]["kind"], "settings");
    assert!(!stdout.contains("wx-fixture-secret-0001"));
}

#[test]
fn off_and_on_with_mcp_switch_a_server_with_the_tools_own_switch() {
    let home = FakeHome::machine();
    let config = home.join(".codex/config.toml");
    let original = fs::read_to_string(&config).unwrap();

    let stdout = ok(&home, &["off", "weather", "--mcp", "--tool", "codex"]);

    assert!(
        stdout.starts_with("Turned off weather in Codex everywhere."),
        "{stdout}"
    );
    assert!(stdout.contains("Restart Codex"), "{stdout}");
    assert!(
        fs::read_to_string(&config)
            .unwrap()
            .contains("# pinned on purpose\nenabled = false")
    );

    ok(&home, &["on", "weather", "--mcp", "--tool", "codex"]);
    assert_eq!(fs::read_to_string(&config).unwrap(), original);
}

#[test]
fn off_with_mcp_in_a_project_is_just_me_for_claude_code() {
    let home = FakeHome::machine();
    let project = home.join(names::ACME_WEB);

    let stdout = ok(
        &home,
        &[
            "off",
            "weather",
            "--mcp",
            "--project",
            project.to_str().unwrap(),
        ],
    );

    assert!(stdout.contains("(just me)"), "{stdout}");
    assert!(
        fs::read_to_string(home.join(".claude.json"))
            .unwrap()
            .contains("[\"docs-search\", \"weather\"]")
    );
}

#[test]
fn a_refused_mcp_change_says_why_and_changes_nothing() {
    let home = FakeHome::machine();
    let before = fs::read_to_string(home.join(".claude.json")).unwrap();

    let (code, _, stderr) = iskillo(&home, &["off", "weather", "--mcp"]);

    assert_eq!(code, 1);
    assert!(stderr.contains("one project at a time"), "{stderr}");
    assert_eq!(
        fs::read_to_string(home.join(".claude.json")).unwrap(),
        before
    );
}
