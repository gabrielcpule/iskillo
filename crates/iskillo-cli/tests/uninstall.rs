//! `iskillo uninstall <skill>`: the preview with --dry-run, then the change,
//! driven in-process over the core's stand-ins against a fake home.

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
fn dry_run_previews_every_file_and_changes_nothing() {
    let home = FakeHome::machine();

    let (code, stdout, stderr) = iskillo(&home, &["uninstall", "legacy-deploy", "--dry-run"]);

    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.starts_with("Would uninstall legacy-deploy from your library and every AI tool."),
        "{stdout}"
    );
    for file in [
        "legacy-deploy",
        ".skill-lock.json",
        "settings.json",
        "config.toml",
    ] {
        assert!(stdout.contains(file), "{file} in {stdout}");
    }
    assert!(stdout.contains("backed up"), "{stdout}");
    assert!(stdout.contains("Nothing was changed."), "{stdout}");
    assert!(home.join(".agents/skills/legacy-deploy").exists());
}

#[test]
fn uninstall_removes_it_and_says_how_to_undo_it() {
    let home = FakeHome::machine();

    let (code, stdout, stderr) = iskillo(&home, &["uninstall", "legacy-deploy"]);

    assert_eq!(code, 0, "{stderr}");
    assert!(!home.join(".agents/skills/legacy-deploy").exists());
    assert!(stdout.contains("iskillo undo 1"), "{stdout}");

    let (code, _, stderr) = iskillo(&home, &["undo", "1"]);
    assert_eq!(code, 0, "{stderr}");
    assert!(home.join(".agents/skills/legacy-deploy/SKILL.md").exists());
}

#[test]
fn a_skill_orchestra_installed_is_refused() {
    let home = FakeHome::machine();

    let (code, _, stderr) = iskillo(&home, &["uninstall", "csv-wrangler"]);

    assert_eq!(code, 1);
    assert!(stderr.contains("Uninstall it with Orchestra"), "{stderr}");
}

#[test]
fn a_name_two_library_skills_share_is_refused_naming_their_ids() {
    let home = FakeHome::machine();
    home.write(
        ".agents/skills/deploy-copy/SKILL.md",
        "---\nname: legacy-deploy\ndescription: A copy.\n---\n",
    );

    let (code, _, stderr) = iskillo(&home, &["uninstall", "legacy-deploy"]);

    assert_eq!(code, 1);
    assert!(
        stderr.contains("more than one skill in your library is called legacy-deploy"),
        "{stderr}"
    );
    assert!(home.join(".agents/skills/legacy-deploy").exists());
    assert!(home.join(".agents/skills/deploy-copy").exists());
}
