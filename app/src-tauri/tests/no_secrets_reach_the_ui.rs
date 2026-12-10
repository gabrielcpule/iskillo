//! Settings files hold secrets (MCP servers' `env` and `headers`, #51), so
//! no command may send the webview a settings file's text (#79). Each
//! command that shows a change before it's made, and each that makes it,
//! is run here on the testkit's machine, whose `~/.claude.json`, Codex
//! `config.toml`, `opencode.json` and acme-web `.mcp.json` hold the fixture
//! secrets below, and what each sends is searched for them.

use iskillo_app_lib::bulk::{self, SkillTurn};
use iskillo_app_lib::checks::Checks;
use iskillo_app_lib::install;
use iskillo_app_lib::shown::ShownPlans;
use iskillo_app_lib::uninstall;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, Harness, InstallChoices, Iskillo, Scope};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use serde::Serialize;

/// The secret values the machine fixture's settings files hold.
const SECRETS: [&str; 3] = [
    "wx-fixture-secret-0001",
    "docs-fixture-secret-0002",
    "acme-fixture-secret-0003",
];

/// Whether one of `files` (a plan's, as the app keeps it) holds `secret` in
/// its text: so the plan had it to send.
fn texts_hold(files: &[iskillo_core::FileWrite], secret: &str) -> bool {
    files.iter().any(|f| {
        [&f.before, &f.after]
            .into_iter()
            .any(|text| text.as_deref().is_some_and(|t| t.contains(secret)))
    })
}

/// Fails if `sent`, as the webview gets it, holds a fixture secret. Says
/// which one by its number in `SECRETS`, never the value or the text around it.
fn holds_no_secret(command: &str, sent: &impl Serialize) {
    let text = serde_json::to_string(sent).expect("serializes");
    for (n, planted) in SECRETS.iter().enumerate() {
        assert!(
            !text.contains(planted),
            "{command} sends the webview planted value #{n} of SECRETS"
        );
    }
}

struct App {
    _home: FakeHome,
    iskillo: Iskillo,
    checks: Checks,
    shown: ShownPlans,
}

fn app(repos: &[&FakeRepo]) -> App {
    let home = FakeHome::machine();
    let sources = repos
        .iter()
        .fold(CannedSources::new(), |s, r| s.answer_all(r.answers()));
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(sources),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    App {
        _home: home,
        iskillo,
        checks: Checks::default(),
        shown: ShownPlans::default(),
    }
}

#[test]
fn the_fixture_secrets_are_in_the_settings_files_these_changes_edit() {
    let home = FakeHome::machine();
    let read = |rel: &str| std::fs::read_to_string(home.join(rel)).unwrap();
    assert!(read(".claude.json").contains(SECRETS[0]));
    assert!(read(".codex/config.toml").contains(SECRETS[0]));
    assert!(read(".config/opencode/opencode.jsonc").contains(SECRETS[1]));
    assert!(read("code/acme-web/.mcp.json").contains(SECRETS[2]));
}

#[test]
fn installing_a_skill_or_an_mcp_server_sends_no_secret() {
    let (skill, server) = (FakeRepo::known_clean(), FakeRepo::pinned_mcp_server());
    let app = app(&[&skill, &server]);
    let skill_check = app.checks.run(&app.iskillo, &skill.link()).unwrap().id;
    let server_check = app.checks.run(&app.iskillo, &server.link()).unwrap().id;
    let kept_off = InstallChoices::default();
    let on = InstallChoices {
        turn_on: true,
        ..InstallChoices::default()
    };

    // Kept off, a Skill's install writes Codex's and OpenCode's settings.
    let plan = install::plan_install(
        &app.iskillo,
        &app.checks,
        &app.shown,
        &skill_check,
        &kept_off,
    )
    .expect("plans the skill");
    holds_no_secret("plan_install (a skill)", &plan);
    assert!(texts_hold(&plan.plan.plan.files, SECRETS[0]));
    let entry = install::install(
        &app.iskillo,
        &app.checks,
        &app.shown,
        &skill_check,
        plan.shown,
    )
    .expect("installs the skill");
    holds_no_secret("install (a skill)", &entry);

    // An MCP Server's install edits ~/.claude.json.
    let plan = install::plan_install(&app.iskillo, &app.checks, &app.shown, &server_check, &on)
        .expect("plans the server");
    holds_no_secret("plan_install (an MCP server)", &plan);
    assert!(texts_hold(&plan.plan.plan.files, SECRETS[1]));
    let entry = install::install(
        &app.iskillo,
        &app.checks,
        &app.shown,
        &server_check,
        plan.shown,
    )
    .expect("installs the server");
    holds_no_secret("install (an MCP server)", &entry);
}

#[test]
fn uninstalling_a_skill_sends_no_secret() {
    let app = app(&[]);
    let item = "npx-skills:acme-labs/agent-skills/release-notes";
    // Turned off in Codex and OpenCode, its Uninstall clears those settings
    // from config.toml and opencode.jsonc, beside the servers' secrets.
    for harness in [Harness::Codex, Harness::OpenCode] {
        let off = app
            .iskillo
            .plan_turn(item, harness, Scope::Global, false)
            .expect("plans turning it off");
        app.iskillo.apply(&off).expect("turns it off");
    }

    let plan = uninstall::plan_uninstall(&app.iskillo, &app.shown, item).expect("plans");
    holds_no_secret("plan_uninstall", &plan);
    assert!(texts_hold(&plan.plan.plan.files, SECRETS[0]));
    let entry = uninstall::uninstall(&app.iskillo, &app.shown, plan.shown).expect("uninstalls");
    holds_no_secret("uninstall", &entry);
}

#[test]
fn a_bulk_change_sends_no_secret() {
    let app = app(&[]);
    let turns: Vec<SkillTurn> = [Harness::Codex, Harness::OpenCode]
        .into_iter()
        .map(|harness| SkillTurn {
            item_id: "npx-skills:acme-labs/agent-skills/release-notes".to_owned(),
            harness,
            sharing: None,
        })
        .collect();

    let preview = bulk::preview_in(&app.iskillo, &app.shown, &turns, false, None);
    holds_no_secret("plan_skills_state", &preview);
    assert_eq!(preview.changes.len(), 2, "both AI tools turn it off");
    assert!(texts_hold(&preview.plan.files, SECRETS[0]));
    let entry =
        bulk::set_in(&app.iskillo, &app.shown, &turns, false, None, preview.shown).expect("made");
    holds_no_secret("set_skills_state", &entry);
}

/// The UI tests answer from fixtures that are exactly what these commands
/// return, so they hold no secret either.
#[test]
fn no_ui_fixture_holds_a_fixture_secret() {
    let fixtures = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures");
    let mut read = 0;
    for entry in std::fs::read_dir(&fixtures).expect("the fixtures folder") {
        let path = entry.unwrap().path();
        if path.extension().is_some_and(|e| e == "json") {
            let text = std::fs::read_to_string(&path).unwrap();
            assert!(
                !text.contains("fixture-secret"),
                "{} holds a fixture secret",
                path.display()
            );
            read += 1;
        }
    }
    assert!(read > 0, "no fixture was read");
}
