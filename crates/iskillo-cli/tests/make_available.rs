//! `iskillo make-available <skill>...`: an Orchestra skill linked into
//! Codex's own skills folder, kept off; the preview with --dry-run.

use iskillo_core::Environment;
use iskillo_testkit::{FakeHome, is_link};

/// Runs `iskillo <args>` and returns (exit code, stdout, stderr).
fn iskillo(home: &FakeHome, args: &[&str]) -> (i32, String, String) {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = iskillo_cli::run(
        std::iter::once(&"iskillo").chain(args),
        || Ok(Environment::stand_in(home.path())),
        &mut stdout,
        &mut stderr,
    );
    (
        code,
        String::from_utf8(stdout).expect("utf-8"),
        String::from_utf8(stderr).expect("utf-8"),
    )
}

#[test]
fn dry_run_shows_the_link_and_the_switch_and_changes_nothing() {
    let home = FakeHome::machine();

    let (code, stdout, stderr) = iskillo(&home, &["make-available", "chart-maker", "--dry-run"]);

    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("chart-maker"), "{stdout}");
    assert!(stdout.contains("config.toml"), "{stdout}");
    assert!(!is_link(&home.join(".codex/skills/chart-maker")));
}

#[test]
fn it_links_the_skill_into_codex_and_can_be_undone() {
    let home = FakeHome::machine();

    let (code, _, stderr) = iskillo(&home, &["make-available", "chart-maker"]);

    assert_eq!(code, 0, "{stderr}");
    assert!(is_link(&home.join(".codex/skills/chart-maker")));
    let (code, _, stderr) = iskillo(&home, &["undo", "1"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(!is_link(&home.join(".codex/skills/chart-maker")));
}

#[test]
fn a_library_skill_is_refused_saying_codex_already_sees_it() {
    let home = FakeHome::machine();

    let (code, _, stderr) = iskillo(&home, &["make-available", "release-notes"]);

    assert_eq!(code, 1);
    assert!(
        stderr.contains("Codex already sees release-notes"),
        "{stderr}"
    );
}
