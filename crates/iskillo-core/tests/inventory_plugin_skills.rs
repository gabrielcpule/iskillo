//! Skills a Plugin brings show in the Skills tab as managed elsewhere (by
//! that Plugin), wherever its manifest puts them, and only where the Plugin
//! is installed.

use iskillo_core::inventory::{Inventory, Placement, Scope, Source, State};
use iskillo_core::{Environment, Harness, Iskillo};
use iskillo_testkit::{FakeHome, names};

fn inventory(home: &FakeHome, scope: Scope) -> Inventory {
    Iskillo::new(Environment::stand_in(home.path()))
        .expect("opens")
        .inventory(scope)
}

fn plugin_skills(inventory: &Inventory, key: &str) -> Vec<String> {
    inventory
        .skills
        .iter()
        .filter(|g| g.id == format!("plugin:{key}"))
        .flat_map(|g| &g.items)
        .map(|i| i.name.clone())
        .collect()
}

#[test]
fn nested_skills_a_plugin_manifest_lists_are_found_and_managed_elsewhere() {
    let home = FakeHome::machine();

    let inventory = inventory(&home, Scope::Global);

    assert_eq!(
        plugin_skills(&inventory, "eng-kit@acme-tools"),
        ["code-review", "tdd"]
    );
    let group = inventory
        .skills
        .iter()
        .find(|g| g.id == "plugin:eng-kit@acme-tools")
        .unwrap();
    assert_eq!(
        group.source,
        Source::Plugin {
            plugin: "eng-kit".into(),
            marketplace: "acme-tools".into()
        }
    );
    for item in &group.items {
        let entry = item.entry(Harness::ClaudeCode).unwrap();
        assert_eq!(entry.placement, Placement::ManagedElsewhere);
        assert_eq!(entry.state, State::On);
    }
}

#[test]
fn a_skill_in_a_plugin_installed_for_one_project_shows_only_in_that_project() {
    let home = FakeHome::machine();

    let everywhere = inventory(&home, Scope::Global);
    let acme = inventory(&home, Scope::Project(home.join(names::ACME_WEB)));
    let notes = inventory(&home, Scope::Project(home.join(names::NOTES_CLI)));

    assert!(plugin_skills(&everywhere, "release-bot@acme-tools").is_empty());
    assert!(plugin_skills(&notes, "release-bot@acme-tools").is_empty());
    assert_eq!(
        plugin_skills(&acme, "release-bot@acme-tools"),
        ["cut-release"]
    );
}

#[test]
fn a_codex_plugins_skills_are_managed_elsewhere_in_codexs_column() {
    let home = FakeHome::machine();

    let inventory = inventory(&home, Scope::Global);

    let group = inventory
        .skills
        .iter()
        .find(|g| g.id == "plugin:codex:lint-pack@acme-tools")
        .expect("lint-pack's group");
    let names: Vec<&str> = group.items.iter().map(|i| i.name.as_str()).collect();
    assert_eq!(names, ["lint-fix"]);
    let item = &group.items[0];
    assert!(item.entry(Harness::ClaudeCode).is_none());
    let entry = item.entry(Harness::Codex).unwrap();
    assert_eq!(entry.placement, Placement::ManagedElsewhere);
    assert_eq!(entry.state, State::On);
    // A Plugin for Codex: Claude Code and OpenCode don't load it.
    assert!(item.unseen.iter().any(|u| u.harness == Harness::ClaudeCode));
}

#[test]
fn a_turned_off_codex_plugins_skills_are_off() {
    let home = FakeHome::machine();
    let config = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    home.write(
        ".codex/config.toml",
        &config.replace(
            "[plugins.\"lint-pack@acme-tools\"]\nenabled = true",
            "[plugins.\"lint-pack@acme-tools\"]\nenabled = false",
        ),
    );

    let inventory = inventory(&home, Scope::Global);

    let lint = inventory
        .all_skills()
        .find(|i| i.name == "lint-fix")
        .unwrap();
    assert_eq!(lint.entry(Harness::Codex).unwrap().state, State::Off);
}

#[test]
fn a_plugin_turned_off_just_for_me_in_a_project_has_its_skills_off_there() {
    let home = FakeHome::machine();
    home.write(
        "code/acme-web/.claude/settings.local.json",
        r#"{ "enabledPlugins": { "eng-kit@acme-tools": false } }"#,
    );

    let acme = inventory(&home, Scope::Project(home.join(names::ACME_WEB)));

    let tdd = acme.all_skills().find(|i| i.name == "tdd").unwrap();
    assert_eq!(tdd.entry(Harness::ClaudeCode).unwrap().state, State::Off);
}
