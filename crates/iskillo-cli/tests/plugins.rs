//! `iskillo plugins` and `iskillo off|on --plugin <name@marketplace>`,
//! driven in-process over the core's stand-ins against a fake home. Nothing
//! here touches the real home folder.

use iskillo_core::Environment;
use iskillo_testkit::FakeHome;
use std::fs;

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

fn line_with<'a>(stdout: &'a str, text: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.contains(text))
        .unwrap_or_else(|| panic!("no line with {text:?} in:\n{stdout}"))
}

#[test]
fn a_just_me_plugin_change_to_a_settings_file_git_tracks_points_to_shared() {
    let home = FakeHome::machine();
    let dir = home.join("code/team-app");
    home.write("code/team-app/.claude/settings.local.json", "{}\n");
    for args in [&["init", "-q"][..], &["add", "-f", "."]] {
        let status = std::process::Command::new("git")
            .args(args)
            .current_dir(&dir)
            .env("HOME", home.path())
            .env("USERPROFILE", home.path())
            .env("XDG_CONFIG_HOME", home.join(".config"))
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env_remove("GIT_CONFIG_GLOBAL")
            .env_remove("GIT_DIR")
            .env_remove("GIT_WORK_TREE")
            .status()
            .expect("git runs");
        assert!(status.success(), "git {args:?}");
    }
    let project = dir.to_string_lossy().into_owned();
    let off = [
        "off",
        "--plugin",
        "commit-helper@acme-tools",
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

#[test]
fn plugins_lists_each_ai_tools_plugins_with_version_contents_and_state() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["plugins"]);

    assert!(stdout.starts_with("Plugins, everywhere"), "{stdout}");
    let helper = line_with(&stdout, "commit-helper@acme-tools");
    assert!(helper.contains("1.2.0"), "{helper}");
    assert!(helper.contains("on"), "{helper}");
    assert!(
        line_with(&stdout, "commit-helper@acme-tools")
            .contains("1 skill, 2 commands, 1 agent, 1 hook"),
        "{stdout}"
    );
    assert!(line_with(&stdout, "pdf-kit@acme-tools").contains("off"));
    assert!(stdout.contains("Codex"), "{stdout}");
    assert!(
        line_with(&stdout, "visualize@openai-curated-remote").contains("managed elsewhere"),
        "{stdout}"
    );
    assert!(
        stdout.contains("Hooks run commands; iskillo shows them but doesn't manage them."),
        "{stdout}"
    );
}

#[test]
fn plugins_json_is_the_core_s_list() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["plugins", "--json"]);

    let json: serde_json::Value = serde_json::from_str(&stdout).expect("JSON");
    assert!(json["groups"].as_array().is_some_and(|g| !g.is_empty()));
}

#[test]
fn off_plugin_turns_a_plugin_off_with_its_tools_own_switch_and_undo_puts_it_back() {
    let home = FakeHome::machine();
    let original = fs::read_to_string(home.join(".codex/config.toml")).unwrap();

    let stdout = ok(
        &home,
        &["off", "--plugin", "lint-pack@acme-tools", "--tool", "codex"],
    );

    assert!(
        stdout.starts_with("Turned off lint-pack in Codex everywhere."),
        "{stdout}"
    );
    assert!(
        stdout.contains("Restart Codex to pick this up."),
        "{stdout}"
    );
    assert!(
        fs::read_to_string(home.join(".codex/config.toml"))
            .unwrap()
            .contains("[plugins.\"lint-pack@acme-tools\"]\nenabled = false")
    );
    ok(&home, &["undo", "1"]);
    assert_eq!(
        fs::read_to_string(home.join(".codex/config.toml")).unwrap(),
        original
    );
}

#[test]
fn on_plugin_in_claude_code_says_how_it_takes_effect() {
    let home = FakeHome::machine();

    let stdout = ok(&home, &["on", "--plugin", "pdf-kit@acme-tools"]);

    assert!(
        stdout.contains("Takes effect in new Claude Code sessions, or after /reload-plugins."),
        "{stdout}"
    );
}

#[test]
fn a_skill_or_a_plugin_is_needed_but_not_both() {
    let home = FakeHome::machine();

    let (neither, _, _) = iskillo(&home, &["off"]);
    let (both, _, _) = iskillo(
        &home,
        &["off", "csv-wrangler", "--plugin", "pdf-kit@acme-tools"],
    );

    assert_eq!(neither, 2);
    assert_eq!(both, 2);
}
