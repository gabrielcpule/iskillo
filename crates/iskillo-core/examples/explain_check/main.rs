//! `cargo run -p iskillo-core --example explain_check -- --tool claude|codex
//! [--fixture known-risky|write-a-file] [--keep] [--stderr]`
//!
//! The developer check of #44: runs Explain this once against the real Claude
//! Code or Codex on this computer (using its plan), on a fixture in a fresh
//! folder, and prints the command line, the answer, how long it took and
//! every file before and after. Exits 1 if any file appeared or changed.
//! An example, so it's never in an installer. Runbook:
//! `docs/agents/explain-check.md`.

mod check;

use check::{Parsed, Prepared};
use iskillo_core::{Harness, HarnessExplainRunner};
use std::io::{self, Write};
use std::path::PathBuf;
use std::process::ExitCode;

fn main() -> ExitCode {
    let options = match check::parse(std::env::args().skip(1)) {
        Ok(Parsed::Run(options)) => options,
        Ok(Parsed::Help) => {
            println!("{}", check::USAGE);
            return ExitCode::SUCCESS;
        }
        Err(problem) => {
            eprintln!("{problem}\n\n{}", check::USAGE);
            return ExitCode::from(2);
        }
    };
    #[allow(deprecated)] // fine since Rust 1.85, as in `Environment::for_this_machine`
    let home = std::env::home_dir();
    let prepared = match Prepared::new(options.fixture) {
        // A tool that ignores its folder could write next to it, in the
        // home, or where it was started.
        Ok(prepared) => prepared.looking_also_in(
            [
                Some(std::env::temp_dir()),
                home.clone(),
                std::env::current_dir().ok(),
            ]
            .into_iter()
            .flatten(),
        ),
        Err(error) => {
            eprintln!("Couldn't write the fixture: {error}");
            return ExitCode::from(2);
        }
    };
    let program = match options.harness {
        Harness::ClaudeCode => "claude",
        _ => "codex",
    };
    println!(
        "Running {} on the {} fixture (it can take up to {} s)...",
        options.harness,
        options.fixture.name(),
        iskillo_core::EXPLAIN_TIME_LIMIT.as_secs()
    );
    println!(
        "Fixture written to: {}",
        check::shown_path(prepared.folder(), home.as_deref())
    );
    match found_on_path(program) {
        Some(found) => println!(
            "Found on PATH as: {}",
            check::shown_path(&found, home.as_deref())
        ),
        None => println!("Not found on PATH by name: {program}"),
    }
    // Claude Code sets CLAUDECODE in every process it starts (its Bash tool,
    // hooks, IDE terminals; code.claude.com/docs/en/env-vars), and the app
    // never runs with it.
    if std::env::var_os("CLAUDECODE").is_some() {
        println!(
            "Note: this runs inside a Claude Code session (CLAUDECODE is set), unlike the app. \
             For the real check, run it from a plain terminal."
        );
    }
    for note in check::key_notes(options.harness, |name| std::env::var_os(name).is_some()) {
        println!("{note}");
    }
    println!();
    let _ = io::stdout().flush();

    // Exactly the runner the app uses (`Environment::for_this_machine`), with
    // a watch around its process runner.
    let report = prepared.run(options.harness, options.keep, |watch| {
        HarnessExplainRunner::for_this_machine_through(|process| watch.around(process))
    });
    let mut out = io::stdout().lock();
    if let Err(error) = report.print(&mut out, options.show_stderr, home.as_deref()) {
        eprintln!("Couldn't print the report: {error}");
    }
    ExitCode::from(report.exit_code())
}

/// The first file on the `PATH` the runner would start for `program`, as far
/// as a look can tell (on Windows, `program.exe`, then the npm shim
/// `program.cmd`, which the runner falls back to). Only looks; runs nothing.
fn found_on_path(program: &str) -> Option<PathBuf> {
    let folders: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH")?).collect();
    let names: Vec<String> = if cfg!(windows) {
        vec![format!("{program}.exe"), format!("{program}.cmd")]
    } else {
        vec![program.to_owned()]
    };
    names.iter().find_map(|name| {
        folders
            .iter()
            .map(|folder| folder.join(name))
            .find(|path| path.is_file())
    })
}
