//! Check my setup: a Safety Check over what's already installed, plus the
//! setup-level Findings only a whole machine shows (AI tools that disagree,
//! Skills seen twice, folders an AI tool ignores, broken links). It reads
//! only; the one fix it offers goes through plan, apply and Undo.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::safety::Severity;
use iskillo_core::{Environment, Harness, Iskillo, SetupFindingKind};
use iskillo_testkit::FakeHome;
use std::fs;

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

/// The machine, with release-notes and sql-formatter turned off in Claude
/// Code only. Codex and OpenCode read them from the Library natively, so
/// they're still on there.
fn machine_with_two_off_in_claude_code() -> FakeHome {
    let home = FakeHome::machine();
    let settings = fs::read_to_string(home.join(".claude/settings.json")).unwrap();
    home.write(
        ".claude/settings.json",
        &settings.replace(
            r#""chart-maker": "off""#,
            r#""chart-maker": "off",
    "release-notes": "off",
    "sql-formatter": "off""#,
        ),
    );
    home
}

fn state(iskillo: &Iskillo, name: &str, harness: Harness) -> State {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.name == name)
        .and_then(|item| item.entry(harness))
        .unwrap_or_else(|| panic!("no {harness} entry for {name}"))
        .state
}

#[test]
fn skills_off_in_claude_code_but_on_where_the_library_is_read_natively_are_one_finding() {
    let home = machine_with_two_off_in_claude_code();
    let iskillo = open(&home);

    let check = iskillo.check_my_setup();

    let mismatch = check
        .findings
        .iter()
        .find(|f| f.title == "2 skills are off in Claude Code but still on in Codex and OpenCode")
        .unwrap_or_else(|| panic!("no mismatch finding in {:#?}", check.findings));
    assert_eq!(mismatch.severity, Severity::Info);
    assert_eq!(
        mismatch.kind,
        SetupFindingKind::Mismatch {
            off_in: vec![Harness::ClaudeCode],
            on_in: vec![Harness::Codex, Harness::OpenCode],
            skills: vec!["release-notes".to_owned(), "sql-formatter".to_owned()],
        }
    );
    let fix = mismatch.fix.as_ref().expect("offers a fix");
    assert_eq!(fix.label, "Turn them off in Codex and OpenCode too");

    // chart-maker is off in Claude Code too, but only OpenCode sees it (Codex
    // can't see Orchestra's folder): a finding of its own, worded for that.
    assert!(
        check
            .findings
            .iter()
            .any(|f| f.title == "1 skill is off in Claude Code but still on in OpenCode"),
        "{:#?}",
        check.findings
    );
}

#[test]
fn the_mismatch_fix_turns_them_off_in_the_others_as_one_change_with_its_own_undo() {
    let home = machine_with_two_off_in_claude_code();
    let codex_before = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    let opencode_before = fs::read_to_string(home.join(".config/opencode/opencode.jsonc")).unwrap();
    let iskillo = open(&home);
    let id = iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| f.title.starts_with("2 skills are off in Claude Code"))
        .expect("the mismatch finding")
        .id;

    let plan = iskillo.plan_setup_fix(&id).expect("plans the fix");
    let entry = iskillo.apply(&plan).expect("applies");

    for name in ["release-notes", "sql-formatter"] {
        assert_eq!(state(&iskillo, name, Harness::Codex), State::Off, "{name}");
        assert_eq!(state(&iskillo, name, Harness::OpenCode), State::Off, "{name}");
    }
    assert_eq!(entry.steps.len(), 4, "two skills in two AI tools");
    assert_eq!(entry.files.len(), 2, "one settings file per AI tool");
    assert!(
        !iskillo
            .check_my_setup()
            .findings
            .iter()
            .any(|f| f.id == id),
        "the finding is gone once fixed"
    );

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(
        fs::read_to_string(home.join(".codex/config.toml")).unwrap(),
        codex_before
    );
    assert_eq!(
        fs::read_to_string(home.join(".config/opencode/opencode.jsonc")).unwrap(),
        opencode_before
    );
    assert_eq!(state(&iskillo, "release-notes", Harness::Codex), State::On);
}
