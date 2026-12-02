//! `iskillo tools`: list the AI tools found in the home folder. Driven
//! in-process over the core's stand-ins, so no Harness ever runs.

use iskillo_core::stand_in::ScriptedHarnessRunner;
use iskillo_core::{CommandOutput, Environment, HarnessCommand};
use iskillo_testkit::FakeHome;
use std::path::MAIN_SEPARATOR as SEP;

fn tools(home: &FakeHome, runner: ScriptedHarnessRunner) -> String {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = iskillo_cli::run(
        ["iskillo", "tools"],
        || {
            Ok(Environment {
                harness_runner: Box::new(runner),
                ..Environment::stand_in(home.path())
            })
        },
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
    String::from_utf8(stdout).expect("utf-8")
}

fn line_with<'a>(stdout: &'a str, text: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.contains(text))
        .unwrap_or_else(|| panic!("no line with {text:?} in:\n{stdout}"))
}

#[test]
fn lists_each_ai_tool_with_its_version_config_location_or_install_link() {
    let home = FakeHome::builder().claude_code().codex().build();
    home.write(".kiro/settings/mcp.json", "{}\n");
    let runner = ScriptedHarnessRunner::new().on(
        HarnessCommand::new("claude", ["--version"]),
        CommandOutput {
            exit_code: Some(0),
            stdout: "2.0.14 (Claude Code)\n".into(),
            stderr: String::new(),
        },
    );

    let stdout = tools(&home, runner);

    let claude = line_with(&stdout, "Claude Code");
    assert!(claude.contains("2.0.14"), "{claude}");
    assert!(
        claude.contains(&format!("~{SEP}.claude, ~{SEP}.claude.json")),
        "{claude}"
    );

    let codex = line_with(&stdout, "Codex");
    assert!(codex.contains("version unknown"), "{codex}");
    assert!(
        codex.contains(&format!("~{SEP}.codex{SEP}config.toml")),
        "{codex}"
    );

    let opencode = line_with(&stdout, "OpenCode");
    assert!(opencode.contains("not installed"), "{opencode}");
    assert!(opencode.contains("https://opencode.ai/docs/"), "{opencode}");

    assert!(stdout.contains("Not supported yet"), "{stdout}");
    let kiro = line_with(&stdout, "Kiro");
    assert!(kiro.contains(&format!("~{SEP}.kiro")), "{kiro}");
}

#[test]
fn says_nothing_about_unsupported_tools_when_there_are_none() {
    let home = FakeHome::machine();

    let stdout = tools(&home, ScriptedHarnessRunner::new());

    assert_eq!(stdout.lines().count(), 4, "{stdout}");
    assert!(!stdout.contains("Not supported yet"), "{stdout}");
}
