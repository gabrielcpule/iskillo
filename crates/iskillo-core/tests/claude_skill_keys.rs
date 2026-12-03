//! Which `skillOverrides` key Claude Code honours for a Skill (#55).
//!
//! Claude Code 2.1.332 keys a Skill in `~/.claude/skills` or a Project's
//! `.claude/skills` by the name of its entry in that folder, and only shows
//! SKILL.md's `name` (see `inventory/claude_code.rs` for the evidence). A
//! Skill whose folder is `awq` and whose SKILL.md says `awq-quantization` is
//! turned off by `"awq": "off"`, and `"awq-quantization": "off"` does nothing
//! to it. These tests hold iskillo to that everywhere it reads or writes the
//! switch.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::{Environment, Harness, Iskillo, Plan, Sharing, TurnError};
use iskillo_testkit::FakeHome;
use std::fs;

const SETTINGS: &str = ".claude/settings.json";
const FOLDER: &str = "awq";
const NAME: &str = "awq-quantization";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> Option<String> {
    fs::read_to_string(home.join(rel)).ok()
}

/// A home with one Claude Code Skill whose folder and SKILL.md name differ.
fn home_with(settings: Option<&str>) -> FakeHome {
    let home = FakeHome::empty();
    home.write(
        &format!(".claude/skills/{FOLDER}/SKILL.md"),
        &format!("---\nname: {NAME}\ndescription: Quantize.\n---\n"),
    );
    if let Some(settings) = settings {
        home.write(SETTINGS, settings);
    }
    home
}

fn state_in(iskillo: &Iskillo, scope: Scope, name: &str) -> State {
    iskillo
        .inventory(scope)
        .all_skills()
        .find(|item| item.name == name)
        .and_then(|item| item.entry(Harness::ClaudeCode))
        .unwrap_or_else(|| panic!("no Claude Code entry for {name}"))
        .state
}

fn state(iskillo: &Iskillo, name: &str) -> State {
    state_in(iskillo, Scope::Global, name)
}

// --- What iskillo shows --------------------------------------------------------

#[test]
fn a_skill_is_off_when_its_folder_name_key_says_off() {
    let home = home_with(Some(r#"{ "skillOverrides": { "awq": "off" } }"#));

    assert_eq!(state(&open(&home), NAME), State::Off);
}

#[test]
fn a_key_under_the_skill_md_name_alone_doesnt_make_it_show_off() {
    let home = home_with(Some(
        r#"{ "skillOverrides": { "awq-quantization": "off" } }"#,
    ));

    assert_eq!(state(&open(&home), NAME), State::On);
}

// --- Turning on and off everywhere ------------------------------------------

fn plan(iskillo: &Iskillo, scope: Scope, on: bool) -> Result<Plan, TurnError> {
    iskillo.plan_turn(NAME, Harness::ClaudeCode, scope, on)
}

fn turn(iskillo: &Iskillo, scope: Scope, on: bool) -> u64 {
    let plan = plan(iskillo, scope, on).unwrap_or_else(|e| panic!("planning: {e}"));
    iskillo.apply(&plan).expect("applies").id
}

#[test]
fn turning_off_writes_the_folder_name_key_claude_code_honours() {
    let home = home_with(None);
    let iskillo = open(&home);

    turn(&iskillo, Scope::Global, false);

    assert_eq!(
        read(&home, SETTINGS).as_deref(),
        Some("{\n  \"skillOverrides\": {\n    \"awq\": \"off\"\n  }\n}\n")
    );
    assert_eq!(state(&iskillo, NAME), State::Off);
}

/// Both keys, as iskillo before #55 (and its installs) wrote them.
const BOTH_OFF: &str = "{\n  \"model\": \"opus\",\n  \"skillOverrides\": {\n    \"awq-quantization\": \"off\",\n    \"awq\": \"off\"\n  }\n}\n";

#[test]
fn turning_on_removes_the_folder_name_key_and_a_leftover_one_under_the_skill_md_name() {
    let home = home_with(Some(BOTH_OFF));
    let iskillo = open(&home);
    assert_eq!(state(&iskillo, NAME), State::Off);

    turn(&iskillo, Scope::Global, true);

    assert_eq!(
        read(&home, SETTINGS).as_deref(),
        Some("{\n  \"model\": \"opus\",\n  \"skillOverrides\": {}\n}\n")
    );
    assert_eq!(state(&iskillo, NAME), State::On);
}

#[test]
fn turning_on_and_off_each_undo_byte_for_byte_as_one_entry() {
    for (start, on) in [(BOTH_OFF, true), ("{\n    \"model\": \"opus\"\n}", false)] {
        let home = home_with(Some(start));
        let iskillo = open(&home);

        let id = turn(&iskillo, Scope::Global, on);
        assert_eq!(iskillo.activity().expect("reads").len(), 1);
        iskillo.undo(id).expect("undoes");

        assert_eq!(read(&home, SETTINGS).as_deref(), Some(start));
        assert_eq!(
            state(&iskillo, NAME),
            if on { State::Off } else { State::On }
        );
    }
}

// --- Collisions -----------------------------------------------------------------

/// Everything under the home that a refused change must leave as it was.
fn files(home: &FakeHome, rels: &[&str]) -> Vec<Option<String>> {
    rels.iter().map(|rel| read(home, rel)).collect()
}

#[test]
fn turning_on_is_refused_when_a_leftover_key_is_another_skills_folder_name() {
    // `awq-quantization` is the leftover key for `awq`, and the key Claude
    // Code honours for the Skill in the `awq-quantization` folder.
    let home = home_with(Some(BOTH_OFF));
    home.write(
        ".claude/skills/awq-quantization/SKILL.md",
        "---\nname: quantize-helper\n---\n",
    );
    let iskillo = open(&home);
    assert_eq!(state(&iskillo, "quantize-helper"), State::Off);

    let error = plan(&iskillo, Scope::Global, true).expect_err("refused");

    assert_eq!(
        error,
        TurnError::SameNameAsOthers {
            item: NAME.to_owned(),
            harness: Harness::ClaudeCode,
            on: true,
            others: vec!["quantize-helper".to_owned()],
        }
    );
    assert_eq!(
        error.to_string(),
        "Claude Code knows quantize-helper by the same name as awq-quantization, so turning \
         awq-quantization on would turn it on too. Nothing was written. Rename one of the skill \
         folders first."
    );
    assert_eq!(read(&home, SETTINGS).as_deref(), Some(BOTH_OFF));
}

/// A Skill everywhere and a Project's own Skill in folders both named `dup`.
fn home_with_two_dups() -> FakeHome {
    let home = FakeHome::empty();
    home.write(
        ".claude/skills/dup/SKILL.md",
        "---\nname: dup-everywhere\n---\n",
    );
    home.write(
        &format!("{PROJECT}/.claude/skills/dup/SKILL.md"),
        "---\nname: dup-here\n---\n",
    );
    // Claude Code knows the Project.
    home.write_template(
        ".claude.json",
        &format!("{{ \"projects\": {{ \"{{{{path:{PROJECT}}}}}\": {{}} }} }}\n"),
    );
    home
}

#[test]
fn turning_off_a_projects_skill_is_refused_when_one_everywhere_has_its_folder_name() {
    let home = home_with_two_dups();
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn("dup-here", Harness::ClaudeCode, project(&home), false)
        .expect_err("refused");

    assert_eq!(
        error,
        TurnError::SameNameAsOthers {
            item: "dup-here".to_owned(),
            harness: Harness::ClaudeCode,
            on: false,
            others: vec!["dup-everywhere".to_owned()],
        }
    );
    assert_eq!(
        files(&home, &[LOCAL, SHARED, SETTINGS]),
        vec![None, None, None]
    );
}

#[test]
fn turning_off_everywhere_is_refused_when_a_projects_own_skill_has_its_folder_name() {
    let home = home_with_two_dups();
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn("dup-everywhere", Harness::ClaudeCode, Scope::Global, false)
        .expect_err("refused");

    assert_eq!(
        error,
        TurnError::SameNameAsOthers {
            item: "dup-everywhere".to_owned(),
            harness: Harness::ClaudeCode,
            on: false,
            others: vec!["dup-here".to_owned()],
        }
    );
    assert_eq!(read(&home, SETTINGS), None);
}

// --- Check my setup's fix (several Skills, one change) ---------------------------

/// A Library Skill (folder `awq`, named `awq-quantization`) that Claude Code
/// sees through a link, turned off in Codex only.
fn off_in_codex_only() -> FakeHome {
    let home = FakeHome::builder().claude_code().codex().build();
    home.write(
        &format!(".agents/skills/{FOLDER}/SKILL.md"),
        &format!("---\nname: {NAME}\n---\n"),
    );
    home.link_dir(
        &format!(".claude/skills/{FOLDER}"),
        iskillo_testkit::LinkTarget::Relative(&format!("../../.agents/skills/{FOLDER}")),
    );
    home.write(SETTINGS, "{}\n");
    home.write_template(
        ".codex/config.toml",
        &format!(
            "[[skills.config]]\npath = \"{{{{path:.agents/skills/{FOLDER}/SKILL.md}}}}\"\nenabled = false\n"
        ),
    );
    home
}

fn mismatch_fix(iskillo: &Iskillo) -> Result<Plan, iskillo_core::SetupFixError> {
    let check = iskillo.check_my_setup();
    let id = check
        .findings
        .iter()
        .find(|f| f.id.starts_with("mismatch:"))
        .map(|f| f.id.clone())
        .expect("a mismatch Finding");
    iskillo.plan_setup_fix(&id)
}

#[test]
fn check_my_setups_fix_turns_it_off_in_claude_code_under_its_folder_name() {
    let home = off_in_codex_only();
    let iskillo = open(&home);

    let plan = mismatch_fix(&iskillo).expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        read(&home, SETTINGS).as_deref(),
        Some("{\n  \"skillOverrides\": {\n    \"awq\": \"off\"\n  }\n}\n")
    );
    assert_eq!(state(&iskillo, NAME), State::Off);
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, SETTINGS).as_deref(), Some("{}\n"));
}

#[test]
fn check_my_setups_fix_is_blocked_where_a_projects_own_skill_has_the_folder_name() {
    let home = off_in_codex_only();
    home.write(
        &format!("{PROJECT}/.claude/skills/{FOLDER}/SKILL.md"),
        "---\nname: our-awq\n---\n",
    );
    home.write_template(
        ".claude.json",
        &format!("{{ \"projects\": {{ \"{{{{path:{PROJECT}}}}}\": {{}} }} }}\n"),
    );
    let iskillo = open(&home);

    let error = mismatch_fix(&iskillo).expect_err("blocked");

    assert_eq!(
        error,
        iskillo_core::SetupFixError::Blocked(iskillo_core::FixBlocked::WouldAlsoTurnOff {
            harness: Harness::ClaudeCode,
            skills: vec!["our-awq".to_owned()],
        })
    );
    assert_eq!(read(&home, SETTINGS).as_deref(), Some("{}\n"));
}

// --- In a Project -------------------------------------------------------------

const PROJECT: &str = "code/app";
const LOCAL: &str = "code/app/.claude/settings.local.json";
const SHARED: &str = "code/app/.claude/settings.json";

fn project(home: &FakeHome) -> Scope {
    fs::create_dir_all(home.join(PROJECT)).unwrap();
    Scope::Project(home.join(PROJECT))
}

fn turn_as(iskillo: &Iskillo, scope: Scope, on: bool, sharing: Sharing) -> u64 {
    let plan = iskillo
        .plan_turn_as(NAME, Harness::ClaudeCode, scope, on, sharing)
        .unwrap_or_else(|e| panic!("planning: {e}"));
    iskillo.apply(&plan).expect("applies").id
}

#[test]
fn in_a_project_each_way_of_saving_writes_the_folder_name_key_and_undoes_exactly() {
    for (sharing, file) in [(Sharing::JustMe, LOCAL), (Sharing::SharedViaGit, SHARED)] {
        for (user, on, written) in [
            (None, false, "off"),
            (
                Some(r#"{ "skillOverrides": { "awq": "off" } }"#),
                true,
                "on",
            ),
        ] {
            let home = home_with(user);
            let scope = project(&home);
            let iskillo = open(&home);

            let id = turn_as(&iskillo, scope.clone(), on, sharing);

            assert_eq!(
                read(&home, file).as_deref(),
                Some(
                    format!("{{\n  \"skillOverrides\": {{\n    \"awq\": \"{written}\"\n  }}\n}}\n")
                        .as_str()
                ),
                "{sharing:?}, turning on: {on}"
            );
            let expected = if on { State::On } else { State::Off };
            assert_eq!(state_in(&iskillo, scope.clone(), NAME), expected);
            iskillo.undo(id).expect("undoes");
            assert_eq!(
                read(&home, file),
                None,
                "{sharing:?}: undo removes the file it made"
            );
        }
    }
}

fn git(home: &FakeHome, args: &[&str]) {
    let output = home
        .git(&home.join(PROJECT), args)
        .output()
        .expect("git runs");
    assert!(output.status.success(), "git {args:?}: {output:?}");
}

/// A repo at [`PROJECT`] with its own Skill, folder `own`, named `own-skill`.
fn repo_with_own_skill() -> FakeHome {
    let home = FakeHome::empty();
    home.write(
        &format!("{PROJECT}/.claude/skills/own/SKILL.md"),
        "---\nname: own-skill\ndescription: Ours.\n---\n",
    );
    git(&home, &["init", "-q"]);
    git(&home, &["add", "."]);
    git(&home, &["commit", "-q", "-m", "first"]);
    home
}

#[test]
fn just_me_in_a_git_repo_keeps_the_file_out_of_git_and_writes_the_folder_name_key() {
    let home = repo_with_own_skill();
    let scope = project(&home);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_as(
            "own-skill",
            Harness::ClaudeCode,
            scope.clone(),
            false,
            Sharing::JustMe,
        )
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        read(&home, LOCAL).as_deref(),
        Some("{\n  \"skillOverrides\": {\n    \"own\": \"off\"\n  }\n}\n")
    );
    let exclude = read(&home, &format!("{PROJECT}/.git/info/exclude")).unwrap_or_default();
    assert!(
        exclude.contains("/.claude/settings.local.json"),
        "{exclude}"
    );
    assert_eq!(state_in(&iskillo, scope, "own-skill"), State::Off);
    assert_eq!(iskillo.activity().expect("reads").len(), 1);
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, LOCAL), None);
}

#[test]
fn just_me_is_refused_where_git_tracks_the_local_file_and_nothing_is_written() {
    let home = repo_with_own_skill();
    let tracked = "{}\n";
    home.write(LOCAL, tracked);
    git(&home, &["add", "-f", ".claude/settings.local.json"]);
    git(&home, &["commit", "-q", "-m", "local"]);
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn_as(
            "own-skill",
            Harness::ClaudeCode,
            project(&home),
            false,
            Sharing::JustMe,
        )
        .expect_err("refused");

    assert!(
        matches!(error, TurnError::SharedThroughGit { .. }),
        "{error:?}"
    );
    assert_eq!(read(&home, LOCAL).as_deref(), Some(tracked));
}

#[test]
fn use_everywhere_removes_the_projects_folder_name_and_leftover_keys() {
    let home = home_with(None);
    let scope = project(&home);
    let local = "{\n  \"skillOverrides\": {\n    \"awq-quantization\": \"off\",\n    \"awq\": \"off\"\n  }\n}\n";
    let shared = "{\n  \"skillOverrides\": {\n    \"awq\": \"on\"\n  }\n}\n";
    home.write(LOCAL, local);
    home.write(SHARED, shared);
    let iskillo = open(&home);
    assert_eq!(state_in(&iskillo, scope.clone(), NAME), State::Off);

    // It edits the team's file too, so Shared via git is chosen (ADR 0006).
    let plan = iskillo
        .plan_use_everywhere_shared(NAME, Harness::ClaudeCode, scope.clone())
        .expect("plans");
    let id = iskillo.apply(&plan).expect("applies").id;

    for file in [LOCAL, SHARED] {
        assert_eq!(
            read(&home, file).as_deref(),
            Some("{\n  \"skillOverrides\": {}\n}\n"),
            "{file}"
        );
    }
    assert_eq!(state_in(&iskillo, scope, NAME), State::On);
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, LOCAL).as_deref(), Some(local));
    assert_eq!(read(&home, SHARED).as_deref(), Some(shared));
}

#[test]
fn in_a_project_only_the_folder_name_key_counts_in_every_settings_file() {
    for (file, key, expected) in [
        (LOCAL, NAME, State::On),
        (SHARED, NAME, State::On),
        (LOCAL, FOLDER, State::Off),
        (SHARED, FOLDER, State::Off),
    ] {
        let home = home_with(None);
        home.write(
            file,
            &format!("{{ \"skillOverrides\": {{ \"{key}\": \"off\" }} }}"),
        );
        let scope = project(&home);

        assert_eq!(
            state_in(&open(&home), scope, NAME),
            expected,
            "\"{key}\": \"off\" in {file}"
        );
    }
}

#[test]
fn a_plugins_skill_follows_only_the_plugin_whatever_skill_overrides_says() {
    // `write-commit` comes with `commit-helper@acme-tools`, which is on.
    let home = FakeHome::machine();
    let settings = read(&home, SETTINGS).expect("the machine has settings");
    home.write(
        SETTINGS,
        &settings.replace(
            "\"skillOverrides\": {",
            "\"skillOverrides\": {\n    \"commit-helper:write-commit\": \"off\",",
        ),
    );

    assert_eq!(state(&open(&home), "write-commit"), State::On);
}
