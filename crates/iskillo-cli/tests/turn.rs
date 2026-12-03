//! `iskillo off|on <skill>`, `iskillo activity` and `iskillo undo <entry>`,
//! driven in-process over the core's stand-ins against a fake home. Nothing
//! here touches the real home folder: the stand-in keeps iskillo's data
//! folder inside the fake home too.

use iskillo_core::Environment;
use iskillo_testkit::FakeHome;
use std::fs;

const SETTINGS: &str = ".claude/settings.json";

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

fn settings(home: &FakeHome) -> String {
    fs::read_to_string(home.join(SETTINGS)).expect("settings")
}

#[test]
fn off_turns_a_skill_off_and_says_how_to_undo_it() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["off", "csv-wrangler"]);

    assert!(settings(&home).contains("\"csv-wrangler\": \"off\""));
    assert!(
        stdout.starts_with("Turned off csv-wrangler in Claude Code everywhere."),
        "{stdout}"
    );
    assert!(stdout.contains("settings.json"), "{stdout}");
    assert!(
        stdout.contains("Takes effect in new Claude Code sessions."),
        "{stdout}"
    );
    assert!(stdout.contains("iskillo undo 1"), "{stdout}");
}

#[test]
fn on_turns_a_skill_back_on() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["on", "legacy-deploy"]);

    assert!(!settings(&home).contains("legacy-deploy"));
    assert!(
        stdout.starts_with("Turned on legacy-deploy in Claude Code everywhere."),
        "{stdout}"
    );
}

#[test]
fn tool_codex_turns_a_skill_off_and_on_in_config_toml() {
    let home = FakeHome::machine();
    let config = || fs::read_to_string(home.join(".codex/config.toml")).expect("config.toml");
    let original = config();
    let claude_settings = settings(&home);

    let stdout = ok(&home, &["off", "release-notes", "--tool", "codex"]);

    assert!(
        stdout.starts_with("Turned off release-notes in Codex everywhere."),
        "{stdout}"
    );
    assert!(stdout.contains("config.toml"), "{stdout}");
    assert!(
        stdout.contains("Restart Codex to pick this up."),
        "{stdout}"
    );
    assert!(config().starts_with(&original), "{}", config());
    assert!(config().contains("release-notes"), "{}", config());
    assert_eq!(settings(&home), claude_settings);

    ok(&home, &["on", "release-notes", "--tool", "codex"]);
    assert_eq!(config(), original);

    let (code, _, stderr) = iskillo(&home, &["off", "csv-wrangler", "--tool", "codex"]);
    assert_eq!(code, 1);
    assert!(
        stderr.contains("Codex doesn't load csv-wrangler"),
        "{stderr}"
    );
}

#[test]
fn dry_run_shows_the_plan_and_changes_nothing() {
    let home = FakeHome::machine();
    let before = settings(&home);

    let stdout = ok(&home, &["off", "csv-wrangler", "--dry-run"]);

    assert!(
        stdout.starts_with("Would turn off csv-wrangler in Claude Code everywhere."),
        "{stdout}"
    );
    assert!(stdout.contains("Nothing was changed."), "{stdout}");
    assert_eq!(settings(&home), before);
    assert!(ok(&home, &["activity"]).contains("Nothing changed yet"));
}

#[test]
fn activity_lists_changes_newest_first_and_undo_marks_them_undone() {
    let home = FakeHome::machine();
    let original = settings(&home);
    ok(&home, &["off", "csv-wrangler"]);
    ok(&home, &["on", "legacy-deploy"]);

    let listed = ok(&home, &["activity"]);
    let first = listed.find("#2").expect("entry 2");
    let second = listed.find("#1").expect("entry 1");
    assert!(first < second, "{listed}");
    assert!(listed.contains("Turned on legacy-deploy"), "{listed}");
    assert!(listed.contains("Turned off csv-wrangler"), "{listed}");

    let undone = ok(&home, &["undo", "2"]);
    assert!(undone.starts_with("Undid #2"), "{undone}");
    ok(&home, &["undo", "1"]);

    assert_eq!(settings(&home), original);
    let listed = ok(&home, &["activity"]);
    assert_eq!(listed.matches("undone at").count(), 2, "{listed}");
}

/// Marks Activity entry 1 as iskillo leaves it when it stops partway
/// through the change (`unfinished`) or through its Undo (`undoing`).
fn mark_stopped(home: &FakeHome, field: &str) {
    let log = Environment::stand_in(home.path())
        .data_dir
        .join("activity.json");
    let mut json: serde_json::Value =
        serde_json::from_str(&fs::read_to_string(&log).expect("a log")).expect("valid JSON");
    json["entries"][0][field] = serde_json::Value::Bool(true);
    fs::write(&log, json.to_string()).expect("writes the log");
}

#[test]
fn activity_says_when_a_change_stopped_partway_and_undo_puts_it_back() {
    let home = FakeHome::machine();
    let original = settings(&home);
    ok(&home, &["off", "csv-wrangler"]);
    mark_stopped(&home, "unfinished");

    let listed = ok(&home, &["activity"]);
    assert!(
        listed.contains("#1  2026-11-25 00:00 UTC  Didn't finish: Turned off csv-wrangler"),
        "{listed}"
    );
    assert!(
        listed.contains("iskillo stopped partway. Undo puts back what it changed: iskillo undo 1"),
        "{listed}"
    );

    ok(&home, &["undo", "1"]);
    assert_eq!(settings(&home), original);
    let listed = ok(&home, &["activity"]);
    assert!(!listed.contains("Didn't finish"), "{listed}");
}

#[test]
fn activity_says_when_an_undo_stopped_partway_and_how_to_finish_it() {
    let home = FakeHome::machine();
    ok(&home, &["off", "csv-wrangler"]);
    mark_stopped(&home, "undoing");

    let listed = ok(&home, &["activity"]);
    assert!(
        listed.contains("Its undo stopped partway. Finish it with: iskillo undo 1"),
        "{listed}"
    );
}

#[test]
fn activity_json_prints_the_core_entries() {
    let home = FakeHome::machine();
    ok(&home, &["off", "csv-wrangler"]);

    let json: serde_json::Value =
        serde_json::from_str(&ok(&home, &["activity", "--json"])).expect("valid JSON");

    assert_eq!(json[0]["id"], 1);
    assert_eq!(json[0]["steps"][0]["harness"], "claude");
    assert_eq!(
        json[0]["steps"][0]["change"],
        serde_json::json!({ "kind": "turnOff", "item": "csv-wrangler" })
    );
    assert_eq!(json[0]["undoneAt"], serde_json::Value::Null);
}

#[test]
fn a_refusal_is_explained_and_exits_with_1() {
    let home = FakeHome::machine();

    let (code, _, stderr) = iskillo(&home, &["off", "write-commit"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("managed elsewhere"), "{stderr}");

    let (code, _, stderr) = iskillo(&home, &["undo", "7"]);
    assert_eq!(code, 1);
    assert!(stderr.contains("no Activity entry 7"), "{stderr}");
}

#[test]
fn off_and_on_with_tool_opencode_switch_opencodes_permission_rule() {
    let home = FakeHome::machine();
    let jsonc = || fs::read_to_string(home.join(".config/opencode/opencode.jsonc")).unwrap();
    let original = jsonc();
    let claude_before = settings(&home);

    let stdout = ok(&home, &["off", "csv-wrangler", "--tool", "opencode"]);

    assert!(
        jsonc().contains("\"resource\": \"csv-wrangler\""),
        "{}",
        jsonc()
    );
    assert_eq!(settings(&home), claude_before);
    assert!(
        stdout.starts_with("Turned off csv-wrangler in OpenCode everywhere."),
        "{stdout}"
    );
    assert!(stdout.contains("opencode.jsonc"), "{stdout}");
    assert!(
        stdout.contains("Takes effect once OpenCode reloads its settings: run opencode reload."),
        "{stdout}"
    );

    let stdout = ok(&home, &["on", "csv-wrangler", "--tool", "opencode"]);
    assert!(
        stdout.starts_with("Turned on csv-wrangler in OpenCode everywhere."),
        "{stdout}"
    );
    assert_eq!(jsonc(), original);

    ok(&home, &["undo", "2"]);
    ok(&home, &["undo", "1"]);
    assert_eq!(jsonc(), original);
}

#[test]
fn undo_refuses_when_the_setting_changed_since() {
    let home = FakeHome::machine();
    ok(&home, &["off", "csv-wrangler"]);
    let edited = settings(&home).replace("\"csv-wrangler\": \"off\"", "\"csv-wrangler\": \"on\"");
    home.write(SETTINGS, &edited);

    let (code, _, stderr) = iskillo(&home, &["undo", "1"]);

    assert_eq!(code, 1);
    assert!(stderr.contains("has changed since"), "{stderr}");
    assert_eq!(settings(&home), edited);
}

/// Runs `git` in `dir` with only the fake home's config.
fn git(home: &FakeHome, dir: &std::path::Path, args: &[&str]) {
    let status = home.git(dir, args).status().expect("git runs");
    assert!(status.success(), "git {args:?}");
}

#[test]
fn a_just_me_change_to_a_settings_file_git_tracks_is_refused_and_points_to_shared() {
    let home = FakeHome::machine();
    let dir = home.join("code/team-app");
    fs::create_dir_all(dir.join(".claude")).unwrap();
    fs::write(dir.join(".claude/settings.local.json"), "{}\n").unwrap();
    git(&home, &dir, &["init", "-q"]);
    git(&home, &dir, &["add", "."]);
    git(&home, &dir, &["commit", "-q", "-m", "first"]);
    let project = dir.to_string_lossy().into_owned();

    let (code, _, stderr) = iskillo(&home, &["off", "csv-wrangler", "--project", &project]);

    assert_eq!(code, 1);
    assert!(
        stderr.contains(
            "settings.local.json is shared through git, so it can't hold a Just-me setting"
        ),
        "{stderr}"
    );
    assert!(stderr.contains("--shared"), "{stderr}");
    let stdout = ok(
        &home,
        &["off", "csv-wrangler", "--project", &project, "--shared"],
    );
    assert!(stdout.contains("(shared via git)"), "{stdout}");
}

#[test]
fn a_just_me_mcp_change_to_a_settings_file_git_tracks_points_to_shared_too() {
    let home = FakeHome::machine();
    let dir = home.join("code/team-app");
    home.write(
        "code/team-app/.mcp.json",
        r#"{ "mcpServers": { "team-search": { "type": "http", "url": "https://search.example/mcp" } } }"#,
    );
    home.write("code/team-app/.claude/settings.local.json", "{}\n");
    git(&home, &dir, &["init", "-q"]);
    git(&home, &dir, &["add", "."]);
    let project = dir.to_string_lossy().into_owned();
    let off = [
        "off",
        "team-search",
        "--mcp",
        "--tool",
        "claude",
        "--project",
        &project,
    ];

    let (code, _, stderr) = iskillo(&home, &off);

    assert_eq!(code, 1);
    assert!(
        stderr.contains(
            "can't hold a Just-me setting. To save it shared via git instead, add --shared."
        ),
        "{stderr}"
    );
    let stdout = ok(&home, &[&off[..], &["--shared"]].concat());
    assert!(stdout.contains("(shared via git)"), "{stdout}");
}

/// A project change OpenCode can only save in the project's own (team-shared)
/// file is refused without --shared, saying teammates would get it; with
/// --shared it's made.
#[test]
fn an_opencode_project_change_needs_shared_and_says_teammates_get_it() {
    let home = FakeHome::machine();
    let file = home.join("code/notes-cli/opencode.jsonc");
    let original = fs::read_to_string(&file).unwrap();
    let project = home.join("code/notes-cli").to_string_lossy().into_owned();
    let off = [
        "off",
        "chart-maker",
        "--tool",
        "opencode",
        "--project",
        &project,
    ];

    let (code, stdout, stderr) = iskillo(&home, &off);

    assert_eq!(code, 1, "{stdout}");
    assert!(stderr.contains("opencode.jsonc"), "{stderr}");
    assert!(stderr.contains("teammates"), "{stderr}");
    assert!(stderr.contains("add --shared"), "{stderr}");
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    let stdout = ok(&home, &[&off[..], &["--shared"]].concat());
    assert!(stdout.contains("(shared via git)"), "{stdout}");
}

/// The same for a Codex MCP server in a project: Codex keeps it in the
/// project's committed `.codex/config.toml`.
#[test]
fn a_codex_mcp_project_change_needs_shared() {
    let home = FakeHome::machine();
    let file = home.join("code/acme-web/.codex/config.toml");
    let original = fs::read_to_string(&file).unwrap();
    let project = home.join("code/acme-web").to_string_lossy().into_owned();
    let off = [
        "off",
        "acme-search",
        "--mcp",
        "--tool",
        "codex",
        "--project",
        &project,
    ];

    let (code, _, stderr) = iskillo(&home, &off);

    assert_eq!(code, 1);
    assert!(stderr.contains("teammates"), "{stderr}");
    assert!(stderr.contains("add --shared"), "{stderr}");
    assert_eq!(fs::read_to_string(&file).unwrap(), original);
    ok(&home, &[&off[..], &["--shared"]].concat());
}
