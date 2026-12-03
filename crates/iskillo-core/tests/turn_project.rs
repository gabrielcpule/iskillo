//! Turning Skills on and off in a Project, and "Use Everywhere setting":
//! Just me where the Harness has it (Claude Code's settings.local.json, a
//! Codex path rule for a Project Skill), Shared via git when asked for or when
//! it's the only way (OpenCode). Every write target round-trips to the exact
//! bytes and undoes exactly.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::{Change, Environment, Harness, Iskillo, Plan, Sharing, TurnError};
use iskillo_testkit::{FakeHome, names};
use std::fs;

const ACME_LOCAL: &str = "code/acme-web/.claude/settings.local.json";
const ACME_SHARED: &str = "code/acme-web/.claude/settings.json";
const NOTES_OPENCODE: &str = "code/notes-cli/opencode.jsonc";
const CODEX: &str = ".codex/config.toml";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn project(home: &FakeHome, rel: &str) -> Scope {
    Scope::Project(home.join(rel))
}

fn plan(
    iskillo: &Iskillo,
    home: &FakeHome,
    rel: &str,
    skill: &str,
    harness: Harness,
    on: bool,
) -> Plan {
    // OpenCode saves a Project setting only Shared via git, which the user
    // chooses (ADR 0006).
    let planned = match harness {
        Harness::OpenCode => iskillo.plan_turn_as(
            skill,
            harness,
            project(home, rel),
            on,
            Sharing::SharedViaGit,
        ),
        _ => iskillo.plan_turn(skill, harness, project(home, rel), on),
    };
    planned.unwrap_or_else(|e| panic!("planning {skill} in {harness}: {e}"))
}

fn turn(
    iskillo: &Iskillo,
    home: &FakeHome,
    rel: &str,
    skill: &str,
    harness: Harness,
    on: bool,
) -> u64 {
    let plan = plan(iskillo, home, rel, skill, harness, on);
    iskillo.apply(&plan).expect("applies").id
}

fn state(iskillo: &Iskillo, home: &FakeHome, rel: &str, skill: &str, harness: Harness) -> State {
    iskillo
        .inventory(project(home, rel))
        .all_skills()
        .find(|item| item.name == skill)
        .and_then(|item| item.entry(harness))
        .unwrap_or_else(|| panic!("no {harness} entry for {skill}"))
        .state
}

// --- Claude Code, Just me ---------------------------------------------------

#[test]
fn turning_off_in_a_project_writes_claude_codes_local_settings_just_for_me() {
    let home = FakeHome::machine();
    let shared = read(&home, ACME_SHARED);
    let user = read(&home, ".claude/settings.json");
    let iskillo = open(&home);

    let plan = plan(
        &iskillo,
        &home,
        names::ACME_WEB,
        "csv-wrangler",
        Harness::ClaudeCode,
        false,
    );

    assert_eq!(
        plan.summary,
        "Turn off csv-wrangler in Claude Code in acme-web, just for you."
    );
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].sharing, Some(Sharing::JustMe));
    assert_eq!(plan.steps[0].file.path, home.join(ACME_LOCAL));
    assert_eq!(
        plan.steps[0].project.as_ref().map(|p| p.path.clone()),
        Some(home.join(names::ACME_WEB))
    );
    iskillo.apply(&plan).expect("applies");

    assert_eq!(
        read(&home, ACME_LOCAL),
        r#"{
  "skillOverrides": {
    "release-notes": "off",
    "csv-wrangler": "off"
  }
}
"#
    );
    assert_eq!(
        read(&home, ACME_SHARED),
        shared,
        "teammates' file untouched"
    );
    assert_eq!(
        read(&home, ".claude/settings.json"),
        user,
        "Everywhere untouched"
    );
    assert_eq!(
        state(
            &iskillo,
            &home,
            names::ACME_WEB,
            "csv-wrangler",
            Harness::ClaudeCode
        ),
        State::Off
    );
    // Still on everywhere else.
    assert_eq!(
        state(
            &iskillo,
            &home,
            names::NOTES_CLI,
            "csv-wrangler",
            Harness::ClaudeCode
        ),
        State::On
    );
}

#[test]
fn turning_a_skill_off_and_on_again_in_a_project_leaves_the_local_file_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, ACME_LOCAL);
    let iskillo = open(&home);

    turn(
        &iskillo,
        &home,
        names::ACME_WEB,
        "csv-wrangler",
        Harness::ClaudeCode,
        false,
    );
    turn(
        &iskillo,
        &home,
        names::ACME_WEB,
        "csv-wrangler",
        Harness::ClaudeCode,
        true,
    );

    assert_eq!(read(&home, ACME_LOCAL), original);
}

#[test]
fn turning_on_a_skill_that_is_off_everywhere_writes_on_for_the_project() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    turn(
        &iskillo,
        &home,
        names::ACME_WEB,
        "legacy-deploy",
        Harness::ClaudeCode,
        true,
    );

    assert!(read(&home, ACME_LOCAL).contains("\"legacy-deploy\": \"on\""));
    assert_eq!(
        state(
            &iskillo,
            &home,
            names::ACME_WEB,
            "legacy-deploy",
            Harness::ClaudeCode
        ),
        State::On
    );
    assert_eq!(
        state(
            &iskillo,
            &home,
            names::NOTES_CLI,
            "legacy-deploy",
            Harness::ClaudeCode
        ),
        State::Off
    );
}

#[test]
fn the_local_settings_file_is_created_when_the_project_has_none_and_undo_removes_it() {
    let home = FakeHome::machine();
    let local = "code/notes-cli/.claude/settings.local.json";
    let iskillo = open(&home);

    let id = turn(
        &iskillo,
        &home,
        names::NOTES_CLI,
        "meeting-notes",
        Harness::ClaudeCode,
        false,
    );

    assert_eq!(
        read(&home, local),
        "{\n  \"skillOverrides\": {\n    \"meeting-notes\": \"off\"\n  }\n}\n"
    );
    iskillo.undo(id).expect("undoes");
    assert!(!home.join(local).exists());
}

#[test]
fn undo_of_a_just_me_change_restores_the_exact_bytes() {
    let home = FakeHome::machine();
    let original = read(&home, ACME_LOCAL);
    let iskillo = open(&home);

    let id = turn(
        &iskillo,
        &home,
        names::ACME_WEB,
        "release-notes",
        Harness::ClaudeCode,
        true,
    );
    assert_eq!(read(&home, ACME_LOCAL), "{\n  \"skillOverrides\": {}\n}\n");
    let undone = iskillo.undo(id).expect("undoes");

    assert!(undone.undone_at.is_some());
    assert_eq!(read(&home, ACME_LOCAL), original);
}

// --- Claude Code, Shared via git ---------------------------------------------

#[test]
fn shared_via_git_writes_the_projects_committed_settings() {
    let home = FakeHome::machine();
    let original = read(&home, ACME_SHARED);
    let local = read(&home, ACME_LOCAL);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_as(
            "csv-wrangler",
            Harness::ClaudeCode,
            project(&home, names::ACME_WEB),
            false,
            Sharing::SharedViaGit,
        )
        .expect("plans");
    assert_eq!(
        plan.summary,
        "Turn off csv-wrangler in Claude Code in acme-web, shared via git."
    );
    assert_eq!(plan.steps[0].sharing, Some(Sharing::SharedViaGit));
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        read(&home, ACME_SHARED),
        "{\n  \"skillOverrides\": {\n    \"sql-formatter\": \"on\",\n    \"csv-wrangler\": \"off\"\n  },\n  \"enabledPlugins\": {\n    \"release-bot@acme-tools\": true\n  }\n}\n"
    );
    assert_eq!(read(&home, ACME_LOCAL), local);
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, ACME_SHARED), original);
}

#[test]
fn shared_via_git_off_and_on_again_leaves_the_committed_file_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, ACME_SHARED);
    let iskillo = open(&home);
    let scope = || project(&home, names::ACME_WEB);

    // chart-maker is off everywhere, so it starts off here.
    let on = iskillo
        .plan_turn_as(
            "chart-maker",
            Harness::ClaudeCode,
            scope(),
            true,
            Sharing::SharedViaGit,
        )
        .expect("plans on");
    iskillo.apply(&on).expect("applies");
    assert!(read(&home, ACME_SHARED).contains("\"chart-maker\": \"on\""));
    let off = iskillo
        .plan_turn_as(
            "chart-maker",
            Harness::ClaudeCode,
            scope(),
            false,
            Sharing::SharedViaGit,
        )
        .expect("plans off");
    iskillo.apply(&off).expect("applies");

    assert_eq!(read(&home, ACME_SHARED), original);
}

#[test]
fn a_shared_change_also_drops_the_just_me_value_that_would_win_over_it() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_as(
            "release-notes",
            Harness::ClaudeCode,
            project(&home, names::ACME_WEB),
            true,
            Sharing::SharedViaGit,
        )
        .expect("plans");
    iskillo.apply(&plan).expect("applies");

    assert_eq!(
        state(
            &iskillo,
            &home,
            names::ACME_WEB,
            "release-notes",
            Harness::ClaudeCode
        ),
        State::On
    );
    assert!(!read(&home, ACME_LOCAL).contains("release-notes"));
}

// --- Codex --------------------------------------------------------------------

#[test]
fn codex_turns_a_project_skill_off_just_for_me_in_the_users_config() {
    let home = FakeHome::machine();
    let original = read(&home, CODEX);
    let iskillo = open(&home);

    let plan = plan(
        &iskillo,
        &home,
        names::ACME_WEB,
        names::ACME_WEB_AGENTS_SKILL,
        Harness::Codex,
        false,
    );
    assert_eq!(plan.steps[0].sharing, Some(Sharing::JustMe));
    assert_eq!(plan.steps[0].file.path, home.join(CODEX));
    let id = iskillo.apply(&plan).expect("applies").id;

    let written = read(&home, CODEX);
    assert!(
        written.starts_with(&original),
        "appended, the rest untouched"
    );
    assert!(written.contains("acme-lint"));
    assert!(written.ends_with("enabled = false\n"));
    assert_eq!(
        state(
            &iskillo,
            &home,
            names::ACME_WEB,
            names::ACME_WEB_AGENTS_SKILL,
            Harness::Codex
        ),
        State::Off
    );
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, CODEX), original);
}

#[test]
fn codex_project_skill_off_and_on_again_leaves_config_toml_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, CODEX);
    let iskillo = open(&home);

    turn(
        &iskillo,
        &home,
        names::ACME_WEB,
        names::ACME_WEB_AGENTS_SKILL,
        Harness::Codex,
        false,
    );
    turn(
        &iskillo,
        &home,
        names::ACME_WEB,
        names::ACME_WEB_AGENTS_SKILL,
        Harness::Codex,
        true,
    );

    assert_eq!(read(&home, CODEX), original);
}

#[test]
fn codex_cannot_switch_a_skill_it_sees_everywhere_for_one_project() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn(
            "release-notes",
            Harness::Codex,
            project(&home, names::ACME_WEB),
            false,
        )
        .expect_err("refused");

    assert_eq!(
        error,
        TurnError::NotForOneProject {
            item: "release-notes".to_owned(),
            harness: Harness::Codex
        }
    );
}

#[test]
fn codex_has_no_shared_via_git_skill_setting() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn_as(
            names::ACME_WEB_AGENTS_SKILL,
            Harness::Codex,
            project(&home, names::ACME_WEB),
            false,
            Sharing::SharedViaGit,
        )
        .expect_err("refused");

    assert_eq!(
        error,
        TurnError::SharingNotPossible {
            harness: Harness::Codex,
            sharing: Sharing::SharedViaGit
        }
    );
}

// --- OpenCode -----------------------------------------------------------------

#[test]
fn opencode_project_changes_are_shared_via_git_in_the_projects_settings() {
    let home = FakeHome::machine();
    let global = read(&home, ".config/opencode/opencode.jsonc");
    let iskillo = open(&home);

    let plan = plan(
        &iskillo,
        &home,
        names::NOTES_CLI,
        "chart-maker",
        Harness::OpenCode,
        false,
    );
    assert_eq!(plan.steps[0].sharing, Some(Sharing::SharedViaGit));
    assert_eq!(
        plan.summary,
        "Turn off chart-maker in OpenCode in notes-cli, shared via git."
    );
    iskillo.apply(&plan).expect("applies");

    assert_eq!(
        read(&home, NOTES_OPENCODE),
        r#"{
  // Team settings for notes-cli.
  "$schema": "https://opencode.ai/config.json",
  "mcp": {
    "servers": {
      "notes-db": { "type": "local", "command": ["notes-db-mcp", "--readonly"] },
    },
  },
  "permissions": [
    { "action": "skill", "resource": "csv-wrangler", "effect": "deny" }, // not here
    {
      "action": "skill",
      "resource": "chart-maker",
      "effect": "deny",
    },
  ],
}
"#
    );
    assert_eq!(read(&home, ".config/opencode/opencode.jsonc"), global);
    assert_eq!(
        state(
            &iskillo,
            &home,
            names::NOTES_CLI,
            "chart-maker",
            Harness::OpenCode
        ),
        State::Off
    );
}

#[test]
fn opencode_project_off_and_on_again_leaves_the_file_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, NOTES_OPENCODE);
    let iskillo = open(&home);

    turn(
        &iskillo,
        &home,
        names::NOTES_CLI,
        "chart-maker",
        Harness::OpenCode,
        false,
    );
    turn(
        &iskillo,
        &home,
        names::NOTES_CLI,
        "chart-maker",
        Harness::OpenCode,
        true,
    );
    // Over a global deny, too: on writes an allow, off removes it.
    turn(
        &iskillo,
        &home,
        names::NOTES_CLI,
        "legacy-deploy",
        Harness::OpenCode,
        true,
    );
    assert!(read(&home, NOTES_OPENCODE).contains("\"effect\": \"allow\""));
    turn(
        &iskillo,
        &home,
        names::NOTES_CLI,
        "legacy-deploy",
        Harness::OpenCode,
        false,
    );

    assert_eq!(read(&home, NOTES_OPENCODE), original);
}

#[test]
fn opencode_creates_the_projects_opencode_json_and_undo_removes_it() {
    let home = FakeHome::machine();
    let file = "code/acme-web/opencode.json";
    let iskillo = open(&home);

    let id = turn(
        &iskillo,
        &home,
        names::ACME_WEB,
        "chart-maker",
        Harness::OpenCode,
        false,
    );

    assert!(read(&home, file).contains("\"resource\": \"chart-maker\""));
    assert_eq!(
        state(
            &iskillo,
            &home,
            names::ACME_WEB,
            "chart-maker",
            Harness::OpenCode
        ),
        State::Off
    );
    iskillo.undo(id).expect("undoes");
    assert!(!home.join(file).exists());
}

#[test]
fn opencode_has_no_just_me_project_setting() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn_as(
            "chart-maker",
            Harness::OpenCode,
            project(&home, names::NOTES_CLI),
            false,
            Sharing::JustMe,
        )
        .expect_err("refused");

    assert_eq!(
        error,
        TurnError::SharingNotPossible {
            harness: Harness::OpenCode,
            sharing: Sharing::JustMe
        }
    );
    assert!(error.to_string().contains("no Just me"));
}

// --- Use Everywhere setting ---------------------------------------------------

#[test]
fn use_everywhere_drops_a_just_me_setting_and_undo_puts_it_back() {
    let home = FakeHome::machine();
    let original = read(&home, ACME_LOCAL);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_use_everywhere(
            "release-notes",
            Harness::ClaudeCode,
            project(&home, names::ACME_WEB),
        )
        .expect("plans");
    assert_eq!(
        plan.summary,
        "Use the Everywhere setting for release-notes in Claude Code in acme-web."
    );
    assert_eq!(
        plan.steps[0].change,
        Change::UseEverywhere {
            item: "release-notes".to_owned()
        }
    );
    assert_eq!(plan.steps[0].sharing, Some(Sharing::JustMe));
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(read(&home, ACME_LOCAL), "{\n  \"skillOverrides\": {}\n}\n");
    let inventory = iskillo.inventory(project(&home, names::ACME_WEB));
    let entry = inventory
        .all_skills()
        .find(|i| i.name == "release-notes")
        .and_then(|i| i.entry(Harness::ClaudeCode))
        .unwrap();
    assert_eq!(entry.state, State::On);
    assert_eq!(entry.project.as_ref().unwrap().set_here, None);

    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, ACME_LOCAL), original);
}

#[test]
fn use_everywhere_drops_a_shared_setting_and_says_it_is_shared() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let plan = iskillo
        .plan_use_everywhere_shared(
            "sql-formatter",
            Harness::ClaudeCode,
            project(&home, names::ACME_WEB),
        )
        .expect("plans");

    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].sharing, Some(Sharing::SharedViaGit));
    assert_eq!(plan.steps[0].file.path, home.join(ACME_SHARED));
}

#[test]
fn use_everywhere_drops_opencodes_project_rule() {
    let home = FakeHome::machine();
    let original = read(&home, NOTES_OPENCODE);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_use_everywhere_shared(
            "csv-wrangler",
            Harness::OpenCode,
            project(&home, names::NOTES_CLI),
        )
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    assert!(!read(&home, NOTES_OPENCODE).contains("csv-wrangler"));
    assert_eq!(
        state(
            &iskillo,
            &home,
            names::NOTES_CLI,
            "csv-wrangler",
            Harness::OpenCode
        ),
        State::On
    );
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, NOTES_OPENCODE), original);
}

#[test]
fn use_everywhere_drops_codexs_path_rule_for_a_project_skill() {
    let home = FakeHome::machine();
    let original = read(&home, CODEX);
    let iskillo = open(&home);
    turn(
        &iskillo,
        &home,
        names::ACME_WEB,
        names::ACME_WEB_AGENTS_SKILL,
        Harness::Codex,
        false,
    );

    let plan = iskillo
        .plan_use_everywhere(
            names::ACME_WEB_AGENTS_SKILL,
            Harness::Codex,
            project(&home, names::ACME_WEB),
        )
        .expect("plans");
    iskillo.apply(&plan).expect("applies");

    assert_eq!(read(&home, CODEX), original);
}

#[test]
fn use_everywhere_is_refused_where_there_is_nothing_to_drop() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let follows = iskillo.plan_use_everywhere(
        "csv-wrangler",
        Harness::ClaudeCode,
        project(&home, names::ACME_WEB),
    );
    let everywhere =
        iskillo.plan_use_everywhere("csv-wrangler", Harness::ClaudeCode, Scope::Global);

    assert_eq!(
        follows,
        Err(TurnError::NotSetHere {
            item: "csv-wrangler".to_owned(),
            harness: Harness::ClaudeCode
        })
    );
    assert_eq!(everywhere, Err(TurnError::NotInAProject));
}

#[test]
fn an_everywhere_change_still_carries_no_sharing_and_no_project() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");

    assert_eq!(plan.steps[0].sharing, None);
    assert_eq!(plan.steps[0].project, None);
}

// --- Outside edits --------------------------------------------------------------

#[test]
fn a_projects_settings_files_and_skills_folders_are_watched() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let watched: Vec<_> = iskillo
        .watched_paths_in(&home.join(names::ACME_WEB))
        .into_iter()
        .map(|w| w.path.path)
        .collect();

    for rel in [
        ACME_SHARED,
        ACME_LOCAL,
        "code/acme-web/opencode.json",
        "code/acme-web/.opencode/opencode.jsonc",
        "code/acme-web/.claude/skills",
        "code/acme-web/.agents/skills",
        "code/acme-web/.opencode/skills",
    ] {
        assert!(watched.contains(&home.join(rel)), "{rel} in {watched:?}");
    }
    assert!(
        !watched.contains(&home.join(names::ACME_WEB)),
        "never the whole project"
    );
}

#[test]
fn a_project_change_is_planned_again_when_its_file_was_edited_elsewhere_meanwhile() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let scope = || project(&home, names::ACME_WEB);
    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, scope(), false)
        .expect("plans");
    // Claude Code saves a permission to the same Just-me file meanwhile.
    home.write(
        ACME_LOCAL,
        "{\n  \"permissions\": { \"allow\": [\"Bash(ls)\"] },\n  \"skillOverrides\": {\n    \"release-notes\": \"off\"\n  }\n}\n",
    );

    iskillo
        .apply_replanning(&plan, |iskillo| {
            iskillo.plan_turn("csv-wrangler", Harness::ClaudeCode, scope(), false)
        })
        .expect("applies the plan made again");

    let written = read(&home, ACME_LOCAL);
    assert!(
        written.contains("Bash(ls)"),
        "the outside edit stays: {written}"
    );
    assert!(written.contains("\"csv-wrangler\": \"off\""), "{written}");
}
