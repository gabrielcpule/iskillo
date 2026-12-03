//! `iskillo projects`, and `--project` on `list`, `on` and `off`, driven
//! in-process over the core's stand-ins against a fake home. Nothing here
//! touches the real home folder.

use iskillo_core::Environment;
use iskillo_testkit::{FakeHome, names};
use std::fs;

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

fn ok(home: &FakeHome, args: &[&str]) -> String {
    let (code, stdout, stderr) = iskillo(home, args);
    assert_eq!(code, 0, "{stderr}");
    stdout
}

fn path(home: &FakeHome, rel: &str) -> String {
    home.join(rel).display().to_string()
}

#[test]
fn projects_lists_them_most_recent_first_with_worktrees_and_the_missing_count() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["projects"]);

    let lines: Vec<&str> = stdout.lines().collect();
    assert!(lines[0].starts_with("notes-cli  "), "{stdout}");
    assert!(
        lines[0].ends_with("(Claude Code, Codex, OpenCode)"),
        "{stdout}"
    );
    assert!(lines[1].starts_with("acme-web  "), "{stdout}");
    assert!(lines[2].starts_with("  fix-login  "), "{stdout}");
    assert!(lines[2].ends_with("follows acme-web"), "{stdout}");
    assert_eq!(lines[3], "1 missing folder hidden.");
}

#[test]
fn projects_json_is_the_cores_list() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["projects", "--json"]);

    let json: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    assert_eq!(json["projects"][1]["name"], "acme-web");
    assert_eq!(
        json["projects"][1]["foundIn"],
        serde_json::json!(["claude", "codex"])
    );
    assert_eq!(json["projects"][1]["worktrees"][0]["name"], "fix-login");
    assert_eq!(json["missing"].as_array().map(Vec::len), Some(1));
}

#[test]
fn list_with_a_project_shows_its_own_settings_and_skills() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["list", "--project", &path(&home, names::ACME_WEB)]);

    assert!(stdout.starts_with("Skills in acme-web"), "{stdout}");
    assert!(stdout.contains("This project's own skills"), "{stdout}");
    let release = stdout
        .lines()
        .find(|l| l.trim_start().starts_with("release-notes"))
        .expect("release-notes row");
    assert!(release.contains("off (just me)"), "{release}");
    let sql = stdout
        .lines()
        .find(|l| l.trim_start().starts_with("sql-formatter"))
        .expect("sql-formatter row");
    assert!(sql.contains("on (shared via git)"), "{sql}");
}

#[test]
fn off_with_a_project_saves_just_for_me_and_undo_puts_it_back() {
    let home = FakeHome::machine();
    let local = home.join("code/acme-web/.claude/settings.local.json");
    let original = fs::read_to_string(&local).unwrap();

    let stdout = ok(
        &home,
        &[
            "off",
            "csv-wrangler",
            "--project",
            &path(&home, names::ACME_WEB),
        ],
    );

    assert!(
        stdout.starts_with("Turned off csv-wrangler in Claude Code in acme-web (just me)."),
        "{stdout}"
    );
    assert!(fs::read_to_string(&local).unwrap().contains("csv-wrangler"));
    ok(&home, &["undo", "1"]);
    assert_eq!(fs::read_to_string(&local).unwrap(), original);
}

#[test]
fn shared_saves_in_the_projects_committed_settings() {
    let home = FakeHome::machine();
    let shared = home.join("code/acme-web/.claude/settings.json");

    let stdout = ok(
        &home,
        &[
            "off",
            "csv-wrangler",
            "--project",
            &path(&home, names::ACME_WEB),
            "--shared",
        ],
    );

    assert!(stdout.contains("(shared via git)"), "{stdout}");
    assert!(stdout.contains("teammates get this"), "{stdout}");
    assert!(
        fs::read_to_string(&shared)
            .unwrap()
            .contains("csv-wrangler")
    );
}

#[test]
fn opencode_in_a_project_says_it_is_shared_via_git() {
    let home = FakeHome::machine();

    let stdout = ok(
        &home,
        &[
            "off",
            "chart-maker",
            "--tool",
            "opencode",
            "--project",
            &path(&home, names::NOTES_CLI),
            "--shared",
        ],
    );

    assert!(
        stdout.contains("OpenCode has no Just me setting"),
        "{stdout}"
    );
    assert!(stdout.contains("(shared via git)"), "{stdout}");
}

#[test]
fn codex_explains_it_cannot_switch_a_library_skill_for_one_project() {
    let home = FakeHome::machine();
    let config = fs::read_to_string(home.join(".codex/config.toml")).unwrap();

    let (code, _, stderr) = iskillo(
        &home,
        &[
            "off",
            "release-notes",
            "--tool",
            "codex",
            "--project",
            &path(&home, names::ACME_WEB),
        ],
    );

    assert_eq!(code, 1);
    assert!(
        stderr.contains("can't turn release-notes on or off for one project"),
        "{stderr}"
    );
    assert_eq!(
        fs::read_to_string(home.join(".codex/config.toml")).unwrap(),
        config
    );
}

#[test]
fn shared_without_a_project_is_a_usage_error() {
    let home = FakeHome::machine();

    let (code, _, stderr) = iskillo(&home, &["off", "csv-wrangler", "--shared"]);

    assert_eq!(code, 2);
    assert!(stderr.contains("--project"), "{stderr}");
}
