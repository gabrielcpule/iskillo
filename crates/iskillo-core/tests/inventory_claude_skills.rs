//! The inventory of Claude Code Skills at Global scope (Everywhere): where
//! each Skill comes from, grouped by Source, and whether it's on.

use iskillo_core::inventory::{GroupCount, Inventory, Placement, Problem, Scope, Source, State};
use iskillo_core::{Environment, Harness, Iskillo};
use iskillo_testkit::{FakeHome, LinkTarget};

fn inventory(home: &FakeHome) -> Inventory {
    Iskillo::new(Environment::stand_in(home.path()))
        .expect("opens")
        .inventory(Scope::Global)
}

/// Each group's Source id with the names of its Skills.
fn groups(inventory: &Inventory) -> Vec<(String, Vec<String>)> {
    inventory
        .skills
        .iter()
        .map(|g| {
            (
                g.id.clone(),
                g.items.iter().map(|i| i.name.clone()).collect(),
            )
        })
        .collect()
}

fn group<'a>(inventory: &'a Inventory, id: &str) -> &'a iskillo_core::inventory::SourceGroup {
    inventory
        .skills
        .iter()
        .find(|g| g.id == id)
        .unwrap_or_else(|| panic!("no group {id} in {:#?}", groups(inventory)))
}

fn item<'a>(inventory: &'a Inventory, name: &str) -> &'a iskillo_core::inventory::Item {
    inventory
        .skills
        .iter()
        .flat_map(|g| &g.items)
        .find(|i| i.name == name)
        .unwrap_or_else(|| panic!("no Skill {name} in {:#?}", groups(inventory)))
}

fn claude_state(inventory: &Inventory, name: &str) -> State {
    item(inventory, name)
        .harnesses
        .iter()
        .find(|h| h.harness == Harness::ClaudeCode)
        .expect("a Claude Code entry")
        .state
}

fn claude_count(group: &iskillo_core::inventory::SourceGroup) -> GroupCount {
    *group
        .counts
        .iter()
        .find(|c| c.harness == Harness::ClaudeCode)
        .expect("a Claude Code count")
}

fn strings(names: &[&str]) -> Vec<String> {
    names.iter().map(|n| n.to_string()).collect()
}

#[test]
fn the_machine_home_groups_claude_code_skills_by_source() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    // OpenCode's column comes from its own adapter (inventory_opencode_skills.rs).
    assert_eq!(inventory.harnesses[0], Harness::ClaudeCode);
    assert_eq!(
        groups(&inventory),
        vec![
            (
                "orchestra".to_string(),
                strings(&["chart-maker", "csv-wrangler", "flaky-test-hunter"])
            ),
            (
                "npx-skills:acme-labs/agent-skills".to_string(),
                strings(&["release-notes", "sql-formatter"])
            ),
            (
                "npx-skills:jordan-example/deploy-skills".to_string(),
                strings(&["legacy-deploy"])
            ),
            ("folder".to_string(), strings(&["meeting-notes"])),
            // Codex's own folder; it has no Claude Code entry.
            ("folder:codex".to_string(), strings(&["commit-style"])),
            // Codex Plugins' Skills; no Claude Code entry.
            (
                "plugin:codex:lint-pack@acme-tools".to_string(),
                strings(&["lint-fix"])
            ),
            (
                "plugin:codex:visualize@openai-curated-remote".to_string(),
                strings(&["chart"])
            ),
            (
                "plugin:commit-helper@acme-tools".to_string(),
                strings(&["write-commit"])
            ),
            // Nested Skills its manifest lists (inventory_plugin_skills.rs).
            (
                "plugin:eng-kit@acme-tools".to_string(),
                strings(&["code-review", "tdd"])
            ),
        ]
    );
    assert!(inventory.problems.is_empty(), "{:?}", inventory.problems);
}

#[test]
fn each_group_says_how_many_of_its_skills_are_on() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    let count = |id| claude_count(group(&inventory, id));
    assert_eq!(
        count("orchestra"),
        GroupCount::new(Harness::ClaudeCode, 2, 3, 0)
    );
    assert_eq!(
        count("npx-skills:acme-labs/agent-skills"),
        GroupCount::new(Harness::ClaudeCode, 2, 2, 0)
    );
    assert_eq!(
        count("npx-skills:jordan-example/deploy-skills"),
        GroupCount::new(Harness::ClaudeCode, 0, 1, 0)
    );
    assert_eq!(
        count("folder"),
        GroupCount::new(Harness::ClaudeCode, 1, 1, 0)
    );
    // A Plugin's Skills follow the Plugin: they aren't switched one by one here.
    assert_eq!(
        count("plugin:commit-helper@acme-tools"),
        GroupCount::new(Harness::ClaudeCode, 0, 0, 1)
    );
}

#[test]
fn skill_overrides_off_turns_a_skill_off_and_anything_else_leaves_it_on() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    // `legacy-deploy` and `chart-maker` are "off" in ~/.claude/settings.json.
    assert_eq!(claude_state(&inventory, "legacy-deploy"), State::Off);
    assert_eq!(claude_state(&inventory, "chart-maker"), State::Off);
    assert_eq!(claude_state(&inventory, "release-notes"), State::On);
    assert_eq!(claude_state(&inventory, "meeting-notes"), State::On);
}

#[test]
fn skill_overrides_are_keyed_by_the_skills_folder_name_not_its_own() {
    // Claude Code 2.1.332 looks a Skill up by its folder entry's name (#55).
    for (key, expected) in [("awq", State::Off), ("awq-quantization", State::On)] {
        let home = FakeHome::empty();
        home.write(
            ".orchestra/skills/10-optimization/awq/SKILL.md",
            "---\nname: awq-quantization\ndescription: Shrink a model to 4 bits.\n---\n",
        );
        home.link_dir(
            ".claude/skills/awq",
            LinkTarget::InHome(".orchestra/skills/10-optimization/awq"),
        );
        home.write(
            ".claude/settings.json",
            &format!("{{ \"skillOverrides\": {{ \"{key}\": \"off\" }} }}"),
        );

        let inventory = inventory(&home);

        let awq = item(&inventory, "awq-quantization");
        assert_eq!(awq.id, "orchestra/awq");
        assert_eq!(
            claude_state(&inventory, "awq-quantization"),
            expected,
            "{key}"
        );
    }
}

#[test]
fn with_no_claude_code_settings_every_skill_is_on() {
    let home = FakeHome::builder().library().build();

    let inventory = inventory(&home);

    assert!(inventory.problems.is_empty(), "{:?}", inventory.problems);
    for name in iskillo_testkit::names::LIBRARY_SKILLS {
        assert_eq!(claude_state(&inventory, name), State::On, "{name}");
    }
}

#[test]
fn library_skills_take_their_source_from_the_lock_and_are_linked_into_claude_code() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    let group = group(&inventory, "npx-skills:acme-labs/agent-skills");
    assert_eq!(
        group.source,
        Source::NpxSkills {
            repository: "acme-labs/agent-skills".into(),
            url: Some("https://github.com/acme-labs/agent-skills.git".into()),
        }
    );
    assert_eq!(
        group.place.as_ref().unwrap().path,
        home.join(".agents/skills")
    );
    let notes = item(&inventory, "release-notes");
    assert_eq!(notes.folder.path, home.join(".agents/skills/release-notes"));
    assert_eq!(
        notes.description.as_deref(),
        Some("Draft release notes from merged changes.")
    );
    let entry = notes.entry(Harness::ClaudeCode).unwrap();
    assert_eq!(entry.placement, Placement::Linked);
    assert_eq!(
        entry
            .seen_at
            .iter()
            .map(|s| s.path.clone())
            .collect::<Vec<_>>(),
        vec![home.join(".claude/skills/release-notes")]
    );
}

#[test]
fn reading_the_lock_leaves_it_byte_for_byte_as_it_was_and_ignores_fields_it_does_not_know() {
    let home = FakeHome::builder().library().build();
    let lock = r#"{
  "version": 3,
  "skills": {
    "release-notes": {
      "source": "acme-labs/agent-skills",
      "sourceType": "github",
      "pluginName": "acme-pack",
      "somethingNew": { "a": [1, 2, 3] },
      "updatedAt": "2026-11-01T13:59:51.174568+00:00"
    }
  },
  "dismissed": { "findSkillsPrompt": true },
  "aFieldFromTheFuture": 7
}
"#;
    home.write(".agents/.skill-lock.json", lock);

    let inventory = inventory(&home);

    assert!(inventory.problems.is_empty(), "{:?}", inventory.problems);
    assert_eq!(
        group(&inventory, "npx-skills:acme-labs/agent-skills").items[0].name,
        "release-notes"
    );
    assert_eq!(
        std::fs::read_to_string(home.join(".agents/.skill-lock.json")).unwrap(),
        lock
    );
}

#[test]
fn library_skills_missing_from_the_lock_are_grouped_as_the_library() {
    let home = FakeHome::builder().library().build();
    std::fs::remove_file(home.join(".agents/.skill-lock.json")).unwrap();

    let inventory = inventory(&home);

    let library = group(&inventory, "library");
    assert_eq!(library.source, Source::Library);
    assert_eq!(library.items.len(), 3);
}

#[test]
fn a_lock_older_than_version_3_is_treated_as_empty_like_npx_skills_does() {
    let home = FakeHome::builder().library().build();
    home.write(
        ".agents/.skill-lock.json",
        r#"{ "version": 2, "skills": { "release-notes": { "source": "old/repo" } } }"#,
    );

    let inventory = inventory(&home);

    assert_eq!(groups(&inventory).len(), 1);
    assert_eq!(group(&inventory, "library").items.len(), 3);
}

#[test]
fn the_lock_is_read_from_xdg_state_home_when_that_is_set() {
    let home = FakeHome::builder().library().build();
    let state = home.join(".local/state");
    home.write(
        ".local/state/skills/.skill-lock.json",
        r#"{ "version": 3, "skills": { "legacy-deploy": { "source": "xdg-owner/xdg-skills" } } }"#,
    );
    let iskillo = Iskillo::new(Environment {
        xdg_state_home: Some(state),
        ..Environment::stand_in(home.path())
    })
    .unwrap();

    let inventory = iskillo.inventory(Scope::Global);

    assert_eq!(
        group(&inventory, "npx-skills:xdg-owner/xdg-skills").items[0].name,
        "legacy-deploy"
    );
    assert_eq!(group(&inventory, "library").items.len(), 2);
}

#[test]
fn a_broken_lock_is_reported_and_its_skills_still_show() {
    let home = FakeHome::builder().library().build();
    home.write(".agents/.skill-lock.json", "{ not json");

    let inventory = inventory(&home);

    assert_eq!(group(&inventory, "library").items.len(), 3);
    assert!(
        matches!(&inventory.problems[..], [Problem::UnreadableFile { file, .. }] if file.path == home.join(".agents/.skill-lock.json")),
        "{:?}",
        inventory.problems
    );
}

#[test]
fn orchestra_skills_reached_through_absolute_links_carry_their_category() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    let orchestra = group(&inventory, "orchestra");
    assert_eq!(orchestra.source, Source::Orchestra);
    assert_eq!(
        orchestra.place.as_ref().unwrap().path,
        home.join(".orchestra/skills")
    );
    let csv = item(&inventory, "csv-wrangler");
    assert_eq!(csv.category.as_deref(), Some("01-data-tools"));
    assert_eq!(
        csv.folder.path,
        home.join(".orchestra/skills/01-data-tools/csv-wrangler")
    );
    assert_eq!(
        csv.entry(Harness::ClaudeCode).unwrap().placement,
        Placement::Linked
    );
    assert_eq!(
        item(&inventory, "flaky-test-hunter").category.as_deref(),
        Some("02-testing")
    );
}

#[test]
fn a_standalone_orchestra_skill_has_no_category() {
    let home = FakeHome::empty();
    home.write(
        ".orchestra/skills/0-autoresearch/SKILL.md",
        "---\nname: autoresearch\n---\n",
    );
    home.link_dir(
        ".claude/skills/0-autoresearch",
        LinkTarget::InHome(".orchestra/skills/0-autoresearch"),
    );

    let inventory = inventory(&home);

    assert_eq!(item(&inventory, "autoresearch").category, None);
    assert_eq!(group(&inventory, "orchestra").items.len(), 1);
}

#[test]
fn plain_folders_in_claude_codes_skills_folder_are_folders_you_added() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    let folders = group(&inventory, "folder");
    assert_eq!(folders.source, Source::Folder);
    assert_eq!(
        folders.place.as_ref().unwrap().path,
        home.join(".claude/skills")
    );
    let notes = item(&inventory, "meeting-notes");
    assert_eq!(notes.folder.path, home.join(".claude/skills/meeting-notes"));
    assert_eq!(
        notes.entry(Harness::ClaudeCode).unwrap().placement,
        Placement::OwnFolder
    );
}

#[test]
fn folders_without_a_skill_md_and_loose_files_are_not_skills() {
    let home = FakeHome::empty();
    home.write(".claude/skills/synced/notes.txt", "not a skill\n");
    home.write(".claude/skills/README.md", "# my skills\n");
    home.write(".claude/skills/real/SKILL.md", "---\nname: real\n---\n");

    let inventory = inventory(&home);

    assert_eq!(
        groups(&inventory),
        vec![("folder".to_string(), strings(&["real"]))]
    );
}

#[test]
fn a_link_to_a_folder_that_is_gone_is_reported_and_the_rest_still_shows() {
    let home = FakeHome::machine();
    home.link_dir(
        ".claude/skills/vanished",
        LinkTarget::InHome(".orchestra/skills/09-gone/vanished"),
    );

    let inventory = inventory(&home);

    assert_eq!(group(&inventory, "orchestra").items.len(), 3);
    match &inventory.problems[..] {
        [
            Problem::DanglingLink {
                harness,
                link,
                target,
            },
        ] => {
            assert_eq!(*harness, Harness::ClaudeCode);
            assert_eq!(link.path, home.join(".claude/skills/vanished"));
            assert!(target.contains("vanished"), "{target}");
        }
        other => panic!("expected one dangling link, got {other:?}"),
    }
}

#[test]
fn an_absolute_link_into_the_library_is_still_an_npx_skills_skill() {
    // On Windows `npx skills` Links with junctions, which are always absolute:
    // the Source comes from where a link lands, not how it's written.
    let home = FakeHome::builder().library().build();
    std::fs::remove_dir_all(home.join(".claude/skills")).unwrap();
    home.link_dir(
        ".claude/skills/release-notes",
        LinkTarget::InHome(".agents/skills/release-notes"),
    );

    let inventory = inventory(&home);

    let notes = item(&inventory, "release-notes");
    assert_eq!(notes.id, "npx-skills:acme-labs/agent-skills/release-notes");
    assert_eq!(
        notes.entry(Harness::ClaudeCode).unwrap().placement,
        Placement::Linked
    );
}

#[test]
fn a_plugins_skills_follow_the_plugin_and_are_managed_elsewhere() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    let plugin = group(&inventory, "plugin:commit-helper@acme-tools");
    assert_eq!(
        plugin.source,
        Source::Plugin {
            plugin: "commit-helper".into(),
            marketplace: "acme-tools".into()
        }
    );
    let entry = item(&inventory, "write-commit")
        .entry(Harness::ClaudeCode)
        .unwrap();
    assert_eq!(entry.placement, Placement::ManagedElsewhere);
    assert_eq!(entry.state, State::On);
}

#[test]
fn a_turned_off_plugins_skills_are_off() {
    let home = FakeHome::machine();
    let settings = std::fs::read_to_string(home.join(".claude/settings.json")).unwrap();
    home.write(
        ".claude/settings.json",
        &settings.replace(
            "\"commit-helper@acme-tools\": true",
            "\"commit-helper@acme-tools\": false",
        ),
    );

    let inventory = inventory(&home);

    assert_eq!(claude_state(&inventory, "write-commit"), State::Off);
}

#[test]
fn broken_claude_code_settings_are_reported_and_every_skill_reads_as_on() {
    let home = FakeHome::builder().library().build();
    home.write(".claude/settings.json", "{ \"skillOverrides\": ");

    let inventory = inventory(&home);

    assert!(
        matches!(&inventory.problems[..], [Problem::UnreadableFile { file, .. }] if file.path == home.join(".claude/settings.json")),
        "{:?}",
        inventory.problems
    );
    assert_eq!(claude_state(&inventory, "legacy-deploy"), State::On);
}

#[test]
fn an_empty_home_has_an_empty_inventory() {
    let home = FakeHome::empty();

    let inventory = inventory(&home);

    assert!(inventory.skills.is_empty());
    assert!(inventory.problems.is_empty());
    assert_eq!(
        inventory.skill_counts(),
        vec![GroupCount::new(Harness::ClaudeCode, 0, 0, 0)]
    );
}

#[test]
fn the_totals_add_up_every_group() {
    let home = FakeHome::machine();

    let inventory = inventory(&home);

    assert_eq!(
        inventory.skill_counts(),
        vec![
            GroupCount::new(Harness::ClaudeCode, 5, 7, 3),
            GroupCount::new(Harness::Codex, 3, 4, 2),
            GroupCount::new(Harness::OpenCode, 6, 7, 0)
        ]
    );
}
