//! Turning a Codex Skill on or off at Global scope, through Codex's own
//! switch: `[[skills.config]]` entries in `~/.codex/config.toml` (ADR 0002),
//! keyed by the absolute path of the Skill's `SKILL.md`. Comments, key order
//! and whitespace are kept; Undo puts back the exact bytes.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::{ActivityEntry, Change, Environment, Format, Harness, Iskillo, TurnError};
use iskillo_testkit::FakeHome;
use std::fs;

const CONFIG: &str = ".codex/config.toml";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn turn(iskillo: &Iskillo, skill: &str, on: bool) -> ActivityEntry {
    let plan = iskillo
        .plan_turn(skill, Harness::Codex, Scope::Global, on)
        .unwrap_or_else(|e| panic!("planning {skill}: {e}"));
    iskillo
        .apply(&plan)
        .unwrap_or_else(|e| panic!("applying {skill}: {e}"))
}

fn codex_state(iskillo: &Iskillo, name: &str) -> State {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.name == name)
        .and_then(|item| item.entry(Harness::Codex))
        .unwrap_or_else(|| panic!("no Codex entry for {name}"))
        .state
}

/// A `[[skills.config]]` entry as iskillo appends it, for a Skill in the
/// Library.
fn off_entry(home: &FakeHome, skill: &str) -> String {
    home.render(&format!(
        "\n[[skills.config]]\npath = \"{{{{path:.agents/skills/{skill}/SKILL.md}}}}\"\nenabled = false\n"
    ))
}

#[test]
fn turning_a_skill_off_appends_a_skills_config_entry_and_changes_nothing_else() {
    let home = FakeHome::machine();
    let original = read(&home, CONFIG);
    let iskillo = open(&home);

    turn(&iskillo, "release-notes", false);

    assert_eq!(
        read(&home, CONFIG),
        format!("{original}{}", off_entry(&home, "release-notes"))
    );
    assert_eq!(codex_state(&iskillo, "release-notes"), State::Off);
    // Claude Code's switch is its own.
    assert!(!read(&home, ".claude/settings.json").contains("release-notes"));
}

#[test]
fn turning_a_skill_off_and_on_again_leaves_config_toml_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, CONFIG);
    assert!(original.contains("# pinned on purpose"));
    let iskillo = open(&home);

    turn(&iskillo, "sql-formatter", false);
    turn(&iskillo, "sql-formatter", true);

    assert_eq!(read(&home, CONFIG), original);
    assert_eq!(codex_state(&iskillo, "sql-formatter"), State::On);
}

#[test]
fn turning_on_removes_the_entry_that_turned_it_off() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    assert_eq!(codex_state(&iskillo, "legacy-deploy"), State::Off);

    turn(&iskillo, "legacy-deploy", true);

    let config = read(&home, CONFIG);
    assert!(!config.contains("legacy-deploy"), "{config}");
    assert!(!config.contains("[[skills.config]]"), "{config}");
    // Everything above the entry is untouched.
    assert!(config.starts_with("# Codex settings. Edited by hand; keep the comments.\n"));
    assert!(config.contains("args = [\"-y\", \"weather-mcp@1.4.2\"] # pinned on purpose\n"));
    assert_eq!(codex_state(&iskillo, "legacy-deploy"), State::On);
}

#[test]
fn turning_on_a_skill_a_name_rule_turns_off_adds_a_path_rule_after_it() {
    let home = FakeHome::builder().library().codex().build();
    let original = "[[skills.config]]\nname = \"release-notes\"\nenabled = false\n";
    home.write(CONFIG, original);
    let iskillo = open(&home);

    turn(&iskillo, "release-notes", true);

    // The name rule stays (it may match other Skills); the last rule wins.
    assert_eq!(
        read(&home, CONFIG),
        home.render(&format!(
            "{original}\n[[skills.config]]\npath = \"{{{{path:.agents/skills/release-notes/SKILL.md}}}}\"\nenabled = true\n"
        ))
    );
    assert_eq!(codex_state(&iskillo, "release-notes"), State::On);
}

#[test]
fn turning_off_creates_config_toml_when_there_is_none() {
    let home = FakeHome::builder().library().build();
    fs::create_dir_all(home.join(".codex")).unwrap();
    let iskillo = open(&home);

    let entry = turn(&iskillo, "release-notes", false);

    assert_eq!(
        read(&home, CONFIG),
        off_entry(&home, "release-notes").trim_start()
    );
    iskillo.undo(entry.id).expect("undoes");
    assert!(!home.join(CONFIG).exists());
}

#[test]
fn the_plan_names_codex_and_config_toml_and_writes_nothing() {
    let home = FakeHome::machine();
    let before = read(&home, CONFIG);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn("commit-style", Harness::Codex, Scope::Global, false)
        .expect("plans");

    assert_eq!(plan.summary, "Turn off commit-style in Codex everywhere.");
    let step = &plan.steps[0];
    assert_eq!(step.harness, Some(Harness::Codex));
    assert_eq!(
        step.change,
        Change::TurnOff {
            item: "commit-style".to_owned()
        }
    );
    assert_eq!(step.file.path, home.join(CONFIG));
    assert_eq!(step.sharing, None);
    assert_eq!(plan.files[0].format, Format::Toml);
    assert_eq!(plan.files[0].before.as_deref(), Some(before.as_str()));
    assert!(
        plan.files[0]
            .after
            .as_deref()
            .unwrap()
            .contains(&home.render("path = \"{{path:.codex/skills/commit-style/SKILL.md}}\"")),
    );
    assert_eq!(read(&home, CONFIG), before);
    assert!(iskillo.activity().expect("reads").is_empty());
}

#[test]
fn undo_puts_back_the_exact_bytes_and_activity_says_what_changed() {
    let home = FakeHome::machine();
    let original = read(&home, CONFIG);
    let iskillo = open(&home);

    let entry = turn(&iskillo, "release-notes", false);

    let activity = iskillo.activity().expect("reads");
    assert_eq!(activity[0].id, entry.id);
    assert_eq!(activity[0].steps[0].harness, Some(Harness::Codex));
    assert_eq!(activity[0].files[0].file.path, home.join(CONFIG));
    assert_eq!(activity[0].files[0].format, Format::Toml);
    let backup = iskillo
        .data_dir()
        .join(activity[0].files[0].backup.as_deref().unwrap());
    assert_eq!(fs::read_to_string(backup).unwrap(), original);

    let undone = iskillo.undo(entry.id).expect("undoes");

    assert!(undone.undone_at.is_some());
    assert_eq!(read(&home, CONFIG), original);
    assert_eq!(codex_state(&iskillo, "release-notes"), State::On);
}

#[test]
fn undo_after_a_later_change_reverses_only_its_own_entry() {
    let home = FakeHome::machine();
    let original = read(&home, CONFIG);
    let iskillo = open(&home);

    let first = turn(&iskillo, "release-notes", false);
    turn(&iskillo, "sql-formatter", false);
    iskillo.undo(first.id).expect("undoes");

    assert_eq!(
        read(&home, CONFIG),
        format!("{original}{}", off_entry(&home, "sql-formatter"))
    );
    assert_eq!(codex_state(&iskillo, "release-notes"), State::On);
    assert_eq!(codex_state(&iskillo, "sql-formatter"), State::Off);
}

#[test]
fn skills_codex_cannot_see_or_a_broken_config_are_refused() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    assert_eq!(
        iskillo
            .plan_turn("csv-wrangler", Harness::Codex, Scope::Global, false)
            .expect_err("refused"),
        TurnError::NotSeenBy {
            item: "csv-wrangler".to_owned(),
            harness: Harness::Codex
        }
    );
    assert_eq!(
        iskillo
            .plan_turn("legacy-deploy", Harness::Codex, Scope::Global, false)
            .expect_err("refused"),
        TurnError::AlreadyThere {
            item: "legacy-deploy".to_owned(),
            harness: Harness::Codex,
            on: false
        }
    );

    let broken = "model = \"gpt-5-codex\"\n[[skills.config]\n";
    home.write(CONFIG, broken);
    let error = iskillo
        .plan_turn("release-notes", Harness::Codex, Scope::Global, false)
        .expect_err("refused");
    assert!(
        matches!(error, TurnError::SettingsUnreadable { .. }),
        "{error:?}"
    );
    assert_eq!(read(&home, CONFIG), broken);
}
