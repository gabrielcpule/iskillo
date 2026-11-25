//! `iskillo list`: the inventory, grouped by Source, as text or JSON. Driven
//! in-process over the core's stand-ins, against a fake home.

use iskillo_core::Environment;
use iskillo_testkit::{FakeHome, LinkTarget};

fn list(home: &FakeHome, args: &[&str]) -> String {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = iskillo_cli::run(
        ["iskillo", "list"].iter().chain(args),
        || Ok(Environment::stand_in(home.path())),
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
    String::from_utf8(stdout).expect("utf-8")
}

fn line_with<'a>(stdout: &'a str, text: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.contains(text))
        .unwrap_or_else(|| panic!("no line with {text:?} in:\n{stdout}"))
}

#[test]
fn prints_each_source_group_with_x_of_y_on_and_each_skills_state() {
    let home = FakeHome::machine();

    let stdout = list(&home, &[]);

    assert!(stdout.starts_with("Skills, everywhere"), "{stdout}");
    assert!(
        line_with(&stdout, "Skills, everywhere").ends_with("Claude Code  Codex  OpenCode"),
        "{stdout}"
    );
    let counts = |text: &str| -> Vec<String> {
        let line = line_with(&stdout, text);
        line[line.find(")").map_or(0, |at| at + 1)..]
            .split("  ")
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
            .collect()
    };
    // Claude Code's count, then Codex's (a dash: it can't see Orchestra's
    // folder), then OpenCode's.
    assert_eq!(
        counts("Orchestra"),
        ["2 of 3 on", "-", "3 of 3 on"],
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "Orchestra").contains("2 of 3 on"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "acme-labs/agent-skills").contains("2 of 2 on"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "jordan-example/deploy-skills").contains("0 of 1 on"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "Folders you added").contains("1 of 1 on"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "commit-helper plugin").contains("managed elsewhere"),
        "{stdout}"
    );
    let states = |name: &str| -> Vec<String> {
        line_with(&stdout, name)
            .split_whitespace()
            .skip(1)
            .map(str::to_owned)
            .collect()
    };
    assert_eq!(states("chart-maker"), ["off", "-", "on"], "{stdout}");
    assert_eq!(states("csv-wrangler"), ["on", "-", "on"], "{stdout}");
    assert_eq!(states("legacy-deploy"), ["off", "off", "off"], "{stdout}");
    assert_eq!(states("release-notes"), ["on", "on", "on"], "{stdout}");
    // Only Codex reads its own folder.
    assert_eq!(states("commit-style"), ["-", "on", "-"], "{stdout}");
    // OpenCode doesn't load a Claude Code Plugin's Skills.
    assert!(
        line_with(&stdout, "write-commit").ends_with("-"),
        "{stdout}"
    );
    let totals = line_with(&stdout, "11 skills");
    assert!(
        totals.contains("5 of 7 on in Claude Code (3 managed elsewhere)"),
        "{stdout}"
    );
    assert!(totals.contains("3 of 4 on in Codex"), "{stdout}");
    assert!(totals.contains("6 of 7 on in OpenCode"), "{stdout}");
    assert!(
        stdout.contains("OpenCode sees 6 skills twice: through more than one folder."),
        "{stdout}"
    );
}

#[test]
fn reports_a_dangling_link_under_problems() {
    let home = FakeHome::machine();
    home.link_dir(
        ".claude/skills/vanished",
        LinkTarget::InHome(".orchestra/skills/09-gone/vanished"),
    );

    let stdout = list(&home, &[]);

    assert!(stdout.contains("Problems"), "{stdout}");
    assert!(
        line_with(&stdout, "vanished").contains("points to a folder that's gone"),
        "{stdout}"
    );
}

#[test]
fn json_prints_the_core_inventory() {
    let home = FakeHome::machine();

    let stdout = list(&home, &["--json"]);

    let json: serde_json::Value = serde_json::from_str(&stdout).expect("valid JSON");
    assert_eq!(json["scope"], "global");
    assert_eq!(
        json["harnesses"],
        serde_json::json!(["claude", "codex", "opencode"])
    );
    let orchestra = &json["skills"][0];
    assert_eq!(orchestra["id"], "orchestra");
    assert_eq!(orchestra["source"]["kind"], "orchestra");
    assert_eq!(
        orchestra["counts"],
        serde_json::json!([
            { "harness": "claude", "on": 2, "of": 3, "managedElsewhere": 0 },
            { "harness": "codex", "on": 0, "of": 0, "managedElsewhere": 0 },
            { "harness": "opencode", "on": 3, "of": 3, "managedElsewhere": 0 },
        ])
    );
    assert_eq!(
        json["seenTwice"],
        serde_json::json!([
            { "harness": "claude", "skills": 0 },
            { "harness": "codex", "skills": 0 },
            { "harness": "opencode", "skills": 6 },
        ])
    );
    assert_eq!(
        orchestra["items"][1]["harnesses"][1]["seenAt"]
            .as_array()
            .map(Vec::len),
        Some(2)
    );
    assert_eq!(orchestra["items"][0]["name"], "chart-maker");
    assert_eq!(orchestra["items"][0]["harnesses"][0]["state"], "off");
    assert_eq!(
        orchestra["items"][0]["unseen"],
        serde_json::json!([{ "harness": "codex", "reason": { "kind": "orchestraFolder" } }])
    );
}
