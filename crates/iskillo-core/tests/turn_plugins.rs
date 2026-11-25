//! Turning Plugins on and off with each Harness's own switch (ADR 0002):
//! Claude Code's `enabledPlugins` (user, Just me and Shared via git in a
//! Project), Codex's `[plugins."<id>"] enabled` and OpenCode's `-<id>`
//! directive. Nothing is uninstalled; every write round-trips to the exact
//! bytes and undoes exactly.

use iskillo_core::inventory::{ItemKind, Scope, State};
use iskillo_core::plugins::PluginTurnError;
use iskillo_core::{Change, Environment, Harness, Iskillo, Plan, Sharing};
use iskillo_testkit::{FakeHome, names};
use std::fs;

const CLAUDE: &str = ".claude/settings.json";
const ACME_LOCAL: &str = "code/acme-web/.claude/settings.local.json";
const ACME_SHARED: &str = "code/acme-web/.claude/settings.json";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn acme(home: &FakeHome) -> Scope {
    Scope::Project(home.join(names::ACME_WEB))
}

fn plan(iskillo: &Iskillo, key: &str, harness: Harness, scope: Scope, on: bool) -> Plan {
    iskillo
        .plan_turn_plugin(key, harness, scope, on)
        .unwrap_or_else(|e| panic!("planning {key} in {harness}: {e}"))
}

fn turn(iskillo: &Iskillo, key: &str, harness: Harness, scope: Scope, on: bool) -> u64 {
    let plan = plan(iskillo, key, harness, scope, on);
    iskillo.apply(&plan).expect("applies").id
}

fn state(iskillo: &Iskillo, key: &str, harness: Harness, scope: Scope) -> State {
    iskillo
        .plugins(scope)
        .all()
        .find(|p| p.key == key && p.harness == harness)
        .unwrap_or_else(|| panic!("no {harness} plugin {key}"))
        .state
}

#[test]
fn turning_a_claude_code_plugin_off_writes_false_in_enabled_plugins_and_nothing_else() {
    let home = FakeHome::machine();
    let original = read(&home, CLAUDE);
    let iskillo = open(&home);

    let plan = plan(
        &iskillo,
        "commit-helper@acme-tools",
        Harness::ClaudeCode,
        Scope::Global,
        false,
    );
    assert_eq!(
        plan.summary,
        "Turn off commit-helper in Claude Code everywhere."
    );
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].kind, ItemKind::Plugin);
    assert_eq!(
        plan.steps[0].change,
        Change::TurnOff {
            item: "commit-helper".into()
        }
    );
    iskillo.apply(&plan).expect("applies");

    assert_eq!(
        read(&home, CLAUDE),
        original.replace(
            "\"commit-helper@acme-tools\": true",
            "\"commit-helper@acme-tools\": false"
        )
    );
    assert_eq!(
        state(
            &iskillo,
            "commit-helper@acme-tools",
            Harness::ClaudeCode,
            Scope::Global
        ),
        State::Off
    );
}

#[test]
fn off_and_on_again_leaves_claude_codes_settings_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, CLAUDE);
    let iskillo = open(&home);

    turn(
        &iskillo,
        "commit-helper@acme-tools",
        Harness::ClaudeCode,
        Scope::Global,
        false,
    );
    turn(
        &iskillo,
        "commit-helper@acme-tools",
        Harness::ClaudeCode,
        Scope::Global,
        true,
    );

    assert_eq!(read(&home, CLAUDE), original);
}

#[test]
fn undo_puts_back_the_exact_bytes() {
    let home = FakeHome::machine();
    let original = read(&home, CLAUDE);
    let iskillo = open(&home);
    let id = turn(
        &iskillo,
        "pdf-kit@acme-tools",
        Harness::ClaudeCode,
        Scope::Global,
        true,
    );
    assert_ne!(read(&home, CLAUDE), original);

    let undone = iskillo.undo(id).expect("undoes");

    assert_eq!(read(&home, CLAUDE), original);
    assert_eq!(undone.steps[0].kind, ItemKind::Plugin);
    assert!(undone.undone_at.is_some());
}

#[test]
fn in_a_project_it_saves_just_for_me_by_default_and_on_again_drops_the_setting() {
    let home = FakeHome::machine();
    let local = read(&home, ACME_LOCAL);
    let shared = read(&home, ACME_SHARED);
    let iskillo = open(&home);

    let plan = plan(
        &iskillo,
        "commit-helper@acme-tools",
        Harness::ClaudeCode,
        acme(&home),
        false,
    );
    assert_eq!(
        plan.summary,
        "Turn off commit-helper in Claude Code in acme-web, just for you."
    );
    assert_eq!(plan.steps[0].sharing, Some(Sharing::JustMe));
    iskillo.apply(&plan).expect("applies");

    assert!(read(&home, ACME_LOCAL).contains("\"commit-helper@acme-tools\": false"));
    assert_eq!(read(&home, ACME_SHARED), shared);
    assert_eq!(
        state(
            &iskillo,
            "commit-helper@acme-tools",
            Harness::ClaudeCode,
            acme(&home)
        ),
        State::Off
    );
    assert_eq!(
        state(
            &iskillo,
            "commit-helper@acme-tools",
            Harness::ClaudeCode,
            Scope::Global
        ),
        State::On
    );

    turn(
        &iskillo,
        "commit-helper@acme-tools",
        Harness::ClaudeCode,
        acme(&home),
        true,
    );
    assert_eq!(read(&home, ACME_LOCAL), local);
}

#[test]
fn shared_via_git_writes_the_projects_committed_settings() {
    let home = FakeHome::machine();
    let original = read(&home, ACME_SHARED);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_plugin_as(
            "release-bot@acme-tools",
            Harness::ClaudeCode,
            acme(&home),
            false,
            Sharing::SharedViaGit,
        )
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        read(&home, ACME_SHARED),
        original.replace(
            "\"release-bot@acme-tools\": true",
            "\"release-bot@acme-tools\": false"
        )
    );
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, ACME_SHARED), original);
}

#[test]
fn turning_on_a_plugin_that_is_already_on_is_refused() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let refused = iskillo.plan_turn_plugin(
        "commit-helper@acme-tools",
        Harness::ClaudeCode,
        Scope::Global,
        true,
    );

    assert!(
        matches!(refused, Err(PluginTurnError::AlreadyThere { on: true, .. })),
        "{refused:?}"
    );
}

#[test]
fn an_unknown_plugin_is_refused() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let refused =
        iskillo.plan_turn_plugin("nope@nowhere", Harness::ClaudeCode, Scope::Global, false);

    assert_eq!(
        refused,
        Err(PluginTurnError::NotFound("nope@nowhere".into()))
    );
}

#[test]
fn a_plugin_installed_for_one_project_cant_be_switched_everywhere() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let refused = iskillo.plan_turn_plugin(
        "release-bot@acme-tools",
        Harness::ClaudeCode,
        Scope::Global,
        false,
    );

    assert_eq!(
        refused,
        Err(PluginTurnError::NotFound("release-bot@acme-tools".into()))
    );
}
