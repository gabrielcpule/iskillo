//! The Explain this commands' state: explaining works from a kept check's
//! copy, an id that's no longer kept asks for the check to run again, and
//! every failure reaches the UI as a kind it can word. No Harness runs: a
//! scripted runner answers in its place.

use iskillo_app_lib::checks::{Checks, KEPT_CHECKS};
use iskillo_app_lib::explain::{ExplainFailure, explain_harness};
use iskillo_core::stand_in::{CannedSources, ScriptedHarnessRunner};
use iskillo_core::{
    CommandOutput, Environment, Harness, HarnessCommand, HarnessExplainRunner, Iskillo,
};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use serde_json::json;

struct App {
    _home: FakeHome,
    iskillo: Iskillo,
    checks: Checks,
    runner: ScriptedHarnessRunner,
}

fn printed(stdout: &str) -> CommandOutput {
    CommandOutput {
        exit_code: Some(0),
        stdout: stdout.into(),
        stderr: String::new(),
    }
}

/// The app over an empty home serving `repo`, where `programs` answer
/// `--version` and explain with `answer`.
fn app(repo: &FakeRepo, programs: &[&str], answer: &str) -> App {
    let runner = programs
        .iter()
        .fold(ScriptedHarnessRunner::new(), |runner, program| {
            runner
                .on(
                    HarnessCommand::new(*program, ["--version"]),
                    printed("1.2.3"),
                )
                .on_any(*program, printed(answer))
        });
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        harness_runner: Box::new(runner.clone()),
        explain_runner: Box::new(HarnessExplainRunner::new(runner.clone())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    App {
        _home: home,
        iskillo,
        checks: Checks::default(),
        runner,
    }
}

fn ran_explain(runner: &ScriptedHarnessRunner) -> bool {
    runner
        .commands_run()
        .iter()
        .any(|c| c.args != ["--version"])
}

#[test]
fn explaining_a_kept_check_returns_the_harness_and_its_words() {
    let repo = FakeRepo::known_risky();
    let app = app(&repo, &["claude"], "It deploys your app.");
    let result = app.checks.run(&app.iskillo, &repo.link()).unwrap();

    let explanation = app
        .checks
        .explain(&app.iskillo, &result.id, None)
        .expect("explains");

    assert_eq!(
        serde_json::to_value(explanation).unwrap(),
        json!({ "harness": "claude", "text": "It deploys your app." })
    );
}

#[test]
fn a_chosen_harness_is_passed_through() {
    let repo = FakeRepo::known_clean();
    let app = app(&repo, &["claude", "codex"], "ok");
    let result = app.checks.run(&app.iskillo, &repo.link()).unwrap();

    let explanation = app
        .checks
        .explain(&app.iskillo, &result.id, Some(Harness::Codex))
        .expect("explains");

    assert_eq!(explanation.harness, Harness::Codex);
}

#[test]
fn an_evicted_check_asks_to_check_again_and_runs_nothing() {
    let repo = FakeRepo::known_clean();
    let app = app(&repo, &["claude"], "never");
    let first = app.checks.run(&app.iskillo, &repo.link()).unwrap();
    for _ in 0..KEPT_CHECKS {
        app.checks.run(&app.iskillo, &repo.link()).unwrap();
    }

    let failure = app
        .checks
        .explain(&app.iskillo, &first.id, None)
        .expect_err("the check is gone");

    assert_eq!(
        serde_json::to_value(failure).unwrap(),
        json!({ "kind": "unknown-check" })
    );
    assert!(!ran_explain(&app.runner));
}

#[test]
fn an_id_that_never_existed_asks_to_check_again() {
    let repo = FakeRepo::known_clean();
    let app = app(&repo, &["claude"], "never");

    let failure = app
        .checks
        .explain(&app.iskillo, "check-404", None)
        .expect_err("no such check");

    assert!(matches!(failure, ExplainFailure::UnknownCheck));
}

#[test]
fn the_check_is_not_locked_while_the_harness_answers() {
    // Explaining keeps its own hold on the copy, so the copy outlives an
    // eviction that happens meanwhile, and other commands aren't blocked.
    let repo = FakeRepo::known_clean();
    let app = app(&repo, &["claude"], "ok");
    let result = app.checks.run(&app.iskillo, &repo.link()).unwrap();

    let copy = app.checks.copy(&result.id).expect("kept");
    for _ in 0..KEPT_CHECKS {
        app.checks.run(&app.iskillo, &repo.link()).unwrap();
    }

    assert!(
        app.checks.copy(&result.id).is_none(),
        "evicted from the list"
    );
    assert!(copy.path().join("LICENSE").is_file(), "but still on disk");
}

#[test]
fn failures_reach_the_ui_as_kinds_it_can_word() {
    let repo = FakeRepo::known_clean();

    let no_tool = app(&repo, &[], "never");
    let result = no_tool.checks.run(&no_tool.iskillo, &repo.link()).unwrap();
    assert_eq!(
        serde_json::to_value(
            no_tool
                .checks
                .explain(&no_tool.iskillo, &result.id, None)
                .unwrap_err()
        )
        .unwrap(),
        json!({ "kind": "no-harness" })
    );

    let opencode = app(&repo, &["opencode"], "never");
    let result = opencode
        .checks
        .run(&opencode.iskillo, &repo.link())
        .unwrap();
    assert_eq!(
        serde_json::to_value(
            opencode
                .checks
                .explain(&opencode.iskillo, &result.id, Some(Harness::OpenCode))
                .unwrap_err()
        )
        .unwrap(),
        json!({ "kind": "not-offered", "harness": "opencode" })
    );

    let missing = app(&repo, &["codex"], "never");
    let result = missing.checks.run(&missing.iskillo, &repo.link()).unwrap();
    assert_eq!(
        serde_json::to_value(
            missing
                .checks
                .explain(&missing.iskillo, &result.id, Some(Harness::ClaudeCode))
                .unwrap_err()
        )
        .unwrap(),
        json!({ "kind": "unavailable", "harness": "claude" })
    );
}

#[test]
fn timeouts_and_failures_carry_the_harness() {
    use iskillo_core::ExplainError;
    let timed_out: ExplainFailure = ExplainError::TimedOut {
        harness: Harness::Codex,
    }
    .into();
    let failed: ExplainFailure = ExplainError::Failed {
        harness: Harness::ClaudeCode,
        reason: "Invalid API key".into(),
    }
    .into();

    assert_eq!(
        serde_json::to_value(timed_out).unwrap(),
        json!({ "kind": "timed-out", "harness": "codex" })
    );
    assert_eq!(
        serde_json::to_value(failed).unwrap(),
        json!({ "kind": "failed", "harness": "claude", "message": "Invalid API key" })
    );
}

#[test]
fn the_harness_it_would_use_is_known_before_running() {
    let repo = FakeRepo::known_clean();
    let app = app(&repo, &["codex"], "never");

    let harness = explain_harness(&app.iskillo, None);

    assert_eq!(
        serde_json::to_value(harness.unwrap()).unwrap(),
        json!("codex")
    );
    assert!(!ran_explain(&app.runner));
}
