//! `iskillo pin|unpin <skill> --tool <tool>`, driven in-process over the
//! core's stand-ins against a fake home.

use iskillo_core::Environment;
use iskillo_testkit::FakeHome;

/// A line as the CLI prints it here: shown paths use this platform's
/// separator (`~\.claude\...` on Windows). The lines it is used on have
/// no other `/`.
fn shown(line: &str) -> String {
    line.replace('/', std::path::MAIN_SEPARATOR_STR)
}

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

// --- #82: a Project's view says a Skill is pinned Everywhere ----------------

#[test]
fn a_projects_list_says_which_skills_are_pinned_everywhere() {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .library()
        .projects()
        .build();
    for tool in ["claude", "codex"] {
        let (code, _, stderr) = iskillo(&home, &["pin", "release-notes", "--tool", tool]);
        assert_eq!(code, 0, "{stderr}");
    }
    let acme = home
        .join(iskillo_testkit::names::ACME_WEB)
        .display()
        .to_string();

    let (code, stdout, stderr) = iskillo(&home, &["list", "--project", &acme]);

    assert_eq!(code, 0, "{stderr}");
    // Each copy's cell keeps its state in the project and says so; acme-web
    // turns release-notes off just for me in Claude Code, by name.
    let copies: Vec<&str> = stdout
        .lines()
        .filter(|line| line.starts_with("  release-notes ") && line.contains("pinned"))
        .collect();
    assert_eq!(copies.len(), 2, "{stdout}");
    assert!(
        copies
            .iter()
            .any(|line| line.contains("off (just me), pinned Everywhere")),
        "{stdout}"
    );
    assert!(
        copies
            .iter()
            .any(|line| line.contains("on, pinned Everywhere")),
        "{stdout}"
    );
    assert!(
        stdout.contains("Pinned Everywhere: a pin is the same in every project, so it can't be set or changed for this one."),
        "{stdout}"
    );
    assert!(
        stdout.contains(&shown("  release-notes in Claude Code: the frozen copy at ~/.claude/skills/release-notes (`iskillo unpin release-notes --tool claude` unpins it Everywhere)")),
        "{stdout}"
    );
    assert!(
        stdout.contains(&shown("  release-notes in Codex: the frozen copy at ~/.codex/skills/release-notes (`iskillo unpin release-notes --tool codex` unpins it Everywhere)")),
        "{stdout}"
    );

    let (code, stdout, stderr) = iskillo(&home, &["list", "--project", &acme, "--json"]);
    assert_eq!(code, 0, "{stderr}");
    let json: serde_json::Value = serde_json::from_str(&stdout).expect("json");
    let pinned: Vec<(String, String)> = json["skills"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|group| group["items"].as_array().unwrap())
        .flat_map(|item| {
            item["harnesses"]
                .as_array()
                .unwrap()
                .iter()
                .filter(|entry| entry["placement"] == "pinned")
                .map(|entry| {
                    (
                        item["id"].as_str().unwrap().to_owned(),
                        entry["harness"].as_str().unwrap().to_owned(),
                    )
                })
                .collect::<Vec<_>>()
        })
        .collect::<std::collections::BTreeSet<_>>()
        .into_iter()
        .collect::<Vec<_>>();
    assert_eq!(
        pinned,
        [
            ("folder/release-notes".to_owned(), "claude".to_owned()),
            ("folder:codex/release-notes".to_owned(), "codex".to_owned()),
        ],
        "{stdout}"
    );
}

#[test]
fn a_projects_list_says_a_copy_whose_library_skill_is_gone_can_only_be_removed() {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .library()
        .projects()
        .build();
    let (code, _, stderr) = iskillo(&home, &["pin", "release-notes", "--tool", "claude"]);
    assert_eq!(code, 0, "{stderr}");
    let (code, _, stderr) = iskillo(&home, &["uninstall", "release-notes"]);
    assert_eq!(code, 0, "{stderr}");
    let acme = home
        .join(iskillo_testkit::names::ACME_WEB)
        .display()
        .to_string();

    let (code, stdout, stderr) = iskillo(&home, &["list", "--project", &acme]);

    assert_eq!(code, 0, "{stderr}");
    assert!(
        stdout.contains(&shown("  release-notes in Claude Code: the frozen copy at ~/.claude/skills/release-notes (its library skill is gone, so `iskillo unpin release-notes --tool claude --remove` removes the copy)")),
        "{stdout}"
    );
    assert!(!stdout.contains("unpins it Everywhere"), "{stdout}");
    // The command it names works.
    let (code, stdout, stderr) = iskillo(
        &home,
        &["unpin", "release-notes", "--tool", "claude", "--remove"],
    );
    assert_eq!(code, 0, "{stderr}");
    assert!(stdout.contains("Removed the pinned copy"), "{stdout}");
}
