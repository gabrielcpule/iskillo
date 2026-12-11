//! The real Harness command runner, which starts processes. These tests run
//! ordinary programs that are always there (`cargo`, `sleep`), never a Harness.

use iskillo_core::{HarnessCommand, HarnessRunner, ProcessHarnessRunner, RunError};
use std::time::{Duration, Instant};

fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".into())
}

#[test]
fn runs_a_program_and_returns_what_it_printed() {
    let runner = ProcessHarnessRunner::new(Duration::from_secs(30));

    let output = runner
        .run(&HarnessCommand::new(cargo(), ["--version"]))
        .expect("cargo runs");

    assert_eq!(output.exit_code, Some(0));
    assert!(output.stdout.starts_with("cargo "), "{output:?}");
}

#[test]
fn a_failing_program_still_returns_its_exit_code_and_errors() {
    let runner = ProcessHarnessRunner::new(Duration::from_secs(30));

    let output = runner
        .run(&HarnessCommand::new(cargo(), ["--no-such-flag"]))
        .expect("cargo runs");

    assert_ne!(output.exit_code, Some(0));
    assert!(!output.stderr.is_empty(), "{output:?}");
}

#[test]
fn sends_the_commands_input_and_closes_it() {
    let runner = ProcessHarnessRunner::new(Duration::from_secs(30));
    // Both echo their input back and only finish once it's closed.
    let echo = if cfg!(windows) {
        HarnessCommand::new("sort", Vec::<String>::new())
    } else {
        HarnessCommand::new("cat", Vec::<String>::new())
    };

    let output = runner
        .run(&echo.with_stdin("read me as data\n"))
        .expect("runs");

    assert_eq!(output.exit_code, Some(0));
    assert_eq!(output.stdout.trim(), "read me as data");
}

/// A variable set on the command reaches the program (how Explain this
/// hands Codex the `$CODEX_HOME` iskillo uses, #84).
#[cfg(unix)]
#[test]
fn a_variable_set_on_the_command_reaches_the_program() {
    let runner = ProcessHarnessRunner::new(Duration::from_secs(30));
    let command = HarnessCommand::new("sh", ["-c", "printf %s \"$ISKILLO_TEST_FOLDER\""])
        .with_env("ISKILLO_TEST_FOLDER", "/somewhere/else");

    let output = runner.run(&command).expect("runs");

    assert_eq!(output.stdout, "/somewhere/else");
}

#[test]
fn a_program_that_is_not_installed_is_not_found() {
    let runner = ProcessHarnessRunner::new(Duration::from_secs(30));

    let result = runner.run(&HarnessCommand::new(
        "iskillo-no-such-program-x7q",
        ["--version"],
    ));

    assert_eq!(
        result,
        Err(RunError::NotFound {
            program: "iskillo-no-such-program-x7q".into()
        })
    );
}

#[test]
fn a_program_that_takes_too_long_is_stopped() {
    let runner = ProcessHarnessRunner::new(Duration::from_millis(300));
    let slow = if cfg!(windows) {
        HarnessCommand::new("ping", ["-n", "20", "127.0.0.1"])
    } else {
        HarnessCommand::new("sleep", ["20"])
    };
    let started = Instant::now();

    let result = runner.run(&slow);

    assert_eq!(
        result,
        Err(RunError::TimedOut {
            program: slow.program.clone()
        })
    );
    assert!(started.elapsed() < Duration::from_secs(10));
}
