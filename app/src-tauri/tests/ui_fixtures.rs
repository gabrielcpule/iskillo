//! The UI tests stand in for the Safety Check commands with fixture files in
//! `app/ui/tests/fixtures/`. This test keeps them honest: each must be
//! exactly what the commands return for the testkit's reference repositories.
//!
//! After changing the engine or the commands, regenerate them with
//! `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_fixtures`.

use iskillo_app_lib::checks::Checks;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use serde_json::{Map, Value, json};
use std::path::PathBuf;

/// What `check_source` returns for `repo`, plus what `read_checked_file`
/// returns for each of its files.
fn fixture_for(repo: &FakeRepo) -> Value {
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let checks = Checks::default();
    let result = checks.run(&iskillo, &repo.link()).expect("checks");
    let mut contents = Map::new();
    for path in &result.files {
        let file = checks.read_file(&result.id, path).expect("reads");
        contents.insert(path.clone(), serde_json::to_value(file).unwrap());
    }
    json!({ "result": result, "contents": contents })
}

fn check_fixture(name: &str, repo: FakeRepo) {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../ui/tests/fixtures")
        .join(format!("{name}.json"));
    let actual = fixture_for(&repo);
    if std::env::var_os("UPDATE_UI_FIXTURES").is_some() {
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        let text = serde_json::to_string_pretty(&actual).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let saved: Value = serde_json::from_str(&text).expect("valid JSON");
    assert!(
        saved == actual,
        "{} is out of date; regenerate it with UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_fixtures",
        path.display()
    );
}

#[test]
fn the_known_risky_fixture_matches_the_commands() {
    check_fixture("known-risky", FakeRepo::known_risky());
}

#[test]
fn the_known_clean_fixture_matches_the_commands() {
    check_fixture("known-clean", FakeRepo::known_clean());
}

#[test]
fn the_risky_skill_fixture_matches_the_commands() {
    check_fixture("risky-skill", FakeRepo::risky_skill());
}

#[test]
fn the_mcp_server_fixture_matches_the_commands() {
    check_fixture("mcp-server", FakeRepo::pinned_mcp_server());
}

/// What `plan_install` returns for the choices the UI tests make, for the
/// known-clean Skill and the risky Skill, on a machine with all three AI
/// tools and the acme-web Project. Paths read `/home/you/...` and the
/// checked copy `/checked-copy/...`.
fn install_plans() -> Value {
    use iskillo_app_lib::install;
    use iskillo_core::{Harness, HarnessChoice, InstallChoices, Sharing};

    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .projects()
        .build();
    let (clean, risky) = (FakeRepo::known_clean(), FakeRepo::risky_skill());
    let (plugin, mcp) = (FakeRepo::known_risky(), FakeRepo::pinned_mcp_server());
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(
            CannedSources::new()
                .answer_all(clean.answers())
                .answer_all(risky.answers())
                .answer_all(plugin.answers())
                .answer_all(mcp.answers()),
        ),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let checks = Checks::default();
    let shown = iskillo_app_lib::shown::ShownPlans::default();
    let clean_id = checks.run(&iskillo, &clean.link()).expect("checks").id;
    let risky_id = checks.run(&iskillo, &risky.link()).expect("checks").id;
    let plugin_id = checks.run(&iskillo, &plugin.link()).expect("checks").id;
    let mcp_id = checks.run(&iskillo, &mcp.link()).expect("checks").id;
    let acme = home.join("code/acme-web");
    let pick = |picked: &[(Harness, Option<Sharing>)]| {
        Some(
            picked
                .iter()
                .map(|&(harness, sharing)| HarnessChoice { harness, sharing })
                .collect(),
        )
    };
    let (claude, codex, opencode) = (Harness::ClaudeCode, Harness::Codex, Harness::OpenCode);
    let (just_me, shared) = (Some(Sharing::JustMe), Some(Sharing::SharedViaGit));
    let here = |harnesses, turn_on| InstallChoices {
        project: Some(acme.clone()),
        harnesses,
        turn_on,
        ..InstallChoices::default()
    };
    let everywhere = |harnesses, turn_on, risk_acknowledged| InstallChoices {
        harnesses,
        turn_on,
        risk_acknowledged,
        ..InstallChoices::default()
    };
    let cases: Vec<(&str, &str, InstallChoices)> = vec![
        ("clean", &clean_id, everywhere(None, true, false)),
        ("clean", &clean_id, everywhere(None, false, false)),
        (
            "clean",
            &clean_id,
            everywhere(pick(&[(claude, None), (codex, None)]), true, false),
        ),
        ("clean", &clean_id, here(None, true)),
        ("clean", &clean_id, here(None, false)),
        (
            "clean",
            &clean_id,
            here(pick(&[(claude, just_me), (opencode, shared)]), true),
        ),
        (
            "clean",
            &clean_id,
            here(pick(&[(claude, just_me), (codex, None)]), true),
        ),
        ("clean", &clean_id, here(pick(&[(claude, shared)]), true)),
        ("risky", &risky_id, everywhere(None, false, false)),
        ("risky", &risky_id, everywhere(None, false, true)),
        ("risky", &risky_id, everywhere(None, true, true)),
        // A Plugin (#31): kept off for its risk, then turned on knowingly.
        ("plugin", &plugin_id, everywhere(None, false, false)),
        ("plugin", &plugin_id, everywhere(None, false, true)),
        ("plugin", &plugin_id, everywhere(None, true, true)),
        // An MCP Server (#31): Claude Code only gets it turned on.
        ("mcp", &mcp_id, everywhere(None, true, false)),
        ("mcp", &mcp_id, everywhere(None, false, false)),
    ];
    let mut plans = Vec::new();
    let mut copies = Vec::new();
    for (repo, id, choices) in cases {
        let plan = install::plan_install(&iskillo, &checks, &shown, id, &choices).expect("plans");
        copies.push(checks.copy(id).expect("kept").path().to_path_buf());
        plans.push(json!({ "repo": repo, "sent": choices, "plan": plan }));
    }
    let mut text = serde_json::to_string_pretty(&Value::Array(plans)).unwrap();
    let mut replace = |from: &std::path::Path, to: &str| {
        let canonical = dunce::canonicalize(from).unwrap_or_default();
        for form in [from.to_path_buf(), canonical] {
            let form = form.display().to_string();
            if !form.is_empty() {
                text = text.replace(&form, to);
            }
        }
    };
    for copy in copies {
        replace(&copy, "/checked-copy");
    }
    replace(home.path(), "/home/you");
    serde_json::from_str(&text).unwrap()
}

#[test]
fn the_install_plans_fixture_matches_the_commands() {
    if cfg!(windows) {
        // Paths and separators differ on Windows; the Linux and macOS runs
        // keep the fixture honest.
        return;
    }
    let path =
        PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../ui/tests/fixtures/install-plans.json");
    let actual = install_plans();
    if std::env::var_os("UPDATE_UI_FIXTURES").is_some() {
        let text = serde_json::to_string_pretty(&actual).unwrap() + "\n";
        std::fs::write(&path, text).unwrap();
        return;
    }
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("reading {}: {e}", path.display()));
    let saved: Value = serde_json::from_str(&text).expect("valid JSON");
    assert!(
        saved == actual,
        "{} is out of date; regenerate it with UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_fixtures",
        path.display()
    );
}
