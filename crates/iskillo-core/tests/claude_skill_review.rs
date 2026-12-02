//! #55, after its review: Claude Code loads each SKILL.md once, and only the
//! folder entry it loads it from first is the Skill's key; a switch never
//! removes a key that holds another Skill's own value; and the plan says when
//! a key could reach Skills iskillo can't see.
//!
//! Claude Code 2.1.333 (read in its program, see `inventory/claude_code.rs`)
//! loads the organization's Skills, then `~/.claude/skills`, then synced
//! ones, then the Project's `.claude/skills`, each folder's entries in
//! `localeCompare` order of their names, and skips any whose real `SKILL.md`
//! path it has already loaded ("Skipping duplicate skill").

use iskillo_core::inventory::{Scope, State};
use iskillo_core::{Change, Environment, Harness, Iskillo, Sharing, TurnError};
use iskillo_testkit::{FakeHome, LinkTarget};
use std::fs;

const SETTINGS: &str = ".claude/settings.json";
const PROJECT: &str = "code/app";
const LOCAL: &str = "code/app/.claude/settings.local.json";
const SHARED: &str = "code/app/.claude/settings.json";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> Option<String> {
    fs::read_to_string(home.join(rel)).ok()
}

fn project(home: &FakeHome) -> Scope {
    fs::create_dir_all(home.join(PROJECT)).unwrap();
    Scope::Project(home.join(PROJECT))
}

fn overrides(pairs: &[(&str, &str)]) -> String {
    let body: Vec<String> = pairs
        .iter()
        .map(|(k, v)| format!("    \"{k}\": \"{v}\""))
        .collect();
    format!(
        "{{\n  \"skillOverrides\": {{\n{}\n  }}\n}}\n",
        body.join(",\n")
    )
}

/// The Claude Code states of every Skill named `name` in `scope`.
fn states(iskillo: &Iskillo, scope: Scope, name: &str) -> Vec<State> {
    iskillo
        .inventory(scope)
        .all_skills()
        .filter(|item| item.name == name)
        .filter_map(|item| item.entry(Harness::ClaudeCode).map(|e| e.state))
        .collect()
}

/// One Skill, `src/tool` named `tool`, linked in at each of `links`.
fn linked_at(links: &[&str]) -> FakeHome {
    let home = FakeHome::empty();
    home.write("src/tool/SKILL.md", "---\nname: tool\n---\n");
    for link in links {
        home.link_dir(link, LinkTarget::InHome("src/tool"));
    }
    home
}

// --- Must 1: the entry Claude Code loads first is the key ------------------------

#[test]
fn in_a_project_a_skill_linked_from_home_and_the_project_follows_its_home_entry() {
    // Home comes first, whatever the names.
    for (home_link, project_link) in [("foo", "bar"), ("bar", "foo")] {
        let home = linked_at(&[
            &format!(".claude/skills/{home_link}"),
            &format!("{PROJECT}/.claude/skills/{project_link}"),
        ]);
        let scope = project(&home);

        home.write(SETTINGS, &overrides(&[(home_link, "off")]));
        let iskillo = open(&home);
        assert_eq!(
            states(&iskillo, scope.clone(), "tool"),
            [State::Off],
            "{home_link}"
        );

        home.write(SETTINGS, &overrides(&[(project_link, "off")]));
        assert_eq!(
            states(&iskillo, scope.clone(), "tool"),
            [State::On],
            "{project_link}"
        );

        // Turning it off in the Project writes the home entry's name.
        let plan = iskillo
            .plan_turn("tool", Harness::ClaudeCode, scope.clone(), false)
            .expect("plans");
        iskillo.apply(&plan).expect("applies");
        assert_eq!(read(&home, LOCAL), Some(overrides(&[(home_link, "off")])));
        assert_eq!(states(&iskillo, scope, "tool"), [State::Off]);
    }
}

#[test]
fn two_entries_in_one_folder_for_the_same_file_are_one_skill_keyed_by_the_first_name() {
    // localeCompare order, which isn't byte order: "alpha" comes before
    // "Zed", and "a-b" before "ab".
    for (first, second) in [("alpha", "Zed"), ("a-b", "ab")] {
        let home = linked_at(&[
            &format!(".claude/skills/{first}"),
            &format!(".claude/skills/{second}"),
        ]);
        let iskillo = open(&home);
        let inventory = iskillo.inventory(Scope::Global);
        assert_eq!(
            states(&iskillo, Scope::Global, "tool"),
            [State::On],
            "one Item"
        );
        assert_eq!(
            inventory.seen_twice(Harness::ClaudeCode),
            0,
            "Claude Code loads it once"
        );

        home.write(SETTINGS, &overrides(&[(second, "off")]));
        assert_eq!(
            states(&iskillo, Scope::Global, "tool"),
            [State::On],
            "{second}"
        );
        home.write(SETTINGS, &overrides(&[(first, "off")]));
        assert_eq!(
            states(&iskillo, Scope::Global, "tool"),
            [State::Off],
            "{first}"
        );

        home.write(SETTINGS, "{}\n");
        let plan = iskillo
            .plan_turn("tool", Harness::ClaudeCode, Scope::Global, false)
            .expect("plans");
        iskillo.apply(&plan).expect("applies");
        assert_eq!(read(&home, SETTINGS), Some(overrides(&[(first, "off")])));
    }
}

// --- Must 2: another Skill's own value is never removed --------------------------

/// Skills `a` (SKILL.md name `b`) and `b`, in a Project whose Just-me file has
/// `a` off and `b` listed by name only.
fn a_named_b() -> FakeHome {
    let home = FakeHome::empty();
    home.write(".claude/skills/a/SKILL.md", "---\nname: b\n---\n");
    home.write(".claude/skills/b/SKILL.md", "---\nname: other\n---\n");
    home.write(LOCAL, &overrides(&[("a", "off"), ("b", "name-only")]));
    home
}

#[test]
fn saving_shared_leaves_a_value_of_another_skills_under_the_skill_md_name() {
    let home = a_named_b();
    let scope = project(&home);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_as(
            "folder/a",
            Harness::ClaudeCode,
            scope,
            true,
            Sharing::SharedViaGit,
        )
        .expect("plans");
    iskillo.apply(&plan).expect("applies");

    assert_eq!(read(&home, LOCAL), Some(overrides(&[("b", "name-only")])));
}

#[test]
fn use_everywhere_leaves_a_value_of_another_skills_under_the_skill_md_name() {
    let home = a_named_b();
    let scope = project(&home);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_use_everywhere("folder/a", Harness::ClaudeCode, scope)
        .expect("plans");
    iskillo.apply(&plan).expect("applies");

    assert_eq!(read(&home, LOCAL), Some(overrides(&[("b", "name-only")])));
}

#[test]
fn a_change_to_how_another_skill_is_listed_counts_as_changing_it() {
    // `b` is listed in full in the Project (its Just-me "on" over
    // everywhere's "name-only"). `a`'s leftover key `b` holds that "on", so
    // dropping it would leave `b` on but listed by name only: a change to
    // how Claude Code lists `b`, though not to whether it's on.
    let home = FakeHome::empty();
    home.write(".claude/skills/a/SKILL.md", "---\nname: b\n---\n");
    home.write(".claude/skills/b/SKILL.md", "---\nname: other\n---\n");
    home.write(SETTINGS, &overrides(&[("b", "name-only")]));
    home.write(LOCAL, &overrides(&[("a", "off"), ("b", "on")]));
    let scope = project(&home);
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn("folder/a", Harness::ClaudeCode, scope, true)
        .expect_err("refused");

    assert!(
        matches!(&error, TurnError::SameNameAsOthers { others, .. } if others == &["other".to_owned()]),
        "{error:?}"
    );
    assert_eq!(
        read(&home, LOCAL),
        Some(overrides(&[("a", "off"), ("b", "on")]))
    );
}

// --- Follow-ups ----------------------------------------------------------------

#[test]
fn a_shared_change_that_only_touched_the_just_me_file_says_so() {
    // Off in the Just-me file only; saving "on" shared needs no shared value.
    let home = linked_at(&[".claude/skills/tool"]);
    home.write(LOCAL, &overrides(&[("tool", "off")]));
    let scope = project(&home);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_as(
            "tool",
            Harness::ClaudeCode,
            scope,
            true,
            Sharing::SharedViaGit,
        )
        .expect("plans");

    assert_eq!(read(&home, SHARED), None);
    assert!(plan.summary.ends_with("just for you."), "{}", plan.summary);
    assert!(
        plan.steps.iter().all(|s| s.sharing == Some(Sharing::JustMe)
            && s.change
                == Change::TurnOn {
                    item: "tool".to_owned()
                }),
        "{:?}",
        plan.steps
    );
}

#[test]
fn removing_a_leftover_key_says_it_could_reach_skills_iskillo_cant_see() {
    let home = FakeHome::empty();
    home.write(
        ".claude/skills/awq/SKILL.md",
        "---\nname: awq-quantization\n---\n",
    );
    home.write(
        SETTINGS,
        &overrides(&[("awq", "off"), ("awq-quantization", "off")]),
    );
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn("awq-quantization", Harness::ClaudeCode, Scope::Global, true)
        .expect("plans");

    assert_eq!(plan.notes.len(), 1, "{:?}", plan.notes);
    assert_eq!(
        plan.notes[0].to_string(),
        "Claude Code also reads \u{201c}awq-quantization\u{201d} for skills in folders iskillo \
         doesn't look in (a project it doesn't know, or a subfolder's .claude/skills); removing \
         it reaches those too."
    );
    let entry = iskillo.apply(&plan).expect("applies");
    assert_eq!(entry.notes, plan.notes, "Activity keeps the note");
    iskillo.undo(entry.id).expect("undoes");

    // No leftover, no note.
    home.write(SETTINGS, &overrides(&[("awq", "off")]));
    let plan = iskillo
        .plan_turn("awq-quantization", Harness::ClaudeCode, Scope::Global, true)
        .expect("plans");
    assert!(plan.notes.is_empty(), "{:?}", plan.notes);
}
