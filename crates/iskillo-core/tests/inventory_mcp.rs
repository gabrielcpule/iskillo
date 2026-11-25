//! MCP Servers in the inventory: every server each Harness's MCP config
//! defines, Everywhere and in a Project, with how it runs in plain words,
//! its on/off state per Harness, and the ones iskillo shows but doesn't
//! manage (Plugins, claude.ai connectors, the organization) as Managed
//! elsewhere. Secret values never leave the core.

use iskillo_core::Harness;
use iskillo_core::Sharing;
use iskillo_core::inventory::{Scope, State};
use iskillo_core::mcp::{
    ManagedBy, McpNotPossible, McpProjectSetting, McpProjectSwitch, McpSource, Protocol, Transport,
};
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::{FakeHome, names};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn project(home: &FakeHome, rel: &str) -> Scope {
    Scope::Project(home.join(rel))
}

#[test]
fn a_server_defined_in_every_harness_is_one_row_with_how_each_runs_it() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(Scope::Global);

    let settings = inventory
        .mcp_servers
        .iter()
        .find(|group| group.source == McpSource::Settings)
        .expect("a group for the servers in each AI tool's own settings");
    let weather = settings
        .items
        .iter()
        .find(|server| server.name == "weather")
        .expect("weather");
    let command = Transport::Command {
        command: "npx".to_owned(),
        args: vec!["-y".to_owned(), "weather-mcp@1.4.2".to_owned()],
        env: vec!["WEATHER_API_KEY".to_owned()],
    };
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        let entry = weather
            .entry(harness)
            .unwrap_or_else(|| panic!("weather in {harness}"));
        assert_eq!(entry.state, State::On, "{harness}");
        assert_eq!(entry.transport, command, "{harness}");
        assert_eq!(entry.managed_by, None, "{harness}");
    }
    assert_eq!(
        weather
            .entry(Harness::Codex)
            .unwrap()
            .defined_in
            .as_ref()
            .unwrap()
            .path,
        home.join(".codex/config.toml")
    );
    assert_eq!(
        weather
            .entry(Harness::OpenCode)
            .unwrap()
            .defined_in
            .as_ref()
            .unwrap()
            .path,
        home.join(".config/opencode/opencode.jsonc")
    );
    assert_eq!(
        weather
            .entry(Harness::ClaudeCode)
            .unwrap()
            .defined_in
            .as_ref()
            .unwrap()
            .path,
        home.join(".claude.json")
    );
}

#[test]
fn remote_servers_show_their_address_and_their_off_switch_state() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(Scope::Global);
    let docs = inventory.mcp_server("docs-search").expect("docs-search");

    assert_eq!(
        docs.entry(Harness::ClaudeCode).unwrap().transport,
        Transport::Url {
            url: "https://mcp.docs-search.example/mcp".to_owned(),
            protocol: Protocol::Http,
            headers: vec!["Authorization".to_owned()],
            token_from: None,
        }
    );
    // `enabled = false` in Codex; `"disabled": true` in OpenCode.
    let codex = docs.entry(Harness::Codex).unwrap();
    assert_eq!(codex.state, State::Off);
    assert_eq!(
        codex.transport,
        Transport::Url {
            url: "https://mcp.docs-search.example/mcp".to_owned(),
            protocol: Protocol::Http,
            headers: Vec::new(),
            token_from: Some("DOCS_SEARCH_TOKEN".to_owned()),
        }
    );
    assert_eq!(docs.entry(Harness::OpenCode).unwrap().state, State::Off);
    // Claude Code has no off switch everywhere: only one per project.
    assert_eq!(docs.entry(Harness::ClaudeCode).unwrap().state, State::On);
}

#[test]
fn claude_code_servers_everywhere_say_why_they_have_no_switch_there() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(Scope::Global);
    let weather = inventory.mcp_server("weather").unwrap();

    assert_eq!(
        weather.entry(Harness::ClaudeCode).unwrap().not_possible,
        Some(McpNotPossible::ClaudeCodeTurnsOffPerProject)
    );
    assert_eq!(weather.entry(Harness::Codex).unwrap().not_possible, None);
    assert_eq!(weather.entry(Harness::OpenCode).unwrap().not_possible, None);
}

#[test]
fn secret_values_never_appear_in_the_inventory() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    for scope in [Scope::Global, project(&home, names::ACME_WEB)] {
        let json = serde_json::to_string(&iskillo.inventory(scope)).unwrap();
        for secret in [
            "wx-fixture-secret-0001",
            "docs-fixture-secret-0002",
            "acme-fixture-secret-0003",
        ] {
            assert!(!json.contains(secret), "{secret} leaked");
        }
        // The names of the variables and headers are fine to show.
        assert!(json.contains("WEATHER_API_KEY"));
    }
}

#[test]
fn secrets_in_arguments_and_addresses_are_hidden_too() {
    let home = FakeHome::builder().claude_code().build();
    home.write(
        ".claude.json",
        r#"{
  "mcpServers": {
    "tracker": {
      "command": "tracker-mcp",
      "args": ["--api-key", "trk-123", "--token=tok-456", "--verbose", "--project", "web"]
    },
    "maps": {
      "type": "sse",
      "url": "https://maps.example/sse?api_key=maps-789&region=eu"
    }
  }
}
"#,
    );
    let inventory = open(&home).inventory(Scope::Global);

    let tracker = inventory.mcp_server("tracker").unwrap();
    assert_eq!(
        tracker.entry(Harness::ClaudeCode).unwrap().transport,
        Transport::Command {
            command: "tracker-mcp".to_owned(),
            args: [
                "--api-key",
                "•••",
                "--token=•••",
                "--verbose",
                "--project",
                "web"
            ]
            .map(str::to_owned)
            .to_vec(),
            env: Vec::new(),
        }
    );
    let maps = inventory.mcp_server("maps").unwrap();
    assert_eq!(
        maps.entry(Harness::ClaudeCode).unwrap().transport,
        Transport::Url {
            url: "https://maps.example/sse?api_key=•••&region=•••".to_owned(),
            protocol: Protocol::Sse,
            headers: Vec::new(),
            token_from: None,
        }
    );
}

#[test]
fn plugin_servers_are_managed_elsewhere_by_their_plugin() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(Scope::Global);

    let group = inventory
        .mcp_servers
        .iter()
        .find(|group| {
            group.source
                == McpSource::Plugin {
                    plugin: "pdf-kit".to_owned(),
                    marketplace: "acme-tools".to_owned(),
                }
        })
        .expect("pdf-kit's servers");
    let pdf = &group.items[0];
    assert_eq!(pdf.name, "pdf");
    let entry = pdf.entry(Harness::ClaudeCode).unwrap();
    assert_eq!(
        entry.managed_by,
        Some(ManagedBy::Plugin {
            plugin: "pdf-kit".to_owned()
        })
    );
    // pdf-kit is turned off in `enabledPlugins`, so its server is off too.
    assert_eq!(entry.state, State::Off);
    assert!(pdf.entry(Harness::Codex).is_none());
}

#[test]
fn claude_ai_connectors_are_managed_elsewhere_with_nothing_invented() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(Scope::Global);

    let group = inventory
        .mcp_servers
        .iter()
        .find(|group| group.source == McpSource::ClaudeAi)
        .expect("claude.ai connectors");
    let calendar = &group.items[0];
    assert_eq!(calendar.name, "claude.ai Calendar");
    let entry = calendar.entry(Harness::ClaudeCode).unwrap();
    assert_eq!(entry.managed_by, Some(ManagedBy::ClaudeAiAccount));
    // No local file says how it runs or where it's defined.
    assert_eq!(entry.transport, Transport::Unknown);
    assert_eq!(entry.defined_in, None);
}

#[test]
fn claude_ai_connectors_are_off_when_claude_code_settings_turn_them_all_off() {
    let home = FakeHome::machine();
    home.write(
        ".claude/settings.json",
        "{\n  \"disableClaudeAiConnectors\": true\n}\n",
    );
    let inventory = open(&home).inventory(Scope::Global);

    let calendar = inventory.mcp_server("claude.ai Calendar").unwrap();
    assert_eq!(
        calendar.entry(Harness::ClaudeCode).unwrap().state,
        State::Off
    );
}

#[test]
fn organization_servers_are_managed_elsewhere() {
    let home = FakeHome::machine();
    // Where the stand-in environment keeps Claude Code's system folder.
    home.write(
        "etc/claude-code/managed-mcp.json",
        r#"{ "mcpServers": { "company-wiki": { "type": "http", "url": "https://wiki.corp.example/mcp" } } }"#,
    );
    home.write(
        "etc/claude-code/managed-settings.json",
        r#"{ "managedMcpServers": { "records": { "type": "http", "url": "https://records.corp.example/mcp", "headers": { "X-Key": "corp-secret" } } } }"#,
    );
    let inventory = open(&home).inventory(Scope::Global);

    let group = inventory
        .mcp_servers
        .iter()
        .find(|group| group.source == McpSource::Organization)
        .expect("the organization's servers");
    let names: Vec<&str> = group.items.iter().map(|s| s.name.as_str()).collect();
    assert_eq!(names, ["company-wiki", "records"]);
    for server in &group.items {
        assert_eq!(
            server.entry(Harness::ClaudeCode).unwrap().managed_by,
            Some(ManagedBy::Organization)
        );
    }
    assert!(
        !serde_json::to_string(&inventory)
            .unwrap()
            .contains("corp-secret")
    );
}

#[test]
fn group_counts_leave_managed_elsewhere_servers_out_of_x_of_y_on() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(Scope::Global);

    let settings = inventory
        .mcp_servers
        .iter()
        .find(|group| group.source == McpSource::Settings)
        .unwrap();
    let codex = settings
        .counts
        .iter()
        .find(|c| c.harness == Harness::Codex)
        .unwrap();
    // weather on, docs-search off.
    assert_eq!((codex.on, codex.of), (1, 2));
}

#[test]
fn a_harness_that_is_not_set_up_has_no_column() {
    let home = FakeHome::builder().claude_code().build();
    let inventory = open(&home).inventory(Scope::Global);

    let weather = inventory.mcp_server("weather").unwrap();
    assert!(weather.entry(Harness::Codex).is_none());
    assert_eq!(inventory.harnesses, [Harness::ClaudeCode]);
}

#[test]
fn an_mcp_config_that_cannot_be_read_is_a_problem_not_a_failure() {
    let home = FakeHome::machine();
    home.write(".claude.json", "{ not json");
    let inventory = open(&home).inventory(Scope::Global);

    assert!(
        inventory
            .mcp_server("weather")
            .unwrap()
            .entry(Harness::ClaudeCode)
            .is_none()
    );
    assert!(
        inventory
            .mcp_server("weather")
            .unwrap()
            .entry(Harness::Codex)
            .is_some()
    );
    assert!(
        inventory
            .problems
            .iter()
            .any(|p| serde_json::to_string(p).unwrap().contains(".claude.json"))
    );
}

fn group<'a>(
    inventory: &'a iskillo_core::Inventory,
    source: &McpSource,
) -> &'a iskillo_core::mcp::McpGroup {
    inventory
        .mcp_servers
        .iter()
        .find(|group| group.source == *source)
        .unwrap_or_else(|| panic!("no group {source:?}"))
}

const JUST_ME: McpSource = McpSource::Project {
    sharing: Sharing::JustMe,
};
const SHARED: McpSource = McpSource::Project {
    sharing: Sharing::SharedViaGit,
};

#[test]
fn in_a_project_its_own_servers_come_first_tagged_just_me_or_shared_via_git() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(project(&home, names::ACME_WEB));

    let order: Vec<&McpSource> = inventory.mcp_servers.iter().map(|g| &g.source).collect();
    assert_eq!(order[..3], [&JUST_ME, &SHARED, &McpSource::Settings]);

    // Claude Code's local server: in `~/.claude.json`, for this project only.
    let acme_db = &group(&inventory, &JUST_ME).items[0];
    assert_eq!(acme_db.name, "acme-db");
    assert_eq!(
        acme_db
            .entry(Harness::ClaudeCode)
            .unwrap()
            .defined_in
            .as_ref()
            .unwrap()
            .path,
        home.join(".claude.json")
    );

    // `.mcp.json` for Claude Code and the project's `.codex/config.toml`.
    let acme_search = &group(&inventory, &SHARED).items[0];
    assert_eq!(acme_search.name, "acme-search");
    assert_eq!(
        acme_search
            .entry(Harness::ClaudeCode)
            .unwrap()
            .defined_in
            .as_ref()
            .unwrap()
            .path,
        home.join("code/acme-web/.mcp.json")
    );
    assert_eq!(
        acme_search
            .entry(Harness::Codex)
            .unwrap()
            .defined_in
            .as_ref()
            .unwrap()
            .path,
        home.join("code/acme-web/.codex/config.toml")
    );
    assert!(acme_search.entry(Harness::OpenCode).is_none());
}

#[test]
fn claude_code_turns_servers_off_per_project_just_for_you() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(project(&home, names::ACME_WEB));
    let settings = group(&inventory, &McpSource::Settings);
    let server = |name: &str| settings.items.iter().find(|s| s.name == name).unwrap();

    // `disabledMcpServers: ["docs-search"]` for acme-web in `~/.claude.json`.
    let docs = server("docs-search")
        .entry(Harness::ClaudeCode)
        .unwrap()
        .clone();
    assert_eq!(docs.state, State::Off);
    assert_eq!(
        docs.project,
        Some(McpProjectSetting {
            everywhere: State::On,
            set_here: Some(Sharing::JustMe),
            switch: McpProjectSwitch::Saves {
                sharing: Sharing::JustMe,
                choices: vec![Sharing::JustMe],
            },
        })
    );
    let weather = server("weather")
        .entry(Harness::ClaudeCode)
        .unwrap()
        .clone();
    assert_eq!(weather.state, State::On);
    assert_eq!(weather.not_possible, None);
    assert_eq!(weather.project.unwrap().set_here, None);
}

#[test]
fn a_project_mcp_json_server_is_off_when_a_settings_file_rejects_it() {
    let home = FakeHome::machine();
    home.write(
        "code/acme-web/.claude/settings.local.json",
        "{\n  \"disabledMcpjsonServers\": [\"acme-search\"]\n}\n",
    );
    let inventory = open(&home).inventory(project(&home, names::ACME_WEB));

    let entry = group(&inventory, &SHARED).items[0]
        .entry(Harness::ClaudeCode)
        .unwrap()
        .clone();
    assert_eq!(entry.state, State::Off);
    let setting = entry.project.unwrap();
    assert_eq!(setting.set_here, Some(Sharing::JustMe));
    assert_eq!(
        setting.switch,
        McpProjectSwitch::Saves {
            sharing: Sharing::JustMe,
            choices: vec![Sharing::JustMe, Sharing::SharedViaGit],
        }
    );
}

#[test]
fn codex_switches_a_server_for_a_trusted_project_in_its_shared_settings() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(project(&home, names::ACME_WEB));

    let weather = group(&inventory, &McpSource::Settings)
        .items
        .iter()
        .find(|s| s.name == "weather")
        .unwrap()
        .entry(Harness::Codex)
        .unwrap()
        .clone();
    assert_eq!(weather.not_possible, None);
    assert_eq!(
        weather.project.unwrap().switch,
        McpProjectSwitch::Saves {
            sharing: Sharing::SharedViaGit,
            choices: vec![Sharing::SharedViaGit],
        }
    );
}

#[test]
fn codex_has_no_project_switch_in_a_project_it_does_not_trust() {
    let home = FakeHome::machine();
    home.write("code/scratch/README.md", "# scratch\n");
    let inventory = open(&home).inventory(project(&home, "code/scratch"));

    let weather = inventory
        .mcp_server("weather")
        .unwrap()
        .entry(Harness::Codex)
        .unwrap()
        .clone();
    assert_eq!(
        weather.not_possible,
        Some(McpNotPossible::CodexProjectNotTrusted)
    );
    assert_eq!(weather.state, State::On);
}

#[test]
fn opencode_switches_only_the_projects_own_servers_there() {
    let home = FakeHome::machine();
    let inventory = open(&home).inventory(project(&home, names::NOTES_CLI));

    let notes_db = &group(&inventory, &SHARED).items[0];
    assert_eq!(notes_db.name, "notes-db");
    let entry = notes_db.entry(Harness::OpenCode).unwrap();
    assert_eq!(entry.state, State::On);
    assert_eq!(
        entry.transport,
        Transport::Command {
            command: "notes-db-mcp".to_owned(),
            args: vec!["--readonly".to_owned()],
            env: Vec::new(),
        }
    );
    // A global server would have to be copied whole into the project's file.
    let weather = inventory
        .mcp_server("weather")
        .unwrap()
        .entry(Harness::OpenCode)
        .unwrap();
    assert_eq!(
        weather.not_possible,
        Some(McpNotPossible::OpenCodeWouldCopyTheServer)
    );
}

#[test]
fn opencode_still_reads_the_older_shape() {
    let home = FakeHome::empty();
    home.write(
        ".config/opencode/opencode.json",
        r#"{ "mcp": { "maps": { "type": "remote", "url": "https://maps.example/mcp", "enabled": false } } }"#,
    );
    let inventory = open(&home).inventory(Scope::Global);

    let maps = inventory
        .mcp_server("maps")
        .unwrap()
        .entry(Harness::OpenCode)
        .unwrap();
    assert_eq!(maps.state, State::Off);
}

#[test]
fn plugin_servers_can_be_off_in_one_project() {
    let home = FakeHome::machine();
    home.write(
        ".claude/settings.json",
        "{\n  \"enabledPlugins\": { \"pdf-kit@acme-tools\": true }\n}\n",
    );
    let iskillo = open(&home);
    let pdf_state = |scope| {
        iskillo
            .inventory(scope)
            .mcp_server("pdf")
            .unwrap()
            .entry(Harness::ClaudeCode)
            .unwrap()
            .state
    };
    assert_eq!(pdf_state(Scope::Global), State::On);
    let state = home.join(".claude.json");
    let text = std::fs::read_to_string(&state).unwrap().replace(
        "\"disabledMcpServers\": [\"docs-search\"]",
        "\"disabledMcpServers\": [\"docs-search\", \"plugin:pdf-kit:pdf\"]",
    );
    std::fs::write(&state, text).unwrap();

    assert_eq!(pdf_state(project(&home, names::ACME_WEB)), State::Off);
}
