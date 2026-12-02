//! Detecting which Harnesses (and which tools iskillo doesn't support yet) are
//! on the machine: installed or not, version, config location, install link.

use iskillo_core::stand_in::ScriptedHarnessRunner;
use iskillo_core::{CommandOutput, DetectedHarness, Environment, Harness, HarnessCommand, Iskillo};
use iskillo_testkit::FakeHome;
use std::path::PathBuf;

fn detect(home: &FakeHome) -> Vec<DetectedHarness> {
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    iskillo.detect_harnesses().harnesses
}

fn find(found: &[DetectedHarness], harness: Harness) -> &DetectedHarness {
    found
        .iter()
        .find(|d| d.harness == harness)
        .unwrap_or_else(|| panic!("{harness} missing from {found:?}"))
}

fn config_paths(detected: &DetectedHarness) -> Vec<PathBuf> {
    detected.config.iter().map(|l| l.path.clone()).collect()
}

#[test]
fn finds_all_three_harnesses_in_a_machine_shaped_home_with_their_config_locations() {
    let home = FakeHome::machine();

    let found = detect(&home);

    assert_eq!(
        found.iter().map(|d| d.harness).collect::<Vec<_>>(),
        vec![Harness::ClaudeCode, Harness::Codex, Harness::OpenCode]
    );
    assert!(found.iter().all(|d| d.installed), "{found:?}");
    assert_eq!(
        config_paths(find(&found, Harness::ClaudeCode)),
        vec![home.join(".claude"), home.join(".claude.json")]
    );
    assert_eq!(
        config_paths(find(&found, Harness::Codex)),
        vec![home.join(".codex/config.toml")]
    );
    assert_eq!(
        config_paths(find(&found, Harness::OpenCode)),
        vec![home.join(".config/opencode/opencode.jsonc")]
    );
}

#[test]
fn a_harness_with_no_settings_is_not_installed_and_comes_with_its_official_install_link() {
    let home = FakeHome::empty();

    let found = detect(&home);

    assert_eq!(found.len(), 3);
    assert!(found.iter().all(|d| !d.installed), "{found:?}");
    assert!(found.iter().all(|d| d.config.is_empty()), "{found:?}");
    assert!(found.iter().all(|d| d.version.is_none()), "{found:?}");
    assert_eq!(
        find(&found, Harness::ClaudeCode).install_url,
        "https://code.claude.com/docs/en/setup"
    );
    assert_eq!(
        find(&found, Harness::Codex).install_url,
        "https://developers.openai.com/codex/cli"
    );
    assert_eq!(
        find(&found, Harness::OpenCode).install_url,
        "https://opencode.ai/docs/"
    );
}

#[test]
fn only_the_harnesses_whose_settings_exist_are_installed() {
    let home = FakeHome::builder().codex().build();

    let found = detect(&home);

    assert!(!find(&found, Harness::ClaudeCode).installed);
    assert!(find(&found, Harness::Codex).installed);
    assert!(!find(&found, Harness::OpenCode).installed);
}

fn printed(stdout: &str) -> CommandOutput {
    CommandOutput {
        exit_code: Some(0),
        stdout: stdout.into(),
        stderr: String::new(),
    }
}

fn detect_with(home: &FakeHome, runner: ScriptedHarnessRunner) -> Vec<DetectedHarness> {
    let environment = Environment {
        harness_runner: Box::new(runner),
        ..Environment::stand_in(home.path())
    };
    Iskillo::new(environment)
        .expect("opens")
        .detect_harnesses()
        .harnesses
}

#[test]
fn each_version_comes_from_the_harness_itself() {
    let home = FakeHome::machine();
    // What each Harness's `--version` really prints.
    let runner = ScriptedHarnessRunner::new()
        .on(
            HarnessCommand::new("claude", ["--version"]),
            printed("2.0.14 (Claude Code)\n"),
        )
        .on(
            HarnessCommand::new("codex", ["--version"]),
            printed("codex-cli 0.46.0\n"),
        )
        .on(
            HarnessCommand::new("opencode", ["--version"]),
            printed("0.15.8\n"),
        );

    let found = detect_with(&home, runner);

    assert_eq!(
        find(&found, Harness::ClaudeCode).version.as_deref(),
        Some("2.0.14")
    );
    assert_eq!(
        find(&found, Harness::Codex).version.as_deref(),
        Some("0.46.0")
    );
    assert_eq!(
        find(&found, Harness::OpenCode).version.as_deref(),
        Some("0.15.8")
    );
}

#[test]
fn when_a_harness_cant_tell_its_version_it_is_still_installed_with_the_version_unknown() {
    let home = FakeHome::machine();
    let runner = ScriptedHarnessRunner::new()
        // Fails.
        .on(
            HarnessCommand::new("claude", ["--version"]),
            CommandOutput {
                exit_code: Some(1),
                stdout: "2.0.14\n".into(),
                stderr: "error: something broke\n".into(),
            },
        )
        // Answers, but with no version in it.
        .on(
            HarnessCommand::new("codex", ["--version"]),
            printed("Welcome to Codex!\n"),
        );
    // `opencode` isn't scripted: the runner can't find it.

    let found = detect_with(&home, runner);

    for detected in &found {
        assert!(detected.installed, "{detected:?}");
        assert_eq!(detected.version, None, "{detected:?}");
    }
}

#[test]
fn a_harness_that_answers_but_has_no_settings_yet_is_installed() {
    let home = FakeHome::empty();
    let runner = ScriptedHarnessRunner::new().on(
        HarnessCommand::new("codex", ["--version"]),
        printed("codex-cli 0.46.0\n"),
    );

    let found = detect_with(&home, runner);

    let codex = find(&found, Harness::Codex);
    assert!(codex.installed);
    assert_eq!(codex.version.as_deref(), Some("0.46.0"));
    assert!(codex.config.is_empty());
    assert!(!find(&found, Harness::ClaudeCode).installed);
}

#[test]
fn a_harness_folder_without_its_config_file_is_installed_and_shown_as_the_folder() {
    let home = FakeHome::empty();
    home.write(".codex/auth.json", "{}");
    home.write(".config/opencode/opencode.json", "{}\n");

    let found = detect(&home);

    let codex = find(&found, Harness::Codex);
    assert!(codex.installed);
    assert_eq!(config_paths(codex), vec![home.join(".codex")]);
    let opencode = find(&found, Harness::OpenCode);
    assert!(opencode.installed);
    assert_eq!(
        config_paths(opencode),
        vec![home.join(".config/opencode/opencode.json")]
    );
}

#[test]
fn config_locations_are_shown_from_the_home_folder() {
    let home = FakeHome::machine();
    let sep = std::path::MAIN_SEPARATOR;

    let found = detect(&home);

    let shown: Vec<&str> = find(&found, Harness::OpenCode)
        .config
        .iter()
        .map(|l| l.shown.as_str())
        .collect();
    assert_eq!(
        shown,
        vec![format!("~{sep}.config{sep}opencode{sep}opencode.jsonc")]
    );
}

#[test]
fn ai_tools_iskillo_does_not_support_yet_are_noticed() {
    let home = FakeHome::machine();
    home.write(".continue/config.yaml", "name: Local Assistant\n");
    home.write(".kiro/settings/mcp.json", "{}\n");

    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let unsupported = iskillo.detect_harnesses().unsupported;

    assert_eq!(
        unsupported
            .iter()
            .map(|u| (u.name, u.folder.path.clone()))
            .collect::<Vec<_>>(),
        vec![
            ("Continue", home.join(".continue")),
            ("Kiro", home.join(".kiro")),
        ]
    );
}

#[test]
fn nothing_unsupported_is_reported_when_there_is_none() {
    let home = FakeHome::machine();

    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

    assert_eq!(iskillo.detect_harnesses().unsupported, vec![]);
}
