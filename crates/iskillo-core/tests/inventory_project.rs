//! The inventory in a Project: each Harness's state for every Skill there,
//! whether it follows the Everywhere setting or the Project has a setting of
//! its own (tagged Just me or Shared via git), and the Project's own Skills.

use iskillo_core::inventory::{HarnessEntry, NotPossible, ProjectSwitch, Scope, Source, State};
use iskillo_core::{Environment, Harness, Inventory, Iskillo, Sharing};
use iskillo_testkit::{FakeHome, names};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn in_project(home: &FakeHome, rel: &str) -> Inventory {
    open(home).inventory(Scope::Project(home.join(rel)))
}

fn entry<'a>(inventory: &'a Inventory, name: &str, harness: Harness) -> &'a HarnessEntry {
    inventory
        .all_skills()
        .find(|item| item.name == name)
        .unwrap_or_else(|| panic!("no skill {name}"))
        .entry(harness)
        .unwrap_or_else(|| panic!("{harness} doesn't see {name}"))
}

#[test]
fn a_project_inventory_says_which_project_it_is_for() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::ACME_WEB);

    assert_eq!(inventory.scope, Scope::Project(home.join(names::ACME_WEB)));
    assert_eq!(
        inventory.harnesses,
        [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode]
    );
}

#[test]
fn a_skill_with_no_project_setting_follows_everywhere() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::ACME_WEB);

    // Off everywhere in Claude Code, and acme-web says nothing about it.
    let legacy = entry(&inventory, "legacy-deploy", Harness::ClaudeCode);
    assert_eq!(legacy.state, State::Off);
    let setting = legacy.project.as_ref().expect("a project setting");
    assert_eq!(setting.everywhere, State::Off);
    assert_eq!(setting.set_here, None);
    assert_eq!(
        setting.switch,
        ProjectSwitch::Saves {
            sharing: Sharing::JustMe,
            choices: vec![Sharing::JustMe, Sharing::SharedViaGit],
        }
    );
}

#[test]
fn claude_codes_local_settings_are_a_just_me_exception() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::ACME_WEB);

    // On everywhere, off in acme-web's settings.local.json.
    let notes = entry(&inventory, "release-notes", Harness::ClaudeCode);
    assert_eq!(notes.state, State::Off);
    let setting = notes.project.as_ref().unwrap();
    assert_eq!(setting.everywhere, State::On);
    assert_eq!(setting.set_here, Some(Sharing::JustMe));
}

#[test]
fn claude_codes_shared_project_settings_are_a_shared_via_git_exception() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::ACME_WEB);

    let sql = entry(&inventory, "sql-formatter", Harness::ClaudeCode);
    assert_eq!(sql.state, State::On);
    assert_eq!(
        sql.project.as_ref().unwrap().set_here,
        Some(Sharing::SharedViaGit)
    );
}

#[test]
fn the_just_me_setting_wins_over_the_shared_one() {
    let home = FakeHome::machine();
    home.write(
        "code/acme-web/.claude/settings.local.json",
        "{ \"skillOverrides\": { \"sql-formatter\": \"off\" } }\n",
    );

    let inventory = in_project(&home, names::ACME_WEB);

    let sql = entry(&inventory, "sql-formatter", Harness::ClaudeCode);
    assert_eq!(sql.state, State::Off);
    assert_eq!(
        sql.project.as_ref().unwrap().set_here,
        Some(Sharing::JustMe)
    );
}

#[test]
fn everywhere_the_project_settings_change_nothing() {
    let home = FakeHome::machine();

    let inventory = open(&home).inventory(Scope::Global);

    let notes = entry(&inventory, "release-notes", Harness::ClaudeCode);
    assert_eq!(notes.state, State::On);
    assert_eq!(notes.project, None);
    assert!(
        inventory
            .all_skills()
            .all(|item| item.name != "acme-release")
    );
}

#[test]
fn the_projects_own_skills_are_a_group_of_their_own() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::ACME_WEB);

    let groups: Vec<_> = inventory
        .skills
        .iter()
        .filter(|g| g.source == Source::Project)
        .collect();
    assert_eq!(groups.len(), 2, "one per folder");
    assert_eq!(inventory.skills[0].source, Source::Project, "shown first");
    let release = inventory
        .all_skills()
        .find(|i| i.name == names::ACME_WEB_CLAUDE_SKILL)
        .expect("acme-release");
    // Claude Code and OpenCode read the project's .claude/skills.
    assert!(release.entry(Harness::ClaudeCode).is_some());
    assert!(release.entry(Harness::OpenCode).is_some());
    assert!(release.entry(Harness::Codex).is_none());
    let lint = inventory
        .all_skills()
        .find(|i| i.name == names::ACME_WEB_AGENTS_SKILL)
        .expect("acme-lint");
    // Codex and OpenCode read the project's .agents/skills.
    assert!(lint.entry(Harness::Codex).is_some());
    assert!(lint.entry(Harness::OpenCode).is_some());
    assert!(lint.entry(Harness::ClaudeCode).is_none());
}

#[test]
fn codex_cannot_switch_a_skill_it_sees_everywhere_for_one_project() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::ACME_WEB);

    let notes = entry(&inventory, "release-notes", Harness::Codex);
    let setting = notes.project.as_ref().unwrap();
    assert_eq!(setting.set_here, None);
    assert_eq!(
        setting.switch,
        ProjectSwitch::NotPossible {
            reason: NotPossible::CodexSwitchesAreEverywhere
        }
    );
    // A Project's .codex/config.toml can't turn it off: Codex ignores it.
    home.write(
        "code/acme-web/.codex/config.toml",
        "[[skills.config]]\nname = \"release-notes\"\nenabled = false\n",
    );
    let inventory = in_project(&home, names::ACME_WEB);
    assert_eq!(
        entry(&inventory, "release-notes", Harness::Codex).state,
        State::On
    );
}

#[test]
fn codex_switches_a_project_skill_just_for_me_by_its_path() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::ACME_WEB);
    let lint = entry(&inventory, names::ACME_WEB_AGENTS_SKILL, Harness::Codex);
    assert_eq!(lint.state, State::On);
    assert_eq!(
        lint.project.as_ref().unwrap().switch,
        ProjectSwitch::Saves {
            sharing: Sharing::JustMe,
            choices: vec![Sharing::JustMe],
        }
    );

    let config = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    home.write(
        ".codex/config.toml",
        &format!(
            "{config}\n[[skills.config]]\npath = \"{}\"\nenabled = false\n",
            home.join("code/acme-web/.agents/skills/acme-lint/SKILL.md")
                .display()
                .to_string()
                .replace('\\', "\\\\")
        ),
    );
    let inventory = in_project(&home, names::ACME_WEB);
    let lint = entry(&inventory, names::ACME_WEB_AGENTS_SKILL, Harness::Codex);
    assert_eq!(lint.state, State::Off);
    let setting = lint.project.as_ref().unwrap();
    assert_eq!(setting.set_here, Some(Sharing::JustMe));
    assert_eq!(setting.everywhere, State::On);
}

#[test]
fn opencode_project_rules_are_a_shared_via_git_exception() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::NOTES_CLI);

    let csv = entry(&inventory, "csv-wrangler", Harness::OpenCode);
    assert_eq!(csv.state, State::Off);
    let setting = csv.project.as_ref().unwrap();
    assert_eq!(setting.everywhere, State::On);
    assert_eq!(setting.set_here, Some(Sharing::SharedViaGit));
    assert_eq!(
        setting.switch,
        ProjectSwitch::Saves {
            sharing: Sharing::SharedViaGit,
            choices: vec![Sharing::SharedViaGit],
        }
    );
    // Everywhere else it's still on.
    let acme = in_project(&home, names::ACME_WEB);
    assert_eq!(
        entry(&acme, "csv-wrangler", Harness::OpenCode).state,
        State::On
    );
}

#[test]
fn plugin_skills_stay_managed_elsewhere_in_a_project() {
    let home = FakeHome::machine();

    let inventory = in_project(&home, names::ACME_WEB);

    let commit = entry(&inventory, "write-commit", Harness::ClaudeCode);
    assert_eq!(commit.project, None);
}

#[test]
fn a_project_settings_file_that_is_not_valid_is_reported() {
    let home = FakeHome::machine();
    home.write("code/notes-cli/.claude/settings.json", "{ not json");

    let inventory = in_project(&home, names::NOTES_CLI);

    assert!(
        inventory
            .problems
            .iter()
            .any(|p| format!("{p:?}").contains("notes-cli")),
        "{:?}",
        inventory.problems
    );
}
