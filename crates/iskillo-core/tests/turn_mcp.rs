//! Turning MCP Servers on and off with each Harness's own off switch
//! (ADR 0002), Everywhere and in a Project, Just me by default (ADR 0006).
//! A definition is never removed; comments, order and whitespace are kept,
//! and Undo puts back the exact bytes.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::mcp::{ManagedBy, McpNotPossible, McpTurnError};
use iskillo_core::{ActivityEntry, Change, Environment, Harness, Iskillo, Plan, Sharing};
use iskillo_testkit::{FakeHome, names};
use std::fs;

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn acme_web(home: &FakeHome) -> Scope {
    Scope::Project(home.join(names::ACME_WEB))
}

fn turn(
    iskillo: &Iskillo,
    server: &str,
    harness: Harness,
    scope: Scope,
    on: bool,
) -> ActivityEntry {
    // In a Project, Codex and OpenCode save only Shared via git, which the
    // user chooses (ADR 0006).
    let planned = match scope {
        Scope::Project(_) if harness != Harness::ClaudeCode => {
            iskillo.plan_mcp_turn_as(server, harness, scope, on, Sharing::SharedViaGit)
        }
        _ => iskillo.plan_mcp_turn(server, harness, scope, on),
    };
    let plan = planned.unwrap_or_else(|e| panic!("planning {server}: {e}"));
    iskillo
        .apply(&plan)
        .unwrap_or_else(|e| panic!("applying {server}: {e}"))
}

fn state(iskillo: &Iskillo, server: &str, harness: Harness, scope: Scope) -> State {
    iskillo
        .inventory(scope)
        .all_mcp_servers()
        .filter(|s| s.name == server)
        .find_map(|s| s.entry(harness))
        .unwrap_or_else(|| panic!("no {harness} entry for {server}"))
        .state
}

const CODEX: &str = ".codex/config.toml";
const OPENCODE: &str = ".config/opencode/opencode.jsonc";
const CLAUDE_STATE: &str = ".claude.json";

// --- Codex -------------------------------------------------------------------

#[test]
fn codex_turns_a_server_off_with_enabled_false_in_its_own_table() {
    let home = FakeHome::machine();
    let original = read(&home, CODEX);
    let iskillo = open(&home);

    let entry = turn(&iskillo, "weather", Harness::Codex, Scope::Global, false);

    assert_eq!(
        read(&home, CODEX),
        original.replace(
            "args = [\"-y\", \"weather-mcp@1.4.2\"] # pinned on purpose\n",
            "args = [\"-y\", \"weather-mcp@1.4.2\"] # pinned on purpose\nenabled = false\n",
        )
    );
    assert_eq!(
        state(&iskillo, "weather", Harness::Codex, Scope::Global),
        State::Off
    );
    assert_eq!(
        entry.steps[0].change,
        Change::TurnOff {
            item: "weather".to_owned()
        }
    );
    assert_eq!(entry.steps[0].sharing, None);
}

#[test]
fn codex_off_then_on_leaves_config_toml_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, CODEX);
    let iskillo = open(&home);

    turn(&iskillo, "weather", Harness::Codex, Scope::Global, false);
    turn(&iskillo, "weather", Harness::Codex, Scope::Global, true);

    assert_eq!(read(&home, CODEX), original);
}

#[test]
fn codex_turning_on_removes_the_switch_and_undo_puts_back_the_exact_bytes() {
    let home = FakeHome::machine();
    let original = read(&home, CODEX);
    let iskillo = open(&home);

    let entry = turn(&iskillo, "docs-search", Harness::Codex, Scope::Global, true);
    assert!(!read(&home, CODEX).contains("off until I get a token"));
    assert!(read(&home, CODEX).contains("bearer_token_env_var = \"DOCS_SEARCH_TOKEN\""));
    assert_eq!(
        state(&iskillo, "docs-search", Harness::Codex, Scope::Global),
        State::On
    );

    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&home, CODEX), original);
}

#[test]
fn codex_in_a_trusted_project_writes_the_switch_in_the_projects_shared_settings() {
    let home = FakeHome::machine();
    let user = read(&home, CODEX);
    let rel = "code/acme-web/.codex/config.toml";
    let original = read(&home, rel);
    let iskillo = open(&home);

    let entry = turn(&iskillo, "weather", Harness::Codex, acme_web(&home), false);

    assert_eq!(
        read(&home, rel),
        format!("{original}\n[mcp_servers.weather]\nenabled = false\n")
    );
    assert_eq!(read(&home, CODEX), user, "the user's own settings stay");
    assert_eq!(entry.steps[0].sharing, Some(Sharing::SharedViaGit));
    assert_eq!(
        state(&iskillo, "weather", Harness::Codex, acme_web(&home)),
        State::Off
    );
    assert_eq!(
        state(&iskillo, "weather", Harness::Codex, Scope::Global),
        State::On
    );

    let off = read(&home, rel);
    let on = turn(&iskillo, "weather", Harness::Codex, acme_web(&home), true);
    assert_eq!(read(&home, rel), original);
    iskillo.undo(on.id).expect("undoes");
    assert_eq!(read(&home, rel), off);
}

#[test]
fn codex_has_no_just_me_project_setting() {
    let home = FakeHome::machine();
    let refused = open(&home)
        .plan_mcp_turn_as(
            "weather",
            Harness::Codex,
            acme_web(&home),
            false,
            Sharing::JustMe,
        )
        .unwrap_err();
    assert!(
        matches!(refused, McpTurnError::SharingNotPossible { .. }),
        "{refused:?}"
    );
}

// --- OpenCode ------------------------------------------------------------------

#[test]
fn opencode_turns_a_server_off_with_disabled_true_in_its_entry() {
    let home = FakeHome::machine();
    let original = read(&home, OPENCODE);
    let iskillo = open(&home);

    turn(&iskillo, "weather", Harness::OpenCode, Scope::Global, false);

    let text = read(&home, OPENCODE);
    assert!(text.contains("\"environment\": { \"WEATHER_API_KEY\": \"wx-fixture-secret-0001\" },\n        \"disabled\": true"), "{text}");
    assert!(text.contains("// OpenCode settings."), "comments stay");
    assert_eq!(
        state(&iskillo, "weather", Harness::OpenCode, Scope::Global),
        State::Off
    );

    turn(&iskillo, "weather", Harness::OpenCode, Scope::Global, true);
    assert_eq!(read(&home, OPENCODE), original);
}

#[test]
fn opencode_turning_a_server_on_and_undoing_it_restores_the_exact_bytes() {
    let home = FakeHome::machine();
    let original = read(&home, OPENCODE);
    let iskillo = open(&home);

    let entry = turn(
        &iskillo,
        "docs-search",
        Harness::OpenCode,
        Scope::Global,
        true,
    );
    assert!(!read(&home, OPENCODE).contains("\"disabled\""));
    assert_eq!(
        state(&iskillo, "docs-search", Harness::OpenCode, Scope::Global),
        State::On
    );

    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&home, OPENCODE), original);
}

#[test]
fn opencode_switches_a_server_in_the_older_shape_with_enabled() {
    let home = FakeHome::empty();
    let original = "{\n  // mine\n  \"mcp\": {\n    \"maps\": { \"type\": \"remote\", \"url\": \"https://maps.example/mcp\", \"enabled\": true },\n  },\n}\n";
    home.write(".config/opencode/opencode.json", original);
    let iskillo = open(&home);

    turn(&iskillo, "maps", Harness::OpenCode, Scope::Global, false);
    assert_eq!(
        read(&home, ".config/opencode/opencode.json"),
        original.replace("\"enabled\": true", "\"enabled\": false")
    );
    turn(&iskillo, "maps", Harness::OpenCode, Scope::Global, true);
    assert_eq!(read(&home, ".config/opencode/opencode.json"), original);
}

#[test]
fn opencode_switches_a_projects_own_server_in_its_shared_file() {
    let home = FakeHome::machine();
    let notes = Scope::Project(home.join(names::NOTES_CLI));
    let rel = "code/notes-cli/opencode.jsonc";
    let original = read(&home, rel);
    let iskillo = open(&home);

    let entry = turn(
        &iskillo,
        "notes-db",
        Harness::OpenCode,
        notes.clone(),
        false,
    );

    assert!(read(&home, rel).contains("\"disabled\": true"));
    assert_eq!(entry.steps[0].sharing, Some(Sharing::SharedViaGit));
    assert_eq!(
        state(&iskillo, "notes-db", Harness::OpenCode, notes.clone()),
        State::Off
    );
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&home, rel), original);
}

#[test]
fn opencode_does_not_copy_a_global_server_into_a_project() {
    let home = FakeHome::machine();
    let notes = Scope::Project(home.join(names::NOTES_CLI));

    let refused = open(&home)
        .plan_mcp_turn("weather", Harness::OpenCode, notes, false)
        .unwrap_err();
    assert_eq!(
        refused,
        McpTurnError::NotPossible {
            server: "weather".to_owned(),
            harness: Harness::OpenCode,
            reason: McpNotPossible::OpenCodeWouldCopyTheServer,
        }
    );
}

// --- Claude Code -----------------------------------------------------------------

#[test]
fn claude_code_has_no_switch_everywhere() {
    let home = FakeHome::machine();
    let refused = open(&home)
        .plan_mcp_turn("weather", Harness::ClaudeCode, Scope::Global, false)
        .unwrap_err();
    assert_eq!(
        refused,
        McpTurnError::NotPossible {
            server: "weather".to_owned(),
            harness: Harness::ClaudeCode,
            reason: McpNotPossible::ClaudeCodeTurnsOffPerProject,
        }
    );
}

#[test]
fn claude_code_turns_a_server_off_in_a_project_just_for_you() {
    let home = FakeHome::machine();
    let original = read(&home, CLAUDE_STATE);
    let iskillo = open(&home);

    let entry = turn(
        &iskillo,
        "weather",
        Harness::ClaudeCode,
        acme_web(&home),
        false,
    );

    assert_eq!(
        read(&home, CLAUDE_STATE),
        original.replace(
            "\"disabledMcpServers\": [\"docs-search\"]",
            "\"disabledMcpServers\": [\"docs-search\", \"weather\"]"
        )
    );
    assert_eq!(entry.steps[0].sharing, Some(Sharing::JustMe));
    assert_eq!(
        state(&iskillo, "weather", Harness::ClaudeCode, acme_web(&home)),
        State::Off
    );
    // Other projects keep it.
    assert_eq!(
        state(
            &iskillo,
            "weather",
            Harness::ClaudeCode,
            Scope::Project(home.join(names::NOTES_CLI))
        ),
        State::On
    );

    turn(
        &iskillo,
        "weather",
        Harness::ClaudeCode,
        acme_web(&home),
        true,
    );
    assert_eq!(read(&home, CLAUDE_STATE), original);
}

#[test]
fn claude_code_drops_the_list_when_the_last_server_is_turned_back_on() {
    let home = FakeHome::machine();
    let original = read(&home, CLAUDE_STATE);
    let iskillo = open(&home);

    let entry = turn(
        &iskillo,
        "docs-search",
        Harness::ClaudeCode,
        acme_web(&home),
        true,
    );

    assert_eq!(
        read(&home, CLAUDE_STATE),
        original.replace("      \"disabledMcpServers\": [\"docs-search\"],\n", "")
    );
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&home, CLAUDE_STATE), original);
}

#[test]
fn claude_code_files_a_project_it_has_never_seen_under_its_folder() {
    let home = FakeHome::machine();
    home.write("code/scratch/README.md", "# scratch\n");
    let scratch = Scope::Project(home.join("code/scratch"));
    let original = read(&home, CLAUDE_STATE);
    let iskillo = open(&home);

    let entry = turn(
        &iskillo,
        "weather",
        Harness::ClaudeCode,
        scratch.clone(),
        false,
    );

    let written: serde_json::Value = serde_json::from_str(&read(&home, CLAUDE_STATE)).unwrap();
    // Keyed by the folder (with `/` on Windows, as Claude Code writes it).
    let key = home
        .join("code/scratch")
        .display()
        .to_string()
        .replace('\\', "/");
    assert_eq!(
        written["projects"][&key]["disabledMcpServers"],
        serde_json::json!(["weather"])
    );
    assert_eq!(
        state(&iskillo, "weather", Harness::ClaudeCode, scratch),
        State::Off
    );
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&home, CLAUDE_STATE), original);
}

#[test]
fn a_project_mcp_json_server_is_turned_off_just_for_you_by_default() {
    let home = FakeHome::machine();
    let local = "code/acme-web/.claude/settings.local.json";
    let shared = "code/acme-web/.claude/settings.json";
    let local_before = read(&home, local);
    let shared_before = read(&home, shared);
    let iskillo = open(&home);

    let entry = turn(
        &iskillo,
        "acme-search",
        Harness::ClaudeCode,
        acme_web(&home),
        false,
    );

    assert_eq!(
        read(&home, local),
        "{\n  \"skillOverrides\": {\n    \"release-notes\": \"off\"\n  },\n  \"disabledMcpjsonServers\": [\"acme-search\"]\n}\n"
    );
    assert_eq!(read(&home, shared), shared_before);
    assert!(read(&home, "code/acme-web/.mcp.json").contains("acme-search"));
    assert_eq!(entry.steps.len(), 1);
    assert_eq!(entry.steps[0].sharing, Some(Sharing::JustMe));
    assert_eq!(
        state(
            &iskillo,
            "acme-search",
            Harness::ClaudeCode,
            acme_web(&home)
        ),
        State::Off
    );

    turn(
        &iskillo,
        "acme-search",
        Harness::ClaudeCode,
        acme_web(&home),
        true,
    );
    assert_eq!(read(&home, local), local_before);
}

#[test]
fn a_project_mcp_json_server_turned_off_shared_via_git_needs_shared_to_turn_back_on() {
    let home = FakeHome::machine();
    let shared = "code/acme-web/.claude/settings.json";
    let shared_before = read(&home, shared);
    let iskillo = open(&home);
    let plan = iskillo
        .plan_mcp_turn_as(
            "acme-search",
            Harness::ClaudeCode,
            acme_web(&home),
            false,
            Sharing::SharedViaGit,
        )
        .unwrap();
    iskillo.apply(&plan).unwrap();
    assert!(read(&home, shared).contains("\"disabledMcpjsonServers\": [\"acme-search\"]"));

    let refused = iskillo
        .plan_mcp_turn("acme-search", Harness::ClaudeCode, acme_web(&home), true)
        .unwrap_err();
    assert!(
        matches!(refused, McpTurnError::OffInSharedSettings { .. }),
        "{refused:?}"
    );

    let plan = iskillo
        .plan_mcp_turn_as(
            "acme-search",
            Harness::ClaudeCode,
            acme_web(&home),
            true,
            Sharing::SharedViaGit,
        )
        .unwrap();
    iskillo.apply(&plan).unwrap();
    assert_eq!(read(&home, shared), shared_before);
}

#[test]
fn a_change_to_claude_json_elsewhere_while_planning_is_kept() {
    // Claude Code rewrites `~/.claude.json` all the time.
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan_it = |iskillo: &Iskillo| {
        iskillo.plan_mcp_turn("weather", Harness::ClaudeCode, acme_web(&home), false)
    };
    let plan: Plan = plan_it(&iskillo).unwrap();
    let path = home.join(CLAUDE_STATE);
    let edited = fs::read_to_string(&path)
        .unwrap()
        .replace("\"numStartups\": 42", "\"numStartups\": 43");
    fs::write(&path, &edited).unwrap();

    iskillo
        .apply_replanning(&plan, plan_it)
        .expect("plans again and applies");

    let text = read(&home, CLAUDE_STATE);
    assert!(text.contains("\"numStartups\": 43"));
    assert!(text.contains("[\"docs-search\", \"weather\"]"));
}

#[test]
fn every_mcp_config_file_is_watched_for_outside_edits() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let everywhere: Vec<_> = iskillo
        .watched_paths()
        .into_iter()
        .map(|w| w.path.path)
        .collect();
    for rel in [CLAUDE_STATE, CODEX, OPENCODE] {
        assert!(
            everywhere.contains(&home.join(rel)),
            "{rel} in {everywhere:?}"
        );
    }
    let in_project: Vec<_> = iskillo
        .watched_paths_in(&home.join(names::ACME_WEB))
        .into_iter()
        .map(|w| w.path.path)
        .collect();
    for rel in [
        "code/acme-web/.mcp.json",
        "code/acme-web/.codex/config.toml",
        "code/acme-web/opencode.json",
    ] {
        assert!(
            in_project.contains(&home.join(rel)),
            "{rel} in {in_project:?}"
        );
    }
}

// --- Refusals ------------------------------------------------------------------

#[test]
fn servers_managed_elsewhere_are_never_switched() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let plugin = iskillo
        .plan_mcp_turn("pdf", Harness::ClaudeCode, acme_web(&home), true)
        .unwrap_err();
    assert!(
        matches!(&plugin, McpTurnError::ManagedElsewhere { by: ManagedBy::Plugin { plugin }, .. } if plugin == "pdf-kit"),
        "{plugin:?}"
    );
    let connector = iskillo
        .plan_mcp_turn(
            "claude.ai Calendar",
            Harness::ClaudeCode,
            acme_web(&home),
            false,
        )
        .unwrap_err();
    assert!(
        matches!(
            connector,
            McpTurnError::ManagedElsewhere {
                by: ManagedBy::ClaudeAiAccount,
                ..
            }
        ),
        "{connector:?}"
    );
}

#[test]
fn a_server_already_in_that_state_or_unknown_is_refused() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    assert!(matches!(
        iskillo.plan_mcp_turn("weather", Harness::Codex, Scope::Global, true),
        Err(McpTurnError::AlreadyThere { on: true, .. })
    ));
    assert_eq!(
        iskillo.plan_mcp_turn("nope", Harness::Codex, Scope::Global, false),
        Err(McpTurnError::NotFound("nope".to_owned()))
    );
    assert!(matches!(
        iskillo.plan_mcp_turn("acme-db", Harness::Codex, acme_web(&home), false),
        Err(McpTurnError::NotSeenBy { .. })
    ));
}

#[test]
fn a_turn_is_listed_in_activity_with_its_file() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    turn(&iskillo, "weather", Harness::Codex, Scope::Global, false);

    let activity = iskillo.activity().unwrap();
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].steps[0].harness, Some(Harness::Codex));
    assert_eq!(activity[0].files[0].file.path, home.join(CODEX));
}
