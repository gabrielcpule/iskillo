//! `--dry-run` prints what a change would do (each file by name), never a
//! settings file's text (#79): settings hold secrets. Each dry run here
//! edits a file of the machine fixture that holds one, and the output is
//! searched for it. Driven in-process against a fake home.

use iskillo_core::Environment;
use iskillo_testkit::FakeHome;

/// The secret values the machine fixture's settings files hold.
const SECRETS: [&str; 3] = [
    "wx-fixture-secret-0001",
    "docs-fixture-secret-0002",
    "acme-fixture-secret-0003",
];

/// Runs `iskillo <args>`; returns the exit code and stdout and stderr
/// together.
fn iskillo(home: &FakeHome, args: &[&str]) -> (i32, String) {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = iskillo_cli::run(
        std::iter::once(&"iskillo").chain(args),
        || Ok(Environment::stand_in(home.path())),
        &mut stdout,
        &mut stderr,
    );
    let out = String::from_utf8(stdout).expect("utf-8") + &String::from_utf8(stderr).unwrap();
    (code, out)
}

fn dry_run_holds_no_secret(home: &FakeHome, args: &[&str]) {
    let (code, out) = iskillo(home, args);
    let shown = args.join(" ");
    assert_eq!(code, 0, "`iskillo {shown}` failed");
    assert!(out.contains("Nothing was changed."), "`iskillo {shown}`");
    for (n, planted) in SECRETS.iter().enumerate() {
        assert!(
            !out.contains(planted),
            "`iskillo {shown}` prints planted value #{n} of SECRETS"
        );
    }
}

#[test]
fn no_dry_run_prints_a_settings_files_secret() {
    let home = FakeHome::machine();
    let skill = "release-notes";
    // Codex's config.toml and OpenCode's opencode.jsonc hold the servers'
    // secrets beside the skill switches these edit.
    dry_run_holds_no_secret(&home, &["off", skill, "--tool", "codex", "--dry-run"]);
    dry_run_holds_no_secret(&home, &["off", skill, "--tool", "opencode", "--dry-run"]);
    dry_run_holds_no_secret(
        &home,
        &["off", "weather", "--mcp", "--tool", "codex", "--dry-run"],
    );
    dry_run_holds_no_secret(
        &home,
        &["off", "weather", "--mcp", "--tool", "opencode", "--dry-run"],
    );
    // Turned off in Codex, its Uninstall clears that setting from config.toml.
    assert_eq!(iskillo(&home, &["off", skill, "--tool", "codex"]).0, 0);
    dry_run_holds_no_secret(&home, &["uninstall", skill, "--dry-run"]);
}
