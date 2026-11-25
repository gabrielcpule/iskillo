//! The Plugins each Harness has, Everywhere and in a Project: where each came
//! from (its marketplace), its version, what it contains, and whether it's on.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::plugins::{Contents, Installed, Plugin, Plugins};
use iskillo_core::{Environment, Harness, Iskillo, Sharing};
use iskillo_testkit::{FakeHome, names};

fn plugins(home: &FakeHome, scope: Scope) -> Plugins {
    Iskillo::new(Environment::stand_in(home.path()))
        .expect("opens")
        .plugins(scope)
}

fn plugin<'a>(plugins: &'a Plugins, harness: Harness, key: &str) -> &'a Plugin {
    plugins
        .all()
        .find(|p| p.harness == harness && p.key == key)
        .unwrap_or_else(|| {
            panic!(
                "no {harness} plugin {key} in {:?}",
                plugins
                    .all()
                    .map(|p| (p.harness, p.key.clone()))
                    .collect::<Vec<_>>()
            )
        })
}

#[test]
fn lists_claude_code_plugins_installed_for_the_user_with_marketplace_version_and_state() {
    let home = FakeHome::machine();

    let plugins = plugins(&home, Scope::Global);

    let helper = plugin(&plugins, Harness::ClaudeCode, "commit-helper@acme-tools");
    assert_eq!(helper.name, "commit-helper");
    assert_eq!(helper.marketplace, "acme-tools");
    assert_eq!(helper.version.as_deref(), Some("1.2.0"));
    assert_eq!(
        helper.description.as_deref(),
        Some("Write commit messages.")
    );
    assert_eq!(helper.state, State::On);

    let pdf = plugin(&plugins, Harness::ClaudeCode, "pdf-kit@acme-tools");
    assert_eq!(pdf.state, State::Off);
    assert_eq!(
        pdf.contents,
        Contents {
            mcp_servers: 1,
            ..Contents::default()
        }
    );
}

#[test]
fn counts_what_a_plugin_contains_and_lists_the_events_its_hooks_run_on() {
    let home = FakeHome::machine();

    let plugins = plugins(&home, Scope::Global);

    let helper = plugin(&plugins, Harness::ClaudeCode, "commit-helper@acme-tools");
    assert_eq!(
        helper.contents,
        Contents {
            skills: 1,
            mcp_servers: 0,
            commands: 2,
            agents: 1,
            hooks: 1,
        }
    );
    assert_eq!(helper.hook_events, ["PreToolUse"]);
}

#[test]
fn counts_nested_skills_a_plugin_manifest_lists() {
    let home = FakeHome::machine();

    let plugins = plugins(&home, Scope::Global);

    let kit = plugin(&plugins, Harness::ClaudeCode, "eng-kit@acme-tools");
    assert_eq!(kit.contents.skills, 2);
    assert_eq!(kit.version.as_deref(), Some("2.0.0"));
}

#[test]
fn shows_a_short_commit_when_the_manifest_has_no_version() {
    let home = FakeHome::machine();
    home.write(
        ".claude/plugins/cache/acme-tools/pdf-kit/0.3.1/.claude-plugin/plugin.json",
        r#"{ "name": "pdf-kit" }"#,
    );

    let plugins = plugins(&home, Scope::Global);

    let pdf = plugin(&plugins, Harness::ClaudeCode, "pdf-kit@acme-tools");
    assert_eq!(pdf.version.as_deref(), Some("5e4d3c2"));
}

#[test]
fn groups_plugins_by_harness_and_marketplace_with_x_of_y_on() {
    let home = FakeHome::machine();

    let plugins = plugins(&home, Scope::Global);

    let group = plugins
        .groups
        .iter()
        .find(|g| g.id == "claude:acme-tools")
        .expect("the acme-tools group");
    assert_eq!(group.repository.as_deref(), Some("acme-labs/acme-tools"));
    let names: Vec<&str> = group.plugins.iter().map(|p| p.name.as_str()).collect();
    assert_eq!(names, ["commit-helper", "eng-kit", "pdf-kit"]);
    let claude = group
        .counts
        .iter()
        .find(|c| c.harness == Harness::ClaudeCode)
        .unwrap();
    assert_eq!((claude.on, claude.of), (2, 3));
}

#[test]
fn a_plugin_with_no_switch_anywhere_follows_its_default() {
    let home = FakeHome::machine();
    let settings = std::fs::read_to_string(home.join(".claude/settings.json")).unwrap();
    home.write(
        ".claude/settings.json",
        &settings.replace("\"commit-helper@acme-tools\": true,\n", ""),
    );
    home.write(
        ".claude/plugins/cache/acme-tools/commit-helper/1.2.0/.claude-plugin/plugin.json",
        r#"{ "name": "commit-helper", "version": "1.2.0", "defaultEnabled": false }"#,
    );

    let plugins = plugins(&home, Scope::Global);

    assert_eq!(
        plugin(&plugins, Harness::ClaudeCode, "commit-helper@acme-tools").state,
        State::Off
    );
}

#[test]
fn a_plugin_installed_for_one_project_shows_only_there() {
    let home = FakeHome::machine();

    let everywhere = plugins(&home, Scope::Global);
    let acme = plugins(&home, Scope::Project(home.join(names::ACME_WEB)));

    assert!(!everywhere.all().any(|p| p.key == "release-bot@acme-tools"));
    let bot = plugin(&acme, Harness::ClaudeCode, "release-bot@acme-tools");
    assert_eq!(bot.state, State::On);
    assert!(matches!(bot.installed, Installed::Project { .. }));
    assert_eq!(
        bot.project.as_ref().and_then(|p| p.set_here),
        Some(Sharing::SharedViaGit)
    );
}

#[test]
fn in_a_project_a_plugin_follows_everywhere_until_the_project_sets_it() {
    let home = FakeHome::machine();
    home.write(
        "code/acme-web/.claude/settings.local.json",
        r#"{ "enabledPlugins": { "pdf-kit@acme-tools": true } }"#,
    );

    let acme = plugins(&home, Scope::Project(home.join(names::ACME_WEB)));

    let helper = plugin(&acme, Harness::ClaudeCode, "commit-helper@acme-tools");
    assert_eq!(helper.state, State::On);
    let setting = helper.project.as_ref().expect("a project setting");
    assert_eq!(setting.set_here, None);
    assert_eq!(setting.everywhere, State::On);

    let pdf = plugin(&acme, Harness::ClaudeCode, "pdf-kit@acme-tools");
    assert_eq!(pdf.state, State::On);
    let setting = pdf.project.as_ref().expect("a project setting");
    assert_eq!(setting.set_here, Some(Sharing::JustMe));
    assert_eq!(setting.everywhere, State::Off);
}
