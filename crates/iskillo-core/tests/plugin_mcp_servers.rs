//! The MCP Servers a Plugin brings: the MCP list and the Plugins list name
//! the same Plugins and agree on what each brings and whether it's on.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::mcp::{ManagedBy, McpSource};
use iskillo_core::{Environment, Harness, Iskillo, Sharing};
use iskillo_testkit::{FakeHome, names};
use std::fs;

const PDF_KIT: &str = ".claude/plugins/cache/acme-tools/pdf-kit/0.3.1";
const RELEASE_BOT: &str = ".claude/plugins/cache/acme-tools/release-bot/0.9.0";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

/// The state of server `name` in `harness` from Plugin `plugin`.
fn server(
    iskillo: &Iskillo,
    scope: Scope,
    harness: Harness,
    plugin: &str,
    name: &str,
) -> Option<State> {
    let inventory = iskillo.inventory(scope);
    let entry = inventory
        .mcp_servers
        .iter()
        .filter(|g| matches!(&g.source, McpSource::Plugin { plugin: p, .. } if p == plugin))
        .flat_map(|g| &g.items)
        .filter(|s| s.name == name)
        .find_map(|s| s.entry(harness))?
        .clone();
    assert_eq!(
        entry.managed_by,
        Some(ManagedBy::Plugin {
            plugin: plugin.to_owned()
        })
    );
    Some(entry.state)
}

#[test]
fn every_plugins_server_count_matches_the_servers_listed_as_managed_by_it() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    for scope in [Scope::Global, Scope::Project(home.join(names::ACME_WEB))] {
        let inventory = iskillo.inventory(scope.clone());
        for plugin in iskillo.plugins(scope).all() {
            let listed = inventory
                .mcp_servers
                .iter()
                .filter(|g| {
                    g.source
                        == McpSource::Plugin {
                            plugin: plugin.name.clone(),
                            marketplace: plugin.marketplace.clone(),
                        }
                })
                .flat_map(|g| &g.items)
                .filter_map(|s| s.entry(plugin.harness))
                .count();
            assert_eq!(listed, plugin.contents.mcp_servers, "{}", plugin.id);
        }
    }
}

#[test]
fn a_codex_plugins_servers_are_managed_elsewhere_and_follow_its_switch() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let eslint = || {
        server(
            &iskillo,
            Scope::Global,
            Harness::Codex,
            "lint-pack",
            "eslint",
        )
    };
    assert_eq!(eslint(), Some(State::On));

    let off = iskillo
        .plan_turn_plugin("lint-pack@acme-tools", Harness::Codex, Scope::Global, false)
        .unwrap();
    iskillo.apply(&off).unwrap();

    assert_eq!(eslint(), Some(State::Off));
}

#[test]
fn a_plugin_turned_on_in_a_project_has_its_servers_on_there_only() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let acme = || Scope::Project(home.join(names::ACME_WEB));
    let pdf = |scope| server(&iskillo, scope, Harness::ClaudeCode, "pdf-kit", "pdf");
    for sharing in [Sharing::JustMe, Sharing::SharedViaGit] {
        let on = iskillo
            .plan_turn_plugin_as(
                "pdf-kit@acme-tools",
                Harness::ClaudeCode,
                acme(),
                true,
                sharing,
            )
            .unwrap();
        let id = iskillo.apply(&on).unwrap().id;

        assert_eq!(pdf(acme()), Some(State::On), "{sharing:?}");
        assert_eq!(pdf(Scope::Global), Some(State::Off), "{sharing:?}");
        iskillo.undo(id).unwrap();
    }
}

#[test]
fn a_plugin_installed_for_one_project_brings_its_servers_there_only() {
    let home = FakeHome::machine();
    home.write(
        &format!("{RELEASE_BOT}/.mcp.json"),
        r#"{ "tags": { "command": "tags-mcp" } }"#,
    );
    let iskillo = open(&home);
    let tags = |scope| server(&iskillo, scope, Harness::ClaudeCode, "release-bot", "tags");

    assert_eq!(tags(Scope::Global), None);
    assert_eq!(tags(Scope::Project(home.join(names::NOTES_CLI))), None);
    assert_eq!(
        tags(Scope::Project(home.join(names::ACME_WEB))),
        Some(State::On)
    );
}

#[test]
fn a_plugin_off_by_default_in_its_marketplace_has_its_skills_and_servers_off() {
    let home = FakeHome::machine();
    let settings = fs::read_to_string(home.join(".claude/settings.json")).unwrap();
    home.write(
        ".claude/settings.json",
        &settings
            .replace("    \"pdf-kit@acme-tools\": false,\n", "")
            .replace("    \"commit-helper@acme-tools\": true,\n", ""),
    );
    let catalog = ".claude/plugins/marketplaces/acme-tools/.claude-plugin/marketplace.json";
    let text = fs::read_to_string(home.join(catalog)).unwrap();
    home.write(
        catalog,
        &text
            .replace(
                "\"name\": \"pdf-kit\",",
                "\"name\": \"pdf-kit\", \"defaultEnabled\": false,",
            )
            .replace(
                "\"name\": \"commit-helper\",",
                "\"name\": \"commit-helper\", \"defaultEnabled\": false,",
            ),
    );
    let iskillo = open(&home);

    assert_eq!(
        server(
            &iskillo,
            Scope::Global,
            Harness::ClaudeCode,
            "pdf-kit",
            "pdf"
        ),
        Some(State::Off)
    );
    let inventory = iskillo.inventory(Scope::Global);
    let skill = inventory
        .all_skills()
        .find(|i| i.name == "write-commit")
        .unwrap();
    assert_eq!(skill.entry(Harness::ClaudeCode).unwrap().state, State::Off);
}

#[test]
fn the_per_project_off_switch_uses_the_name_in_the_plugins_manifest() {
    // `plugin:<plugin>:<server>`: the manifest's name, which can differ from
    // the marketplace entry's (code.claude.com/docs/en/plugins/components).
    let home = FakeHome::machine();
    home.write(
        &format!("{PDF_KIT}/.claude-plugin/plugin.json"),
        r#"{ "name": "pdf-tools", "version": "0.3.1" }"#,
    );
    let settings = fs::read_to_string(home.join(".claude/settings.json")).unwrap();
    home.write(
        ".claude/settings.json",
        &settings.replace(
            "\"pdf-kit@acme-tools\": false",
            "\"pdf-kit@acme-tools\": true",
        ),
    );
    let state = fs::read_to_string(home.join(".claude.json")).unwrap();
    let off = |name: &str| {
        let mut json: serde_json::Value = serde_json::from_str(&state).unwrap();
        for (key, entry) in json["projects"].as_object_mut().unwrap() {
            if key.ends_with("acme-web") {
                entry["disabledMcpServers"] = serde_json::json!([name]);
            }
        }
        home.write(".claude.json", &json.to_string());
        server(
            &open(&home),
            Scope::Project(home.join(names::ACME_WEB)),
            Harness::ClaudeCode,
            "pdf-kit",
            "pdf",
        )
    };

    assert_eq!(off("plugin:pdf-tools:pdf"), Some(State::Off));
    assert_eq!(off("plugin:pdf-kit:pdf"), Some(State::On));
}
