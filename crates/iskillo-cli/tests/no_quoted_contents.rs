//! A settings file that can't be parsed reaches the command line by file,
//! line and column, never by what's in it (#51): not in text, not in
//! `--json`, not in a refusal. Driven in-process against a fake home.

use iskillo_core::Environment;
use iskillo_testkit::{FakeHome, names};

const SECRET: &str = "FAKE-SECRET-";

/// Runs `iskillo <args>` and returns stdout and stderr together.
fn iskillo(home: &FakeHome, args: &[&str]) -> String {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    iskillo_cli::run(
        std::iter::once(&"iskillo").chain(args),
        || Ok(Environment::stand_in(home.path())),
        &mut stdout,
        &mut stderr,
    );
    format!(
        "{}{}",
        String::from_utf8(stdout).expect("utf-8"),
        String::from_utf8(stderr).expect("utf-8")
    )
}

/// The machine fixture with every AI tool's settings broken, Everywhere and
/// in its Projects, each holding a fake secret on the line that breaks it.
fn broken_home() -> FakeHome {
    let home = FakeHome::machine();
    let toml = |tag: &str| format!("[mcp_servers.demo]\nbearer_token = \"{SECRET}{tag}\" oops\n");
    let json = |tag: &str| format!("{{\n  \"env\": {{\"KEY\": \"{SECRET}{tag}\" oops}}\n}}\n");
    let jsonc = |tag: &str| {
        format!("{{\n  // settings\n  \"env\": {{\"KEY\": \"{SECRET}{tag}\" oops}}\n}}\n")
    };
    home.write(".codex/config.toml", &toml("cx01"));
    home.write(".claude/settings.json", &json("cc01"));
    home.write(".claude/plugins/installed_plugins.json", &json("cc02"));
    home.write(".config/opencode/opencode.jsonc", &jsonc("oc01"));
    let acme = names::ACME_WEB;
    home.write(&format!("{acme}/.codex/config.toml"), &toml("cx02"));
    home.write(
        &format!("{acme}/.claude/settings.local.json"),
        &json("cc03"),
    );
    home.write(&format!("{acme}/.mcp.json"), &json("cc04"));
    home.write(
        &format!("{}/opencode.jsonc", names::NOTES_CLI),
        &jsonc("oc02"),
    );
    home
}

fn assert_clean(args: &[&str], output: &str) {
    assert!(
        !output.contains(SECRET) && !output.contains("oops"),
        "`iskillo {}` quotes a broken file:\n{output}",
        args.join(" ")
    );
}

#[test]
fn no_command_quotes_a_broken_settings_file() {
    let home = broken_home();
    let acme = home.join(names::ACME_WEB).display().to_string();
    let notes = home.join(names::NOTES_CLI).display().to_string();
    let commands: Vec<Vec<&str>> = vec![
        vec!["list"],
        vec!["list", "--json"],
        vec!["list", "--mcp"],
        vec!["list", "--mcp", "--json"],
        vec!["list", "--project", &acme],
        vec!["list", "--project", &acme, "--json"],
        vec!["list", "--project", &notes, "--json"],
        vec!["list", "--mcp", "--project", &acme, "--json"],
        vec!["plugins"],
        vec!["plugins", "--json"],
        vec!["plugins", "--project", &acme, "--json"],
        vec!["projects"],
        vec!["projects", "--json"],
        vec!["check-setup"],
        vec!["check-setup", "--json"],
        vec!["tools"],
        vec!["off", "commit-style", "--tool", "codex"],
        vec!["off", "csv-wrangler", "--tool", "claude"],
        vec!["off", "csv-wrangler", "--tool", "opencode"],
        vec![
            "off",
            "release-notes",
            "--tool",
            "claude",
            "--project",
            &acme,
        ],
        vec![
            "off",
            "release-notes",
            "--tool",
            "codex",
            "--project",
            &acme,
        ],
        vec![
            "off",
            "csv-wrangler",
            "--tool",
            "opencode",
            "--project",
            &notes,
        ],
        vec!["off", "weather", "--mcp", "--tool", "opencode"],
        vec!["off", "weather", "--mcp", "--tool", "codex"],
        vec![
            "off",
            "acme-search",
            "--mcp",
            "--tool",
            "claude",
            "--project",
            &acme,
        ],
        vec!["off", "--plugin", "lint-pack@acme-tools", "--tool", "codex"],
        vec!["off", "--plugin", "eng-kit@acme-tools", "--tool", "claude"],
        vec!["activity"],
        vec!["activity", "--json"],
        vec!["undo", "1"],
    ];

    for args in &commands {
        let output = iskillo(&home, args);

        assert_clean(args, &output);
    }
}

#[test]
fn list_says_which_file_and_where_it_breaks() {
    let home = broken_home();

    let output = iskillo(&home, &["list"]);

    assert!(
        output.contains(&native(
            "couldn't read ~/.codex/config.toml: it isn't valid TOML (line 2, column 35)"
        )),
        "{output}"
    );
    assert!(
        output.contains(&native(
            "couldn't read ~/.claude/settings.json: it isn't valid JSON (line 2, column 37)"
        )),
        "{output}"
    );
    assert!(
        output.contains(&native("couldn't read ~/.config/opencode/opencode.jsonc: it isn't valid JSONC (line 3, column 37)")),
        "{output}"
    );
}

#[test]
fn list_mcp_says_which_settings_files_it_couldnt_read() {
    let home = broken_home();

    let output = iskillo(&home, &["list", "--mcp"]);

    assert!(
        output.contains(&native(
            "couldn't read ~/.codex/config.toml: it isn't valid TOML (line 2, column 35)"
        )),
        "{output}"
    );
}

#[test]
fn a_refused_switch_says_which_file_and_where_it_breaks() {
    let home = broken_home();

    let output = iskillo(&home, &["off", "commit-style", "--tool", "codex"]);

    assert!(
        output.contains(&native(
            "~/.codex/config.toml: it isn't valid TOML (line 2, column 35)"
        )),
        "{output}"
    );
}

/// A message as iskillo prints it on this system: it shows paths with the
/// platform's own separator (`~\.codex\config.toml` on Windows).
fn native(message: &str) -> String {
    message.replace('/', std::path::MAIN_SEPARATOR_STR)
}
