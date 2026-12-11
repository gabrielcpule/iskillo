//! Stand-ins for the core's external dependencies. Every core test relies on
//! them never reaching the network or running a program.

use iskillo_core::stand_in::{CannedExplainRunner, CannedSources, ScriptedHarnessRunner};
use iskillo_core::{
    CommandOutput, Environment, ExplainError, ExplainRequest, ExplainRunner, Harness,
    HarnessCommand, RunError, SourceClient, SourceError,
};
use iskillo_testkit::FakeHome;

#[test]
fn the_default_stand_ins_never_leave_the_process() {
    let home = FakeHome::machine();
    let environment = Environment::stand_in(home.path());

    let fetched = environment
        .sources
        .get("https://skills.sh/api/search?q=pdf");
    let ran = environment
        .harness_runner
        .run(&HarnessCommand::new("claude", ["plugin", "list"]));
    let explained = environment.explain_runner.explain(&ExplainRequest {
        harness: Harness::Codex,
        item_folder: home.join(".agents/skills/release-notes"),
        codex_home: None,
    });

    assert!(matches!(fetched, Err(SourceError::Unreachable { .. })));
    assert_eq!(
        ran,
        Err(RunError::NotFound {
            program: "claude".into()
        })
    );
    assert_eq!(
        explained,
        Err(ExplainError::Unavailable {
            harness: Harness::Codex
        })
    );
}

#[test]
fn canned_sources_answer_only_the_urls_they_were_given() {
    let sources = CannedSources::new().answer("https://example.test/a.json", b"{\"ok\":true}");

    assert_eq!(
        sources.get("https://example.test/a.json").unwrap(),
        b"{\"ok\":true}".to_vec()
    );
    assert!(sources.get("https://example.test/b.json").is_err());
}

#[test]
fn a_scripted_runner_answers_scripted_commands_and_records_every_command() {
    let list = HarnessCommand::new("claude", ["plugin", "list"]);
    let output = CommandOutput {
        exit_code: Some(0),
        stdout: "commit-helper@acme-tools\n".into(),
        stderr: String::new(),
    };
    let runner = ScriptedHarnessRunner::new().on(list.clone(), output.clone());
    let home = FakeHome::empty();
    // The test keeps a handle while the environment owns the runner.
    let environment = Environment {
        harness_runner: Box::new(runner.clone()),
        ..Environment::stand_in(home.path())
    };

    let listed = environment.harness_runner.run(&list);
    let unscripted = environment
        .harness_runner
        .run(&HarnessCommand::new("codex", ["--version"]));

    assert_eq!(listed, Ok(output));
    assert_eq!(
        unscripted,
        Err(RunError::NotFound {
            program: "codex".into()
        })
    );
    assert_eq!(
        runner.commands_run(),
        vec![list, HarnessCommand::new("codex", ["--version"])]
    );
}

#[test]
fn a_canned_explain_runner_answers_with_its_text() {
    let runner = CannedExplainRunner::answering("It formats SQL. It doesn't use the network.");

    let answer = runner.explain(&ExplainRequest {
        harness: Harness::ClaudeCode,
        item_folder: "sql-formatter".into(),
        codex_home: None,
    });

    assert_eq!(
        answer.as_deref(),
        Ok("It formats SQL. It doesn't use the network.")
    );
}
