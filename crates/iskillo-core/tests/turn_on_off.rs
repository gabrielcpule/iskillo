//! Turning a Claude Code Skill on or off at Global scope: a plan that says
//! what will change, then an apply that writes exactly that to Claude Code's
//! own switch, `skillOverrides` in `~/.claude/settings.json` (ADR 0002).

use iskillo_core::inventory::{Scope, State};
use iskillo_core::{Change, Environment, Harness, Iskillo, TurnError};
use iskillo_testkit::FakeHome;
use std::fs;

const SETTINGS: &str = ".claude/settings.json";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn turn(iskillo: &Iskillo, skill: &str, on: bool) {
    let plan = iskillo
        .plan_turn(skill, Harness::ClaudeCode, Scope::Global, on)
        .unwrap_or_else(|e| panic!("planning {skill}: {e}"));
    iskillo
        .apply(&plan)
        .unwrap_or_else(|e| panic!("applying {skill}: {e}"));
}

fn claude_state(iskillo: &Iskillo, name: &str) -> State {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.name == name)
        .and_then(|item| item.entry(Harness::ClaudeCode))
        .unwrap_or_else(|| panic!("no Claude Code entry for {name}"))
        .state
}

#[test]
fn turning_a_skill_off_adds_it_to_skill_overrides_and_changes_nothing_else() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    turn(&iskillo, "csv-wrangler", false);

    assert_eq!(
        read(&home, SETTINGS),
        r#"{
  "$schema": "https://json.schemastore.org/claude-code-settings.json",
  "model": "opus",
  "permissions": {
    "allow": [
      "Bash(git status)"
    ]
  },
  "skillOverrides": {
    "legacy-deploy": "off",
    "chart-maker": "off",
    "csv-wrangler": "off"
  },
  "enabledPlugins": {
    "commit-helper@acme-tools": true,
    "pdf-kit@acme-tools": false
  }
}
"#
    );
    assert_eq!(claude_state(&iskillo, "csv-wrangler"), State::Off);
}

#[test]
fn turning_a_skill_on_removes_its_key_and_changes_nothing_else() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    turn(&iskillo, "legacy-deploy", true);

    assert_eq!(
        read(&home, SETTINGS),
        r#"{
  "$schema": "https://json.schemastore.org/claude-code-settings.json",
  "model": "opus",
  "permissions": {
    "allow": [
      "Bash(git status)"
    ]
  },
  "skillOverrides": {
    "chart-maker": "off"
  },
  "enabledPlugins": {
    "commit-helper@acme-tools": true,
    "pdf-kit@acme-tools": false
  }
}
"#
    );
    assert_eq!(claude_state(&iskillo, "legacy-deploy"), State::On);
}

#[test]
fn turning_a_skill_off_and_on_again_leaves_the_file_byte_identical() {
    // Four-space indents, a key order of its own and no final newline.
    let original = "{\n    \"skillOverrides\": {\n        \"zeta\": \"off\"\n    },\n    \"model\": \"sonnet\",\n    \"env\": { \"A\": \"1\" }\n}";
    let home = FakeHome::empty();
    home.write(".claude/settings.json", original);
    home.write(
        ".claude/skills/alpha/SKILL.md",
        "---\nname: alpha\ndescription: A.\n---\n",
    );
    let iskillo = open(&home);

    turn(&iskillo, "alpha", false);
    assert_eq!(
        read(&home, SETTINGS),
        "{\n    \"skillOverrides\": {\n        \"zeta\": \"off\",\n        \"alpha\": \"off\"\n    },\n    \"model\": \"sonnet\",\n    \"env\": { \"A\": \"1\" }\n}"
    );
    turn(&iskillo, "alpha", true);

    assert_eq!(read(&home, SETTINGS), original);
}

#[test]
fn turning_on_also_removes_an_off_key_under_the_folder_name() {
    let home = FakeHome::empty();
    home.write(
        ".claude/skills/awq/SKILL.md",
        "---\nname: awq-quantization\ndescription: Quantize.\n---\n",
    );
    home.write(
        ".claude/settings.json",
        "{\n  \"skillOverrides\": {\n    \"awq\": \"off\"\n  }\n}\n",
    );
    let iskillo = open(&home);
    assert_eq!(claude_state(&iskillo, "awq-quantization"), State::Off);

    turn(&iskillo, "awq-quantization", true);

    assert_eq!(read(&home, SETTINGS), "{\n  \"skillOverrides\": {}\n}\n");
    assert_eq!(claude_state(&iskillo, "awq-quantization"), State::On);
}

#[test]
fn turning_off_creates_the_settings_file_when_there_is_none() {
    let home = FakeHome::empty();
    home.write(
        ".claude/skills/alpha/SKILL.md",
        "---\nname: alpha\ndescription: A.\n---\n",
    );
    let iskillo = open(&home);

    turn(&iskillo, "alpha", false);

    assert_eq!(
        read(&home, SETTINGS),
        "{\n  \"skillOverrides\": {\n    \"alpha\": \"off\"\n  }\n}\n"
    );
}

#[test]
fn the_plan_lists_the_harness_change_file_and_sharing_and_writes_nothing() {
    let home = FakeHome::machine();
    let before = read(&home, SETTINGS);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn(
            "orchestra/csv-wrangler",
            Harness::ClaudeCode,
            Scope::Global,
            false,
        )
        .expect("plans");

    assert_eq!(
        plan.summary,
        "Turn off csv-wrangler in Claude Code everywhere."
    );
    assert_eq!(plan.steps.len(), 1);
    let step = &plan.steps[0];
    assert_eq!(step.harness, Harness::ClaudeCode);
    assert_eq!(
        step.change,
        Change::TurnOff {
            item: "csv-wrangler".to_owned()
        }
    );
    assert_eq!(step.file.path, home.join(SETTINGS));
    assert_eq!(
        step.file.shown,
        format!(
            "~{sep}.claude{sep}settings.json",
            sep = std::path::MAIN_SEPARATOR
        )
    );
    assert_eq!(step.sharing, None);
    assert_eq!(plan.files.len(), 1);
    assert_eq!(plan.files[0].before.as_deref(), Some(before.as_str()));
    // Planning reads only.
    assert_eq!(read(&home, SETTINGS), before);
    assert!(iskillo.activity().expect("reads").is_empty());
}

#[test]
fn turning_something_on_or_off_that_cant_be_is_refused_with_a_reason() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = |skill: &str, harness: Harness, on: bool| {
        iskillo
            .plan_turn(skill, harness, Scope::Global, on)
            .expect_err("refused")
    };

    assert_eq!(
        plan("write-commit", Harness::ClaudeCode, false),
        TurnError::ManagedElsewhere {
            item: "write-commit".to_owned()
        }
    );
    assert_eq!(
        plan("no-such-skill", Harness::ClaudeCode, false),
        TurnError::NotFound("no-such-skill".to_owned())
    );
    assert_eq!(
        plan("chart-maker", Harness::ClaudeCode, false),
        TurnError::AlreadyThere {
            item: "chart-maker".to_owned(),
            harness: Harness::ClaudeCode,
            on: false
        }
    );
    assert_eq!(
        plan("csv-wrangler", Harness::OpenCode, false),
        TurnError::NotSupportedYet(Harness::OpenCode)
    );
    assert_eq!(
        plan("csv-wrangler", Harness::ClaudeCode, true).to_string(),
        "csv-wrangler is already on in Claude Code"
    );
}

#[test]
fn a_settings_file_that_isnt_valid_json_is_never_written() {
    let home = FakeHome::machine();
    let broken = "{\n  \"skillOverrides\": { \"chart-maker\": \"off\", }\n";
    home.write(SETTINGS, broken);
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
        .expect_err("refused");

    assert!(
        matches!(error, TurnError::SettingsUnreadable { .. }),
        "{error:?}"
    );
    assert_eq!(read(&home, SETTINGS), broken);
}

/// Every entry under the home except iskillo's data folder: its path, and
/// where it points when it's a link.
fn entries(
    home: &FakeHome,
    data_dir: &std::path::Path,
) -> Vec<(std::path::PathBuf, Option<std::path::PathBuf>)> {
    fn walk(
        folder: &std::path::Path,
        skip: &std::path::Path,
        out: &mut Vec<(std::path::PathBuf, Option<std::path::PathBuf>)>,
    ) {
        let mut listing: Vec<_> = fs::read_dir(folder)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        listing.sort();
        for path in listing {
            if path.starts_with(skip) {
                continue;
            }
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.push((path.clone(), fs::read_link(&path).ok()));
            } else {
                out.push((path.clone(), None));
                if meta.is_dir() {
                    walk(&path, skip, out);
                }
            }
        }
    }
    let mut out = Vec::new();
    walk(home.path(), data_dir, &mut out);
    out
}

#[test]
fn turning_skills_off_and_on_never_deletes_a_link_or_a_file() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let before = entries(&home, iskillo.data_dir());

    for skill in ["csv-wrangler", "release-notes", "meeting-notes"] {
        turn(&iskillo, skill, false);
    }
    for skill in ["chart-maker", "legacy-deploy", "csv-wrangler"] {
        turn(&iskillo, skill, true);
    }

    let after = entries(&home, iskillo.data_dir());
    let gone: Vec<_> = before.iter().filter(|e| !after.contains(e)).collect();
    assert!(gone.is_empty(), "deleted or changed: {gone:?}");
}

#[cfg(unix)]
#[test]
fn a_settings_file_that_is_a_link_stays_a_link_and_its_target_is_written() {
    let home = FakeHome::machine();
    let original = read(&home, SETTINGS);
    home.write("dotfiles/claude-settings.json", &original);
    fs::remove_file(home.join(SETTINGS)).unwrap();
    std::os::unix::fs::symlink(
        home.join("dotfiles/claude-settings.json"),
        home.join(SETTINGS),
    )
    .unwrap();
    let iskillo = open(&home);

    turn(&iskillo, "csv-wrangler", false);

    assert!(
        fs::symlink_metadata(home.join(SETTINGS))
            .unwrap()
            .file_type()
            .is_symlink()
    );
    assert!(read(&home, "dotfiles/claude-settings.json").contains("\"csv-wrangler\": \"off\""));
}
