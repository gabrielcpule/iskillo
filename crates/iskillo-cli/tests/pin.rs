//! `iskillo pin|unpin <skill> --tool <tool>`, driven in-process over the
//! core's stand-ins against a fake home.

use iskillo_core::Environment;
use iskillo_testkit::FakeHome;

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

fn home() -> FakeHome {
    FakeHome::builder().claude_code().codex().library().build()
}

#[test]
fn dry_run_changes_nothing() {
    let home = home();

    let (code, stdout, stderr) = iskillo(
        &home,
        &["pin", "release-notes", "--tool", "claude", "--dry-run"],
    );

    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("Nothing was changed."), "{stdout}");
    assert!(stdout.contains("makes a copy at"), "{stdout}");
    assert!(stdout.contains("`npx skills update`"), "{stdout}");
    assert!(iskillo_testkit::is_link(
        &home.join(".claude/skills/release-notes")
    ));
}

#[test]
fn pin_freezes_a_copy_and_unpin_or_undo_puts_the_link_back() {
    let home = home();
    let copy = home.join(".claude/skills/release-notes");

    let (code, stdout, stderr) = iskillo(&home, &["pin", "release-notes", "--tool", "claude"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("iskillo undo 1"), "{stdout}");
    assert!(!iskillo_testkit::is_link(&copy));
    assert!(copy.join("SKILL.md").is_file());

    let (code, _, stderr) = iskillo(&home, &["undo", "1"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(iskillo_testkit::is_link(&copy));

    let (code, _, stderr) = iskillo(&home, &["pin", "release-notes", "--tool", "codex"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(home.join(".codex/skills/release-notes/SKILL.md").is_file());
    let (code, stdout, stderr) = iskillo(&home, &["unpin", "release-notes", "--tool", "codex"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("Unpinned"), "{stdout}");
    assert!(!home.join(".codex/skills/release-notes").exists());
}

#[test]
fn pin_in_opencode_is_refused_with_why() {
    let home = FakeHome::machine();

    let (code, _, stderr) = iskillo(&home, &["pin", "release-notes", "--tool", "opencode"]);

    assert_eq!(code, 1);
    assert!(stderr.contains("OpenCode"), "{stderr}");
}

#[cfg(unix)]
#[test]
fn a_pin_npx_skills_replaced_is_listed_and_can_be_forgotten() {
    let home = home();
    let copy = home.join(".claude/skills/release-notes");
    let (code, _, stderr) = iskillo(&home, &["pin", "release-notes", "--tool", "claude"]);
    assert_eq!(code, 0, "{stderr}");
    std::fs::remove_dir_all(&copy).unwrap();
    std::os::unix::fs::symlink("../../.agents/skills/release-notes", &copy).unwrap();

    let (_, stdout, _) = iskillo(&home, &["list"]);
    assert!(
        stdout.contains("npx skills replaced the copy of release-notes pinned for Claude Code"),
        "{stdout}"
    );
    let (code, stdout, stderr) = iskillo(
        &home,
        &["unpin", "release-notes", "--tool", "claude", "--forget"],
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.contains("Forgot the pin of release-notes"),
        "{stdout}"
    );
    let (_, stdout, _) = iskillo(&home, &["list"]);
    assert!(!stdout.contains("npx skills replaced"), "{stdout}");
}

#[test]
fn unpin_remove_takes_away_a_copy_left_after_uninstall() {
    let home = home();
    let (code, _, stderr) = iskillo(&home, &["pin", "release-notes", "--tool", "claude"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, _, stderr) = iskillo(&home, &["uninstall", "release-notes"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, _, stderr) = iskillo(&home, &["unpin", "release-notes", "--tool", "claude"]);
    assert_ne!(code, 0);
    assert!(stderr.contains("gone from your library"), "{stderr}");

    let (code, stdout, stderr) = iskillo(
        &home,
        &["unpin", "release-notes", "--tool", "claude", "--remove"],
    );

    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.contains("Removed the pinned copy of release-notes"),
        "{stdout}"
    );
    assert!(!home.join(".claude/skills/release-notes").exists());
}
