//! `iskillo clear-history`: the preview with --dry-run, then clearing, after
//! which Activity says each change can't be undone and `iskillo undo` says
//! why. Driven in-process over the core's stand-ins against a fake home.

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

#[test]
fn dry_run_says_how_many_changes_and_how_much_and_clears_nothing() {
    let home = FakeHome::machine();
    assert_eq!(iskillo(&home, &["off", "csv-wrangler"]).0, 0);
    assert_eq!(iskillo(&home, &["uninstall", "legacy-deploy"]).0, 0);

    let (code, stdout, stderr) = iskillo(&home, &["clear-history", "--dry-run"]);

    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.starts_with("Would clear the history of 2 changes (about "),
        "{stdout}"
    );
    assert!(stdout.contains("can no longer be undone"), "{stdout}");
    assert!(stdout.contains("can't be undone either"), "{stdout}");
    assert!(stdout.contains("Nothing was changed."), "{stdout}");
    let (code, _, stderr) = iskillo(&home, &["undo", "2"]);
    assert_eq!(code, 0, "still undoable: {stderr}");
}

#[test]
fn clearing_marks_activity_and_undo_says_why_it_cant() {
    let home = FakeHome::machine();
    assert_eq!(iskillo(&home, &["off", "csv-wrangler"]).0, 0);

    let (code, stdout, stderr) = iskillo(&home, &["clear-history"]);

    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.starts_with("Cleared the history of 1 change, freeing about "),
        "{stdout}"
    );
    let (_, activity, _) = iskillo(&home, &["activity"]);
    assert!(
        activity.contains("Can't be undone: history cleared."),
        "{activity}"
    );
    let (code, _, stderr) = iskillo(&home, &["undo", "1"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("its history was cleared"), "{stderr}");
}

#[test]
fn with_nothing_to_clear_it_says_so() {
    let home = FakeHome::machine();

    let (code, stdout, stderr) = iskillo(&home, &["clear-history"]);

    assert_eq!(code, 0, "{stderr}");
    assert_eq!(stdout, "There's no history to clear.\n");
}
