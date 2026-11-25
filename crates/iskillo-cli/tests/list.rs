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

    assert!(
        line_with(&stdout, "Skills, everywhere").ends_with("Claude Code  Codex"),
        "{stdout}"
    );
    // Claude Code, then Codex; a dash where Codex can't see the group.
    assert!(
        line_with(&stdout, "Orchestra").ends_with("2 of 3 on  -"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "acme-labs/agent-skills").ends_with("2 of 2 on  2 of 2 on"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "jordan-example/deploy-skills").ends_with("0 of 1 on  0 of 1 on"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "Folders you added").ends_with("1 of 1 on  -"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "commit-helper plugin").contains("managed elsewhere"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "chart-maker").ends_with("off  -"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "csv-wrangler").ends_with("on  -"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "legacy-deploy").ends_with("off  off"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "commit-style").ends_with("-  on"),
        "{stdout}"
    );
    assert!(
        line_with(&stdout, "9 skills")
            .contains("5 of 7 on in Claude Code (1 managed elsewhere); 3 of 4 on in Codex"),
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
    assert_eq!(json["harnesses"], serde_json::json!(["claude", "codex"]));
    let orchestra = &json["skills"][0];
    assert_eq!(orchestra["id"], "orchestra");
    assert_eq!(orchestra["source"]["kind"], "orchestra");
    assert_eq!(
        orchestra["counts"],
        serde_json::json!([
            { "harness": "claude", "on": 2, "of": 3, "managedElsewhere": 0 },
            { "harness": "codex", "on": 0, "of": 0, "managedElsewhere": 0 }
        ])
    );
    assert_eq!(orchestra["items"][0]["name"], "chart-maker");
    assert_eq!(orchestra["items"][0]["harnesses"][0]["state"], "off");
    assert_eq!(
        orchestra["items"][0]["unseen"],
        serde_json::json!([{ "harness": "codex", "reason": { "kind": "orchestraFolder" } }])
    );
}
