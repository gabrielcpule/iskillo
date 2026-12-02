//! OpenCode's column in the inventory: every Skill OpenCode loads everywhere,
//! whether its permission rules turn it off, and every path OpenCode reaches
//! it through. OpenCode reads its own folder, Claude Code's folder and the
//! Library (https://opencode.ai/docs/skills/), so a Skill can be seen twice.

use iskillo_core::inventory::{Inventory, Item, Scope, State};
use iskillo_core::{Environment, Harness, Iskillo};
use iskillo_testkit::{FakeHome, LinkTarget};

fn inventory(home: &FakeHome) -> Inventory {
    Iskillo::new(Environment::stand_in(home.path()))
        .expect("opens")
        .inventory(Scope::Global)
}

fn item<'a>(inventory: &'a Inventory, name: &str) -> &'a Item {
    inventory
        .all_skills()
        .find(|item| item.name == name)
        .unwrap_or_else(|| panic!("no skill {name}"))
}

fn opencode_state(inventory: &Inventory, name: &str) -> Option<State> {
    item(inventory, name)
        .entry(Harness::OpenCode)
        .map(|entry| entry.state)
}

fn seen_at(inventory: &Inventory, name: &str) -> Vec<String> {
    item(inventory, name)
        .entry(Harness::OpenCode)
        .unwrap_or_else(|| panic!("OpenCode doesn't see {name}"))
        .seen_at
        .iter()
        .map(|p| p.shown.replace('\\', "/"))
        .collect()
}

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: {name}.\n---\n")
}

#[test]
fn the_machine_home_has_an_opencode_column_with_each_skills_state() {
    let home = FakeHome::machine();
    let inventory = inventory(&home);

    assert_eq!(
        inventory.harnesses,
        vec![Harness::ClaudeCode, Harness::Codex, Harness::OpenCode]
    );
    for on in [
        "chart-maker",
        "csv-wrangler",
        "flaky-test-hunter",
        "release-notes",
        "sql-formatter",
        "meeting-notes",
    ] {
        assert_eq!(opencode_state(&inventory, on), Some(State::On), "{on}");
    }
    // Denied in opencode.jsonc's `permissions`.
    assert_eq!(
        opencode_state(&inventory, "legacy-deploy"),
        Some(State::Off)
    );
    // Off in Claude Code is still on in OpenCode: each has its own switch.
    assert_eq!(opencode_state(&inventory, "chart-maker"), Some(State::On));
    // A Claude Code Plugin's Skill isn't loaded by OpenCode.
    assert_eq!(opencode_state(&inventory, "write-commit"), None);
}

#[test]
fn every_path_opencode_sees_a_skill_through_is_recorded_its_preferred_one_first() {
    let home = FakeHome::machine();
    let inventory = inventory(&home);

    // Orchestra links into OpenCode's own folder and Claude Code's.
    assert_eq!(
        seen_at(&inventory, "csv-wrangler"),
        [
            "~/.config/opencode/skills/csv-wrangler",
            "~/.claude/skills/csv-wrangler"
        ]
    );
    // A Library Skill: read in the Library, and through npx skills' link in
    // Claude Code's folder.
    assert_eq!(
        seen_at(&inventory, "release-notes"),
        [
            "~/.agents/skills/release-notes",
            "~/.claude/skills/release-notes"
        ]
    );
    // A plain folder in Claude Code's folder is seen once.
    assert_eq!(
        seen_at(&inventory, "meeting-notes"),
        ["~/.claude/skills/meeting-notes"]
    );
}

#[test]
fn without_opencodes_settings_folder_there_is_no_opencode_column() {
    let home = FakeHome::builder().claude_code().library().build();
    let inventory = inventory(&home);

    assert_eq!(inventory.harnesses, vec![Harness::ClaudeCode]);
    assert_eq!(opencode_state(&inventory, "release-notes"), None);
}

#[test]
fn a_skill_only_opencode_sees_gets_its_own_row() {
    let home = FakeHome::empty();
    home.write(
        ".config/opencode/skills/review-sql/SKILL.md",
        &skill_md("review-sql"),
    );
    let inventory = inventory(&home);

    let review = item(&inventory, "review-sql");
    assert_eq!(review.id, "folder/review-sql");
    assert_eq!(review.entry(Harness::ClaudeCode), None);
    assert_eq!(opencode_state(&inventory, "review-sql"), Some(State::On));
    assert_eq!(inventory.seen_twice(Harness::OpenCode), 0);
}

#[test]
fn the_last_matching_rule_wins_and_the_older_permission_object_still_counts() {
    let home = FakeHome::empty();
    for name in ["internal-docs", "internal-wiki", "kept", "old-style"] {
        home.write(
            &format!(".config/opencode/skills/{name}/SKILL.md"),
            &skill_md(name),
        );
    }
    // The older object form comes before `permissions`, which overrides it.
    home.write(
        ".config/opencode/opencode.json",
        r#"{
  // older style
  "permission": { "skill": { "old-style": "deny", "kept": "deny" } },
  "permissions": [
    { "action": "skill", "resource": "internal-*", "effect": "deny" },
    { "action": "skill", "resource": "internal-wiki", "effect": "allow" },
    { "action": "skill", "resource": "kept", "effect": "ask" },
  ],
}
"#,
    );
    let inventory = inventory(&home);

    assert_eq!(
        opencode_state(&inventory, "internal-docs"),
        Some(State::Off)
    );
    assert_eq!(opencode_state(&inventory, "internal-wiki"), Some(State::On));
    assert_eq!(opencode_state(&inventory, "old-style"), Some(State::Off));
    // `ask` still lists the Skill: it's on.
    assert_eq!(opencode_state(&inventory, "kept"), Some(State::On));
}

#[test]
fn a_skills_permission_is_keyed_by_its_folder_name_not_its_skill_md_name() {
    let home = FakeHome::empty();
    home.write(
        ".config/opencode/skills/awq/SKILL.md",
        &skill_md("awq-quantization"),
    );
    home.write(
        ".config/opencode/opencode.jsonc",
        r#"{ "permissions": [{ "action": "skill", "resource": "awq", "effect": "deny" }] }"#,
    );
    let inventory = inventory(&home);

    assert_eq!(
        opencode_state(&inventory, "awq-quantization"),
        Some(State::Off)
    );
}

#[test]
fn an_opencode_settings_file_that_isnt_valid_is_reported_and_skills_still_show() {
    let home = FakeHome::empty();
    home.write(".config/opencode/skills/kept/SKILL.md", &skill_md("kept"));
    home.write(".config/opencode/opencode.jsonc", "{ \"permissions\": [ ");
    let inventory = inventory(&home);

    assert_eq!(opencode_state(&inventory, "kept"), Some(State::On));
    assert_eq!(inventory.problems.len(), 1, "{:?}", inventory.problems);
}

#[test]
fn a_link_in_claude_codes_folder_to_a_skill_outside_the_home_is_one_item() {
    let home = FakeHome::empty();
    home.write("elsewhere/shared/SKILL.md", &skill_md("shared"));
    home.link_dir(
        ".claude/skills/shared",
        LinkTarget::InHome("elsewhere/shared"),
    );
    home.link_dir(
        ".config/opencode/skills/shared",
        LinkTarget::InHome("elsewhere/shared"),
    );
    let inventory = inventory(&home);

    assert_eq!(inventory.all_skills().count(), 1);
    assert_eq!(inventory.seen_twice(Harness::OpenCode), 1);
}

#[test]
fn the_inventory_counts_the_skills_opencode_sees_twice() {
    let home = FakeHome::machine();
    let inventory = inventory(&home);

    // The three Orchestra Skills and the three Library Skills; meeting-notes
    // is seen once, and legacy-deploy is off in OpenCode.
    assert_eq!(inventory.seen_twice(Harness::OpenCode), 5);
    assert_eq!(inventory.seen_twice(Harness::ClaudeCode), 0);
    assert_eq!(
        serde_json::to_value(&inventory).unwrap()["seenTwice"],
        serde_json::json!([
            { "harness": "claude", "skills": 0 },
            { "harness": "codex", "skills": 0 },
            { "harness": "opencode", "skills": 5 },
        ])
    );
}
