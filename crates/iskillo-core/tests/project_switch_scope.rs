//! What the review of the merged writers found about Project switches (#57):
//! a switch never reaches further than it says (Codex, a repository-wide
//! Just-me file), never reports a change it didn't make (the older Just-me
//! file beside a Project, a plan with no edits), and never writes a file the
//! team shares without the user choosing that. Every change undoes byte for
//! byte.

// Only for the tests Windows doesn't run (the Just-me file beside the Project).
#[cfg(not(windows))]
use iskillo_core::PlanNote;
use iskillo_core::inventory::{NotPossible, ProjectSwitch, Scope, State};
use iskillo_core::mcp::McpTurnError;
use iskillo_core::plugins::PluginTurnError;
use iskillo_core::{Environment, Harness, Iskillo, Sharing, TurnError};
use iskillo_testkit::{FakeHome, LinkTarget, names};
use std::fs;

const CODEX: &str = ".codex/config.toml";
#[cfg(not(windows))]
const ACME_LOCAL: &str = "code/acme-web/.claude/settings.local.json";
/// A Project in a subfolder of acme-web's repository.
#[cfg(not(windows))]
const SITE: &str = "code/acme-web/packages/site";
/// The older Just-me file beside it, which Claude Code still reads under the
/// repository root's.
#[cfg(not(windows))]
const SITE_BESIDE: &str = "code/acme-web/packages/site/.claude/settings.local.json";
const NOTES_OPENCODE: &str = "code/notes-cli/opencode.jsonc";
const OPENCODE: &str = ".config/opencode/opencode.jsonc";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn project(home: &FakeHome, rel: &str) -> Scope {
    Scope::Project(home.join(rel))
}

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: {name} for tests.\n---\n\n# {name}\n")
}

fn entry_state(
    iskillo: &Iskillo,
    scope: Scope,
    skill: &str,
    harness: Harness,
) -> (State, Option<ProjectSwitch>) {
    let inventory = iskillo.inventory(scope);
    let entry = inventory
        .all_skills()
        .find(|item| item.name == skill)
        .and_then(|item| item.entry(harness))
        .unwrap_or_else(|| panic!("no {harness} entry for {skill}"))
        .clone();
    (entry.state, entry.project.map(|p| p.switch))
}

fn state(iskillo: &Iskillo, scope: Scope, skill: &str, harness: Harness) -> State {
    entry_state(iskillo, scope, skill, harness).0
}

// --- 1. Codex: "just this project" only for what only the Project shows -------

/// A Skill whose real files sit in the Project but which Codex loads
/// everywhere, through a link in `~/.agents/skills`: a path rule for it would
/// turn it off everywhere, so it has no switch for one Project.
#[test]
fn codex_offers_no_project_switch_for_a_skill_it_also_sees_outside_the_project() {
    let home = FakeHome::machine();
    home.write("code/acme-web/tools/linted/SKILL.md", &skill_md("linted"));
    home.link_dir(
        ".agents/skills/linted",
        LinkTarget::InHome("code/acme-web/tools/linted"),
    );
    let original = read(&home, CODEX);
    let iskillo = open(&home);
    let acme = || project(&home, names::ACME_WEB);

    let (_, switch) = entry_state(&iskillo, acme(), "linted", Harness::Codex);
    let refused = iskillo.plan_turn("linted", Harness::Codex, acme(), false);

    assert_eq!(
        switch,
        Some(ProjectSwitch::NotPossible {
            reason: NotPossible::CodexSwitchesAreEverywhere
        })
    );
    assert_eq!(
        refused,
        Err(TurnError::NotForOneProject {
            item: "linted".to_owned(),
            harness: Harness::Codex
        })
    );
    assert_eq!(read(&home, CODEX), original);
    assert_eq!(
        state(&iskillo, Scope::Global, "linted", Harness::Codex),
        State::On
    );
}

/// Two Projects whose `.agents/skills/team-style` link to the same folder
/// outside them: a path rule is keyed by that folder, so it would reach both.
#[test]
fn codex_offers_no_project_switch_for_a_skill_whose_files_are_outside_the_project() {
    let home = FakeHome::machine();
    home.write("shared/team-style/SKILL.md", &skill_md("team-style"));
    for project in [names::ACME_WEB, names::NOTES_CLI] {
        home.link_dir(
            &format!("{project}/.agents/skills/team-style"),
            LinkTarget::InHome("shared/team-style"),
        );
    }
    let original = read(&home, CODEX);
    let iskillo = open(&home);
    let acme = || project(&home, names::ACME_WEB);

    let (_, switch) = entry_state(&iskillo, acme(), "team-style", Harness::Codex);
    let refused = iskillo.plan_turn("team-style", Harness::Codex, acme(), false);

    assert_eq!(
        switch,
        Some(ProjectSwitch::NotPossible {
            reason: NotPossible::CodexSwitchesAreEverywhere
        })
    );
    assert_eq!(
        refused,
        Err(TurnError::NotForOneProject {
            item: "team-style".to_owned(),
            harness: Harness::Codex
        })
    );
    assert_eq!(read(&home, CODEX), original);
}

/// The Skill's files are in acme-web, but notes-cli (a known Project) links
/// to them: a path rule for acme-web would turn it off in notes-cli too.
#[test]
fn codex_refuses_a_project_switch_another_known_project_would_follow() {
    let home = FakeHome::machine();
    home.link_dir(
        "code/notes-cli/.agents/skills/acme-lint",
        LinkTarget::InHome("code/acme-web/.agents/skills/acme-lint"),
    );
    let original = read(&home, CODEX);
    let iskillo = open(&home);
    let acme = || project(&home, names::ACME_WEB);

    let refused = iskillo.plan_turn(names::ACME_WEB_AGENTS_SKILL, Harness::Codex, acme(), false);

    assert_eq!(
        refused,
        Err(TurnError::AlsoInProject {
            item: names::ACME_WEB_AGENTS_SKILL.to_owned(),
            harness: Harness::Codex,
            project: "notes-cli".to_owned(),
        })
    );
    let words = refused.unwrap_err().to_string();
    assert!(words.contains("notes-cli"), "{words}");
    assert_eq!(read(&home, CODEX), original);
    assert_eq!(
        state(
            &iskillo,
            project(&home, names::NOTES_CLI),
            names::ACME_WEB_AGENTS_SKILL,
            Harness::Codex
        ),
        State::On
    );
}

// --- 2. Claude Code: the older Just-me file beside the Project -----------------

/// acme-web's repository with a subfolder Project whose own older Just-me
/// file holds `beside`.
#[cfg(not(windows))]
fn site_home(beside: &str) -> FakeHome {
    let home = FakeHome::machine();
    home.write(SITE_BESIDE, beside);
    home.write("code/acme-web/packages/site/README.md", "# site\n");
    home
}

#[test]
#[cfg(not(windows))] // Windows keeps the Just-me file beside the Project.
fn turning_on_a_skill_the_older_beside_file_turns_off_changes_it() {
    let beside = "{\n  \"skillOverrides\": {\n    \"csv-wrangler\": \"off\"\n  }\n}\n";
    let home = site_home(beside);
    let root = read(&home, ACME_LOCAL);
    let iskillo = open(&home);
    let site = || project(&home, SITE);
    assert_eq!(
        state(&iskillo, site(), "csv-wrangler", Harness::ClaudeCode),
        State::Off
    );

    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, site(), true)
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        state(&iskillo, site(), "csv-wrangler", Harness::ClaudeCode),
        State::On
    );
    assert_eq!(read(&home, ACME_LOCAL), root, "the repository's file stays");
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, SITE_BESIDE), beside);
    assert_eq!(read(&home, ACME_LOCAL), root);
}

/// With no Just-me file at the repository root, the change used to fail on
/// an empty file iskillo planned to write.
#[test]
#[cfg(not(windows))]
fn turning_on_works_when_the_repository_root_has_no_just_me_file() {
    let beside = "{\n  \"skillOverrides\": {\n    \"csv-wrangler\": \"off\"\n  }\n}\n";
    let home = site_home(beside);
    fs::remove_file(home.join(ACME_LOCAL)).unwrap();
    let iskillo = open(&home);
    let site = || project(&home, SITE);

    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, site(), true)
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        state(&iskillo, site(), "csv-wrangler", Harness::ClaudeCode),
        State::On
    );
    assert!(!home.join(ACME_LOCAL).exists(), "no empty file left behind");
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, SITE_BESIDE), beside);
}

/// Turning off a Skill the beside file turns on (over an Everywhere off).
#[test]
#[cfg(not(windows))]
fn turning_off_a_skill_the_older_beside_file_turns_on_changes_it() {
    let beside = "{\n  \"skillOverrides\": {\n    \"legacy-deploy\": \"on\"\n  }\n}\n";
    let home = site_home(beside);
    let root = read(&home, ACME_LOCAL);
    let iskillo = open(&home);
    let site = || project(&home, SITE);
    assert_eq!(
        state(&iskillo, site(), "legacy-deploy", Harness::ClaudeCode),
        State::On
    );

    let id = iskillo
        .apply(
            &iskillo
                .plan_turn("legacy-deploy", Harness::ClaudeCode, site(), false)
                .expect("plans"),
        )
        .expect("applies")
        .id;

    assert_eq!(
        state(&iskillo, site(), "legacy-deploy", Harness::ClaudeCode),
        State::Off
    );
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, SITE_BESIDE), beside);
    assert_eq!(read(&home, ACME_LOCAL), root);
}

#[test]
#[cfg(not(windows))]
fn use_everywhere_drops_the_older_beside_files_setting() {
    let beside = "{\n  \"skillOverrides\": {\n    \"csv-wrangler\": \"off\"\n  }\n}\n";
    let home = site_home(beside);
    let iskillo = open(&home);
    let site = || project(&home, SITE);

    let plan = iskillo
        .plan_use_everywhere("csv-wrangler", Harness::ClaudeCode, site())
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        state(&iskillo, site(), "csv-wrangler", Harness::ClaudeCode),
        State::On
    );
    assert!(!read(&home, SITE_BESIDE).contains("csv-wrangler"));
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, SITE_BESIDE), beside);
}

/// Saving for the team drops the older Just-me value too, which would win.
#[test]
#[cfg(not(windows))]
fn shared_via_git_also_drops_the_older_beside_files_setting() {
    let beside = "{\n  \"skillOverrides\": {\n    \"csv-wrangler\": \"off\"\n  }\n}\n";
    let home = site_home(beside);
    let iskillo = open(&home);
    let site = || project(&home, SITE);

    let plan = iskillo
        .plan_turn_as(
            "csv-wrangler",
            Harness::ClaudeCode,
            site(),
            true,
            Sharing::SharedViaGit,
        )
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        state(&iskillo, site(), "csv-wrangler", Harness::ClaudeCode),
        State::On
    );
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, SITE_BESIDE), beside);
}

// --- 3. Nothing reports success without a change -------------------------------

/// OpenCode turns `docs` off with an entry beside its definition; turning
/// it on in the file that defines it would change nothing there.
#[test]
fn an_mcp_switch_that_would_change_nothing_is_refused() {
    let home = FakeHome::machine();
    let text = "{\n  \"mcp\": {\n    \"servers\": {\n      \"docs\": { \"type\": \"remote\", \"url\": \"https://docs.example.com/mcp\" },\n    },\n    \"docs\": { \"enabled\": false },\n  },\n}\n";
    home.write(OPENCODE, text);
    let iskillo = open(&home);

    let refused = iskillo.plan_mcp_turn("docs", Harness::OpenCode, Scope::Global, true);

    assert_eq!(
        refused,
        Err(McpTurnError::NothingToChange {
            server: "docs".to_owned(),
            harness: Harness::OpenCode,
            on: true,
        })
    );
    assert_eq!(read(&home, OPENCODE), text);
}

// --- 4. No team-shared write without the user choosing it ---------------------

#[test]
fn an_opencode_project_switch_waits_for_shared_via_git_to_be_chosen() {
    let home = FakeHome::machine();
    let original = read(&home, NOTES_OPENCODE);
    let iskillo = open(&home);
    let notes = || project(&home, names::NOTES_CLI);

    let refused = iskillo.plan_turn("chart-maker", Harness::OpenCode, notes(), false);

    match &refused {
        Err(TurnError::SharedNotChosen { harness, file }) => {
            assert_eq!(*harness, Harness::OpenCode);
            assert!(file.ends_with("opencode.jsonc"), "{file}");
        }
        other => panic!("not refused: {other:?}"),
    }
    let words = refused.unwrap_err().to_string();
    assert!(words.contains("teammates"), "{words}");
    assert_eq!(read(&home, NOTES_OPENCODE), original);

    // Chosen, it's written.
    let plan = iskillo
        .plan_turn_as(
            "chart-maker",
            Harness::OpenCode,
            notes(),
            false,
            Sharing::SharedViaGit,
        )
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;
    assert_eq!(
        state(&iskillo, notes(), "chart-maker", Harness::OpenCode),
        State::Off
    );
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, NOTES_OPENCODE), original);
}

#[test]
fn a_codex_mcp_project_switch_waits_for_shared_via_git_to_be_chosen() {
    let home = FakeHome::machine();
    let rel = "code/acme-web/.codex/config.toml";
    let original = read(&home, rel);
    let iskillo = open(&home);
    let acme = || project(&home, names::ACME_WEB);

    let refused = iskillo.plan_mcp_turn("acme-search", Harness::Codex, acme(), false);

    assert!(
        matches!(&refused, Err(McpTurnError::SharedNotChosen { harness: Harness::Codex, file }) if file.ends_with("config.toml")),
        "{refused:?}"
    );
    assert_eq!(read(&home, rel), original);
    let plan = iskillo
        .plan_mcp_turn_as(
            "acme-search",
            Harness::Codex,
            acme(),
            false,
            Sharing::SharedViaGit,
        )
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, rel), original);
}

#[test]
fn an_opencode_mcp_project_switch_waits_for_shared_via_git_to_be_chosen() {
    let home = FakeHome::machine();
    let original = read(&home, NOTES_OPENCODE);
    let iskillo = open(&home);

    let refused = iskillo.plan_mcp_turn(
        "notes-db",
        Harness::OpenCode,
        project(&home, names::NOTES_CLI),
        false,
    );

    assert!(
        matches!(
            &refused,
            Err(McpTurnError::SharedNotChosen {
                harness: Harness::OpenCode,
                ..
            })
        ),
        "{refused:?}"
    );
    assert_eq!(read(&home, NOTES_OPENCODE), original);
}

#[test]
fn a_codex_plugin_project_switch_waits_for_shared_via_git_to_be_chosen() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let acme = || project(&home, names::ACME_WEB);
    let plugin = iskillo
        .plugins(acme())
        .all()
        .find(|p| {
            p.harness == Harness::Codex
                && matches!(
                    p.project.as_ref().map(|s| &s.switch),
                    Some(ProjectSwitch::Saves { .. })
                )
        })
        .cloned()
        .expect("a Codex plugin with a project switch");
    let on = plugin.state != State::On;

    let refused = iskillo.plan_turn_plugin(&plugin.id, Harness::Codex, acme(), on);

    assert!(
        matches!(
            &refused,
            Err(PluginTurnError::SharedNotChosen {
                harness: Harness::Codex,
                ..
            })
        ),
        "{refused:?}"
    );
}

/// "Use Everywhere setting" that would take a setting out of a file the team
/// shares changes teammates' setup too: it waits for the choice as well.
#[test]
fn use_everywhere_on_a_shared_file_waits_for_shared_via_git_to_be_chosen() {
    let home = FakeHome::machine();
    let original = read(&home, NOTES_OPENCODE);
    let iskillo = open(&home);
    let notes = || project(&home, names::NOTES_CLI);

    let refused = iskillo.plan_use_everywhere("csv-wrangler", Harness::OpenCode, notes());

    assert!(
        matches!(&refused, Err(TurnError::SharedNotChosen { harness: Harness::OpenCode, file }) if file.ends_with("opencode.jsonc")),
        "{refused:?}"
    );
    assert_eq!(read(&home, NOTES_OPENCODE), original);
    let plan = iskillo
        .plan_use_everywhere_shared("csv-wrangler", Harness::OpenCode, notes())
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;
    assert_eq!(
        state(&iskillo, notes(), "csv-wrangler", Harness::OpenCode),
        State::On
    );
    // Undo never asks.
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, NOTES_OPENCODE), original);
}

/// The same for Claude Code's shared `.claude/settings.json`; a Just-me
/// setting is dropped without asking.
#[test]
fn use_everywhere_asks_for_claude_codes_shared_file_but_not_its_just_me_one() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let acme = || project(&home, names::ACME_WEB);

    let shared = iskillo.plan_use_everywhere("sql-formatter", Harness::ClaudeCode, acme());
    let just_me = iskillo.plan_use_everywhere("release-notes", Harness::ClaudeCode, acme());

    assert!(
        matches!(&shared, Err(TurnError::SharedNotChosen { file, .. }) if file.ends_with("settings.json")),
        "{shared:?}"
    );
    assert!(just_me.is_ok(), "{just_me:?}");
}

// --- 5. A Just-me write that reaches the whole repository says so --------------

#[test]
#[cfg(not(windows))]
fn a_just_me_write_to_the_repositorys_file_says_it_applies_to_all_of_the_repository() {
    let home = site_home("{}\n");
    let original = read(&home, ACME_LOCAL);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn(
            "csv-wrangler",
            Harness::ClaudeCode,
            project(&home, SITE),
            false,
        )
        .expect("plans");

    assert_eq!(plan.steps[0].file.path, home.join(ACME_LOCAL));
    assert!(
        plan.summary.contains("applies to all of acme-web"),
        "{}",
        plan.summary
    );
    assert!(
        plan.notes
            .iter()
            .any(|n| matches!(n, PlanNote::AppliesToRepository { repository, .. } if repository == "acme-web")),
        "{:?}",
        plan.notes
    );
    let id = iskillo.apply(&plan).expect("applies").id;
    // A sibling Project in the same repository follows it.
    assert_eq!(
        state(
            &iskillo,
            project(&home, names::ACME_WEB),
            "csv-wrangler",
            Harness::ClaudeCode
        ),
        State::Off
    );
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, ACME_LOCAL), original);
}

/// The Project's own file, at its own root, says nothing more.
#[test]
fn a_just_me_write_to_the_projects_own_file_says_nothing_more() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn(
            "csv-wrangler",
            Harness::ClaudeCode,
            project(&home, names::ACME_WEB),
            false,
        )
        .expect("plans");

    assert_eq!(
        plan.summary,
        "Turn off csv-wrangler in Claude Code in acme-web, just for you."
    );
    assert!(plan.notes.is_empty(), "{:?}", plan.notes);
}

// --- #63: a value OpenCode fills in from {env:…} -------------------------------

#[test]
fn a_skill_switch_held_by_an_env_value_says_so_plainly() {
    let home = FakeHome::machine();
    let text = "{\n  \"permissions\": {env:PERMISSIONS},\n}\n";
    home.write(OPENCODE, text);
    let iskillo = open(&home);

    let refused = iskillo.plan_turn("chart-maker", Harness::OpenCode, Scope::Global, false);

    match &refused {
        Err(TurnError::ValueFromEnv { file }) => assert!(file.ends_with("opencode.jsonc")),
        other => panic!("not refused as an env value: {other:?}"),
    }
    let words = refused.unwrap_err().to_string();
    assert!(!words.contains("couldn't read"), "{words}");
    assert!(words.contains("{env:"), "{words}");
    assert_eq!(read(&home, OPENCODE), text);
}

#[test]
fn an_mcp_switch_held_by_an_env_value_says_so_plainly() {
    let home = FakeHome::machine();
    let text = "{\n  \"mcp\": {\n    \"servers\": {\n      \"docs\": { \"type\": \"remote\", \"url\": \"https://docs.example.com/mcp\", \"disabled\": {env:DOCS_OFF} },\n    },\n  },\n}\n";
    home.write(OPENCODE, text);
    let iskillo = open(&home);

    // `{env:DOCS_OFF}` isn't `true`, so iskillo shows it on.
    let refused = iskillo.plan_mcp_turn("docs", Harness::OpenCode, Scope::Global, false);

    match &refused {
        Err(McpTurnError::ValueFromEnv { file }) => assert!(file.ends_with("opencode.jsonc")),
        other => panic!("not refused as an env value: {other:?}"),
    }
    assert_eq!(read(&home, OPENCODE), text);
}
