//! The Codex column of the inventory at Global scope (Everywhere): Codex
//! reads the Library (`~/.agents/skills`) natively and its own (deprecated)
//! `~/.codex/skills`, and turns Skills off with `[[skills.config]]` entries in
//! `~/.codex/config.toml`.

use iskillo_core::inventory::{
    GroupCount, Inventory, Item, Placement, Problem, Scope, State, UnseenReason,
};
use iskillo_core::{Environment, Harness, Iskillo};
use iskillo_testkit::{FakeHome, LinkTarget};

fn inventory(home: &FakeHome) -> Inventory {
    Iskillo::new(Environment::stand_in(home.path()))
        .expect("opens")
        .inventory(Scope::Global)
}

fn items<'a>(inventory: &'a Inventory, name: &str) -> Vec<&'a Item> {
    inventory.all_skills().filter(|i| i.name == name).collect()
}

fn item<'a>(inventory: &'a Inventory, name: &str) -> &'a Item {
    let found = items(inventory, name);
    assert_eq!(found.len(), 1, "{name} should be listed once: {found:#?}");
    found[0]
}

fn codex_state(inventory: &Inventory, name: &str) -> Option<State> {
    item(inventory, name).entry(Harness::Codex).map(|e| e.state)
}

#[test]
fn codex_gets_a_column_when_it_is_on_the_machine() {
    let with = FakeHome::machine();
    let without = FakeHome::builder().library().claude_code().build();

    // In Harness order: Claude Code, Codex, OpenCode.
    assert_eq!(
        &inventory(&with).harnesses[..2],
        &[Harness::ClaudeCode, Harness::Codex]
    );
    let inventory = inventory(&without);
    assert!(!inventory.harnesses.contains(&Harness::Codex));
    assert!(
        inventory
            .all_skills()
            .all(|i| i.entry(Harness::Codex).is_none())
    );
}

#[test]
fn codex_reads_library_skills_natively_and_skills_config_turns_them_off() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    // `legacy-deploy` has `enabled = false` by path in ~/.codex/config.toml.
    assert_eq!(codex_state(&inventory, "release-notes"), Some(State::On));
    assert_eq!(codex_state(&inventory, "sql-formatter"), Some(State::On));
    assert_eq!(codex_state(&inventory, "legacy-deploy"), Some(State::Off));
    let entry = item(&inventory, "release-notes")
        .entry(Harness::Codex)
        .unwrap();
    assert_eq!(entry.placement, Placement::Native);
    assert_eq!(
        entry.seen_at.iter().map(|s| &s.path).collect::<Vec<_>>(),
        vec![&home.join(".agents/skills/release-notes")]
    );
}

#[test]
fn a_skill_reached_by_claude_code_and_codex_is_one_item_with_both_columns() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    for name in iskillo_testkit::names::LIBRARY_SKILLS {
        let item = item(&inventory, name);
        assert!(item.entry(Harness::ClaudeCode).is_some(), "{name}");
        assert!(item.entry(Harness::Codex).is_some(), "{name}");
    }
    let mut ids: Vec<&str> = inventory.all_skills().map(|i| i.id.as_str()).collect();
    let all = ids.len();
    ids.sort();
    ids.dedup();
    assert_eq!(ids.len(), all, "item ids are unique");
}

#[test]
fn a_plain_folder_in_codexs_own_folder_is_listed_for_codex_only() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    let group = inventory
        .skills
        .iter()
        .find(|g| g.items.iter().any(|i| i.name == "commit-style"))
        .unwrap();
    assert_eq!(
        group.place.as_ref().unwrap().path,
        home.join(".codex/skills")
    );
    let commit_style = item(&inventory, "commit-style");
    let entry = commit_style.entry(Harness::Codex).unwrap();
    assert_eq!(entry.placement, Placement::OwnFolder);
    assert_eq!(entry.state, State::On);
    assert!(commit_style.entry(Harness::ClaudeCode).is_none());
}

#[test]
fn skills_codex_cannot_see_have_no_codex_entry_and_say_why() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    let unseen = |name: &str, harness: Harness| {
        let item = item(&inventory, name);
        assert!(item.entry(harness).is_none(), "{name} in {harness}");
        item.unseen
            .iter()
            .find(|u| u.harness == harness)
            .unwrap_or_else(|| panic!("no reason for {name} in {harness}"))
            .reason
            .clone()
    };
    for (_, name) in iskillo_testkit::names::ORCHESTRA_SKILLS {
        assert_eq!(unseen(name, Harness::Codex), UnseenReason::OrchestraFolder);
    }
    assert_eq!(
        unseen("write-commit", Harness::Codex),
        UnseenReason::Plugin {
            harness: Harness::ClaudeCode
        }
    );
    let UnseenReason::OnlyIn { folder } = unseen("meeting-notes", Harness::Codex) else {
        panic!("meeting-notes should be only in Claude Code's folder");
    };
    assert_eq!(folder.path, home.join(".claude/skills"));
    let UnseenReason::OnlyIn { folder } = unseen("commit-style", Harness::ClaudeCode) else {
        panic!("commit-style should be only in Codex's folder");
    };
    assert_eq!(folder.path, home.join(".codex/skills"));
    // A Skill both see has no reason for either.
    assert!(item(&inventory, "release-notes").unseen.is_empty());
}

#[test]
fn group_counts_include_codex() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    let codex = |id: &str| {
        *inventory
            .skills
            .iter()
            .find(|g| g.id == id)
            .unwrap()
            .counts
            .iter()
            .find(|c| c.harness == Harness::Codex)
            .unwrap()
    };
    assert_eq!(codex("orchestra"), GroupCount::new(Harness::Codex, 0, 0, 0));
    assert_eq!(
        codex("npx-skills:acme-labs/agent-skills"),
        GroupCount::new(Harness::Codex, 2, 2, 0)
    );
    assert_eq!(
        codex("npx-skills:jordan-example/deploy-skills"),
        GroupCount::new(Harness::Codex, 0, 1, 0)
    );
}

#[test]
fn a_name_rule_turns_off_every_skill_with_that_name_and_the_last_matching_rule_wins() {
    let home = FakeHome::builder().library().codex().build();
    home.write(
        ".codex/config.toml",
        &home.render(
            r#"[[skills.config]]
name = "release-notes"
enabled = false

[[skills.config]]
name = "sql-formatter"
enabled = false

[[skills.config]]
path = "{{path:.agents/skills/sql-formatter/SKILL.md}}"
enabled = true
"#,
        ),
    );

    let inventory = inventory(&home);

    assert_eq!(codex_state(&inventory, "release-notes"), Some(State::Off));
    assert_eq!(codex_state(&inventory, "sql-formatter"), Some(State::On));
    assert_eq!(codex_state(&inventory, "legacy-deploy"), Some(State::On));
}

#[test]
fn a_path_rule_matches_the_skill_through_a_link_to_its_real_folder() {
    // Codex follows links and compares the real SKILL.md path.
    let home = FakeHome::builder().codex().build();
    home.write(
        "elsewhere/linked-skill/SKILL.md",
        "---\nname: linked-skill\ndescription: Reached by a link.\n---\n",
    );
    home.link_dir(
        ".agents/skills/linked-skill",
        LinkTarget::InHome("elsewhere/linked-skill"),
    );
    home.write(
        ".codex/config.toml",
        &home.render(
            "[[skills.config]]\npath = \"{{path:.agents/skills/linked-skill/SKILL.md}}\"\nenabled = false\n",
        ),
    );

    let inventory = inventory(&home);

    assert_eq!(codex_state(&inventory, "linked-skill"), Some(State::Off));
    let entry = item(&inventory, "linked-skill")
        .entry(Harness::Codex)
        .unwrap();
    assert_eq!(entry.placement, Placement::Native);
}

#[test]
fn a_config_toml_that_is_not_valid_toml_is_reported_and_every_skill_reads_as_on() {
    let home = FakeHome::builder().library().codex().build();
    home.write(".codex/config.toml", "[[skills.config]\nenabled = false\n");

    let inventory = inventory(&home);

    assert!(
        inventory.problems.iter().any(|p| matches!(
            p,
            Problem::UnreadableFile { file, .. }
                if file.path == home.join(".codex/config.toml")
        )),
        "{:?}",
        inventory.problems
    );
    assert_eq!(codex_state(&inventory, "legacy-deploy"), Some(State::On));
}
