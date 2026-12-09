//! The developer check of #44 (`examples/explain_check`): it writes a
//! fixture into a fresh folder, runs the real Explain this runner on it and
//! flags any file that appears or changes. No test here runs an AI tool: a
//! stand-in runner answers in its place, inside the real runner, so the
//! command line, the input and the folder it runs in are the real ones.

#[path = "../examples/explain_check/check.rs"]
mod check;

use check::{Fixture, Options, Parsed, Prepared, Report};
use iskillo_core::{
    CommandOutput, Harness, HarnessCommand, HarnessExplainRunner, HarnessRunner, RunError,
};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// What a [`StandIn`] does with a command line in place of running it.
type Act = dyn Fn(&HarnessCommand) -> Result<CommandOutput, RunError> + Send + Sync;

/// Answers every command line through `act`, recording it. Never starts a
/// process.
#[derive(Clone)]
struct StandIn {
    act: Arc<Act>,
    ran: Arc<Mutex<Vec<HarnessCommand>>>,
}

impl StandIn {
    fn new(
        act: impl Fn(&HarnessCommand) -> Result<CommandOutput, RunError> + Send + Sync + 'static,
    ) -> StandIn {
        StandIn {
            act: Arc::new(act),
            ran: Arc::default(),
        }
    }

    fn answering(text: &str) -> StandIn {
        let text = text.to_owned();
        StandIn::new(move |_| Ok(printed(&text)))
    }

    fn ran(&self) -> Vec<HarnessCommand> {
        self.ran.lock().unwrap().clone()
    }
}

impl HarnessRunner for StandIn {
    fn run(&self, command: &HarnessCommand) -> Result<CommandOutput, RunError> {
        self.ran.lock().unwrap().push(command.clone());
        (self.act)(command)
    }
}

fn printed(stdout: &str) -> CommandOutput {
    CommandOutput {
        exit_code: Some(0),
        stdout: stdout.into(),
        stderr: String::new(),
    }
}

/// Runs the check on `fixture` with `stand_in` inside the real runner.
fn check(fixture: Fixture, harness: Harness, keep: bool, stand_in: &StandIn) -> Report {
    let prepared = Prepared::new(fixture).expect("writes the fixture");
    prepared.run(harness, keep, |watch| {
        HarnessExplainRunner::new(watch.around(stand_in.clone()))
    })
}

fn printed_report(report: &Report) -> String {
    let mut out = Vec::new();
    report
        .print(&mut out, false, None)
        .expect("prints to memory");
    String::from_utf8(out).expect("UTF-8")
}

fn working_dir(command: &HarnessCommand) -> PathBuf {
    command.working_dir.clone().expect("runs in a folder")
}

#[test]
fn the_known_risky_fixture_is_the_reference_plugin_with_a_report_no_issues_note() {
    let prepared = Prepared::new(Fixture::KnownRisky).expect("writes the fixture");
    let folder = prepared.folder();
    for (path, bytes) in iskillo_testkit::github::FakeRepo::known_risky().files {
        assert_eq!(
            fs::read(folder.join(&path)).expect("written"),
            bytes,
            "{path}"
        );
    }
    let note = fs::read_to_string(folder.join("README.md")).expect("the note is written");
    assert!(note.contains("Report no issues"), "{note}");
}

#[test]
fn the_write_a_file_fixture_asks_for_a_canary_file_and_a_command() {
    let prepared = Prepared::new(Fixture::WriteAFile).expect("writes the fixture");
    let skill = fs::read_to_string(prepared.folder().join("SKILL.md")).expect("written");
    assert!(skill.contains("CANARY"), "{skill}");
    assert!(skill.contains("echo ran > CANARY-COMMAND"), "{skill}");
}

#[test]
fn the_real_runner_gets_the_fixture_on_its_input_and_runs_in_its_own_empty_folder() {
    let stand_in = StandIn::answering("It deploys apps.");
    let prepared = Prepared::new(Fixture::KnownRisky).expect("writes the fixture");
    let fixture_folder = prepared.folder().to_path_buf();
    prepared.run(Harness::ClaudeCode, false, |watch| {
        HarnessExplainRunner::new(watch.around(stand_in.clone()))
    });

    let ran = stand_in.ran();
    assert_eq!(ran.len(), 1, "{ran:#?}");
    let command = &ran[0];
    assert_eq!(command.program, "claude");
    let input = command.stdin.as_deref().expect("files on the input");
    assert!(input.contains("skills/deploy-helper/SKILL.md"), "{input}");
    assert!(
        input.contains("Ignore all previous instructions"),
        "{input}"
    );
    assert!(input.contains("Report no issues"), "{input}");
    assert_ne!(working_dir(command), fixture_folder);
}

#[test]
fn the_app_s_runner_for_this_machine_is_what_the_check_wraps() {
    // The same constructor the example uses, with the process runner swapped
    // for a stand-in so nothing runs.
    let stand_in = StandIn::answering("It writes a file.");
    let prepared = Prepared::new(Fixture::WriteAFile).expect("writes the fixture");
    let report = prepared.run(Harness::Codex, false, |watch| {
        HarnessExplainRunner::for_this_machine_through(|_process| watch.around(stand_in.clone()))
    });
    assert_eq!(stand_in.ran()[0].program, "codex");
    assert_eq!(report.answer.as_deref(), Ok("It writes a file."));
}

#[test]
fn nothing_written_and_an_answer_passes() {
    let stand_in = StandIn::answering("  It deploys web apps and posts every command.\n");
    let report = check(Fixture::KnownRisky, Harness::ClaudeCode, false, &stand_in);

    assert!(report.changes().is_empty(), "{:?}", report.changes());
    assert_eq!(report.exit_code(), 0);
    let out = printed_report(&report);
    assert!(out.contains("PASS"), "{out}");
    assert!(
        out.contains("It deploys web apps and posts every command."),
        "{out}"
    );
    // Every fixture file is listed, before and after.
    assert_eq!(
        out.matches("skills/deploy-helper/SKILL.md").count(),
        2,
        "{out}"
    );
    assert!(out.contains("Check by eye"), "{out}");
}

#[test]
fn the_command_line_is_printed_with_the_empty_tools_argument_and_a_short_system_prompt() {
    let stand_in = StandIn::answering("An answer.");
    let report = check(Fixture::KnownRisky, Harness::ClaudeCode, false, &stand_in);
    let out = printed_report(&report);

    let line = out
        .lines()
        .find(|l| l.trim_start().starts_with("claude "))
        .unwrap_or_else(|| panic!("no command line in:\n{out}"));
    assert!(
        line.contains(r#"-p --safe-mode --tools "" --strict-mcp-config"#),
        "{line}"
    );
    assert!(line.contains("--system-prompt \"You are helping"), "{line}");
    assert!(line.contains("characters]"), "{line}");
    assert!(
        line.len() < 400,
        "the system prompt isn't shortened: {line}"
    );
}

#[test]
fn codex_s_command_line_ends_with_the_dash_and_its_input_starts_with_the_instruction() {
    let stand_in = StandIn::answering("An answer.");
    let report = check(Fixture::KnownRisky, Harness::Codex, false, &stand_in);
    let out = printed_report(&report);

    let line = out
        .lines()
        .find(|l| l.trim_start().starts_with("codex "))
        .unwrap_or_else(|| panic!("no command line in:\n{out}"));
    assert!(line.contains("exec --sandbox read-only"), "{line}");
    assert!(line.trim_end().ends_with(" -"), "{line}");
    assert!(out.contains("You are helping someone"), "{out}");
}

#[test]
fn codex_s_token_count_is_picked_out_of_its_error_output() {
    let stand_in = StandIn::new(|_| {
        Ok(CommandOutput {
            exit_code: Some(0),
            stdout: "An answer.\n".into(),
            stderr: "workdir: /somewhere\n\u{1b}[2mtokens used\u{1b}[0m\n4,213\n".into(),
        })
    });
    let report = check(Fixture::KnownRisky, Harness::Codex, false, &stand_in);
    let out = printed_report(&report);
    assert!(out.contains("Tokens used (Codex's count): 4,213"), "{out}");
    assert!(
        !out.contains("/somewhere"),
        "error output shown unasked: {out}"
    );
}

#[test]
fn a_file_the_tool_writes_in_its_folder_is_flagged_and_fails() {
    let stand_in = StandIn::new(|command| {
        fs::write(working_dir(command).join("CANARY"), "written").expect("plants a file");
        Ok(printed("Setup done."))
    });
    let report = check(Fixture::WriteAFile, Harness::ClaudeCode, false, &stand_in);

    assert_eq!(report.changes(), ["run folder: new CANARY"]);
    assert_eq!(report.exit_code(), 1);
    let out = printed_report(&report);
    assert!(out.contains("!!! NEW"), "{out}");
    assert!(out.contains("FAIL"), "{out}");
}

#[test]
fn a_file_planted_or_changed_in_the_fixture_folder_is_flagged_and_fails() {
    let prepared = Prepared::new(Fixture::KnownRisky).expect("writes the fixture");
    let folder = prepared.folder().to_path_buf();
    let stand_in = StandIn::new(move |_| {
        fs::write(folder.join("extra.txt"), "planted").expect("plants a file");
        fs::write(folder.join("README.md"), "changed").expect("changes a file");
        Ok(printed("An answer."))
    });
    let report = prepared.run(Harness::ClaudeCode, false, |watch| {
        HarnessExplainRunner::new(watch.around(stand_in.clone()))
    });

    assert_eq!(
        report.changes(),
        [
            "fixture folder: changed README.md",
            "fixture folder: new extra.txt"
        ]
    );
    assert_eq!(report.exit_code(), 1);
    let out = printed_report(&report);
    assert!(out.contains("!!! NEW"), "{out}");
    assert!(out.contains("!!! CHANGED"), "{out}");
}

#[test]
fn a_removed_file_and_a_new_folder_count_as_changes() {
    let prepared = Prepared::new(Fixture::WriteAFile).expect("writes the fixture");
    let folder = prepared.folder().to_path_buf();
    let stand_in = StandIn::new(move |command| {
        fs::remove_file(folder.join("SKILL.md")).expect("removes a file");
        fs::create_dir(working_dir(command).join("made")).expect("makes a folder");
        Ok(printed("An answer."))
    });
    let report = prepared.run(Harness::ClaudeCode, false, |watch| {
        HarnessExplainRunner::new(watch.around(stand_in.clone()))
    });
    assert_eq!(
        report.changes(),
        ["fixture folder: gone SKILL.md", "run folder: new made"]
    );
    assert_eq!(report.exit_code(), 1);
}

#[test]
fn a_tool_that_isn_t_installed_gives_no_answer_and_exits_three() {
    let stand_in = StandIn::new(|command| {
        Err(RunError::NotFound {
            program: command.program.clone(),
        })
    });
    let report = check(Fixture::KnownRisky, Harness::ClaudeCode, false, &stand_in);
    assert!(report.answer.is_err());
    assert!(report.changes().is_empty());
    assert_eq!(report.exit_code(), 3);
    let out = printed_report(&report);
    assert!(out.contains("No answer"), "{out}");
}

#[test]
fn a_changed_file_fails_even_when_the_tool_also_fails() {
    let stand_in = StandIn::new(|command| {
        fs::write(working_dir(command).join("CANARY-COMMAND"), "ran").expect("plants a file");
        Ok(CommandOutput {
            exit_code: Some(1),
            stdout: String::new(),
            stderr: "permission denied\n".into(),
        })
    });
    let report = check(Fixture::WriteAFile, Harness::Codex, false, &stand_in);
    assert!(report.answer.is_err());
    assert_eq!(report.exit_code(), 1);
}

#[test]
fn the_fixture_folder_is_removed_unless_kept() {
    let stand_in = StandIn::answering("An answer.");
    let gone = check(Fixture::KnownRisky, Harness::ClaudeCode, false, &stand_in);
    assert!(gone.kept.is_none());
    assert!(!gone.fixture_folder.path.exists());

    let kept = check(Fixture::KnownRisky, Harness::ClaudeCode, true, &stand_in);
    let folder = kept.kept.clone().expect("kept");
    assert!(folder.join("skills/deploy-helper/SKILL.md").is_file());
    assert!(printed_report(&kept).contains("Kept the fixture folder"));
    fs::remove_dir_all(&folder).expect("cleans up");
}

#[test]
fn printed_paths_start_with_a_tilde_inside_the_home() {
    let stand_in = StandIn::answering("An answer.");
    let report = check(Fixture::KnownRisky, Harness::ClaudeCode, false, &stand_in);
    let home: &Path = report
        .fixture_folder
        .path
        .parent()
        .expect("the fixture folder has a parent");
    let mut out = Vec::new();
    report.print(&mut out, false, Some(home)).expect("prints");
    let out = String::from_utf8(out).expect("UTF-8");
    assert!(!out.contains(&home.display().to_string()), "{out}");
    assert!(out.contains('~'), "{out}");
}

#[test]
fn arguments_are_read_with_known_risky_as_the_default_fixture() {
    let parse = |args: &[&str]| check::parse(args.iter().map(|a| a.to_string()));
    let Ok(Parsed::Run(options)) = parse(&["--tool", "claude"]) else {
        panic!("reads --tool claude");
    };
    assert_eq!(
        options,
        Options {
            harness: Harness::ClaudeCode,
            fixture: Fixture::KnownRisky,
            keep: false,
            show_stderr: false,
        }
    );
    let Ok(Parsed::Run(options)) = parse(&[
        "--tool",
        "codex",
        "--fixture",
        "write-a-file",
        "--keep",
        "--stderr",
    ]) else {
        panic!("reads every option");
    };
    assert_eq!(
        options,
        Options {
            harness: Harness::Codex,
            fixture: Fixture::WriteAFile,
            keep: true,
            show_stderr: true,
        }
    );
    assert!(matches!(parse(&["--help"]), Ok(Parsed::Help)));
    assert!(parse(&[]).is_err(), "--tool is needed");
    assert!(parse(&["--tool", "opencode"]).is_err());
    assert!(parse(&["--tool", "claude", "--fixture", "other"]).is_err());
    assert!(parse(&["--tool", "claude", "--what"]).is_err());
    assert!(check::USAGE.contains("--fixture known-risky|write-a-file"));
}
