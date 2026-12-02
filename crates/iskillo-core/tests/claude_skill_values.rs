//! Claude Code's `skillOverrides` has four values, not two, and the
//! organization's managed settings set them too (#55).
//!
//! - `"on"`, `"name-only"` (Claude sees the name, not the description),
//!   `"user-invocable-only"` (hidden from Claude, still in the `/` menu) and
//!   `"off"` (hidden from both). iskillo writes only `"off"`, and `"on"` in a
//!   Project. It shows the two in between as on, in plain words, and a
//!   switch never overwrites or removes one: a switch that would is refused
//!   (iskillo can't know the earlier value after turning it off without
//!   keeping its own record, which ADR 0004 rules out; Undo already restores
//!   exact bytes). "Use Everywhere setting", which asks by name to drop a
//!   Project's own setting for the Skill, removes the Skill's own value in
//!   the Project's files like any other (Undo puts it back); it never removes
//!   another Skill's.
//! - A key in `managed-settings.json` (or `managed-settings.d/*.json`) wins
//!   over every other file and can't be changed from them, so iskillo shows
//!   that value and offers no switch.

use iskillo_core::inventory::{HarnessEntry, Listing, NotPossible, ProjectSwitch, Scope, State};
use iskillo_core::{Environment, Harness, Iskillo, Sharing, TurnError};
use iskillo_testkit::FakeHome;
use std::fs;

const SETTINGS: &str = ".claude/settings.json";
const MANAGED: &str = "etc/claude-code/managed-settings.json";
const PROJECT: &str = "code/app";
const LOCAL: &str = "code/app/.claude/settings.local.json";
const SHARED: &str = "code/app/.claude/settings.json";
/// The Skill: folder `awq`, SKILL.md name `awq-quantization`.
const NAME: &str = "awq-quantization";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> Option<String> {
    fs::read_to_string(home.join(rel)).ok()
}

fn home() -> FakeHome {
    let home = FakeHome::empty();
    home.write(
        ".claude/skills/awq/SKILL.md",
        &format!("---\nname: {NAME}\ndescription: Quantize.\n---\n"),
    );
    fs::create_dir_all(home.join(PROJECT)).unwrap();
    home
}

fn overrides(value: &str) -> String {
    format!("{{\n  \"skillOverrides\": {{\n    \"awq\": \"{value}\"\n  }}\n}}\n")
}

fn project(home: &FakeHome) -> Scope {
    Scope::Project(home.join(PROJECT))
}

fn entry(iskillo: &Iskillo, scope: Scope) -> HarnessEntry {
    iskillo
        .inventory(scope)
        .all_skills()
        .find(|item| item.name == NAME)
        .and_then(|item| item.entry(Harness::ClaudeCode))
        .cloned()
        .expect("a Claude Code entry")
}

// --- The two values in between ---------------------------------------------------

#[test]
fn name_only_and_user_invocable_only_show_as_on_with_how_its_listed() {
    for (value, listing) in [
        ("name-only", Listing::NameOnly),
        ("user-invocable-only", Listing::UserInvocableOnly),
    ] {
        let home = home();
        home.write(SETTINGS, &overrides(value));

        let entry = entry(&open(&home), Scope::Global);

        assert_eq!(entry.state, State::On, "{value}");
        assert_eq!(entry.listing, Some(listing), "{value}");
        assert_eq!(
            entry.no_switch,
            Some(NotPossible::ClaudeCodeListing),
            "{value}"
        );
    }
}

#[test]
fn on_and_off_have_no_listing_and_can_be_switched() {
    for (value, state) in [("on", State::On), ("off", State::Off)] {
        let home = home();
        home.write(SETTINGS, &overrides(value));

        let entry = entry(&open(&home), Scope::Global);

        assert_eq!(
            (entry.state, entry.listing, entry.no_switch),
            (state, None, None)
        );
    }
}

#[test]
fn switching_a_skill_set_to_a_value_iskillo_doesnt_write_is_refused_and_nothing_written() {
    for (value, on) in [("name-only", false), ("user-invocable-only", false)] {
        let home = home();
        home.write(SETTINGS, &overrides(value));
        let iskillo = open(&home);

        let error = iskillo
            .plan_turn(NAME, Harness::ClaudeCode, Scope::Global, on)
            .expect_err("refused");

        assert!(
            matches!(&error, TurnError::SetInClaudeCode { item, .. } if item == NAME),
            "{error:?}"
        );
        assert_eq!(read(&home, SETTINGS), Some(overrides(value)));
    }
    let home = home();
    home.write(SETTINGS, &overrides("name-only"));
    let error = open(&home)
        .plan_turn(NAME, Harness::ClaudeCode, Scope::Global, false)
        .expect_err("refused");
    assert_eq!(
        error.to_string(),
        "awq-quantization is set to \u{201c}name only\u{201d} in ~/.claude/settings.json, a Claude \
         Code setting iskillo doesn't change, so it was left as it is. Change it with /skills in \
         Claude Code."
            .replace("~/", &format!("~{}", std::path::MAIN_SEPARATOR))
            .replace(".claude/", &format!(".claude{}", std::path::MAIN_SEPARATOR))
    );
}

#[test]
fn in_a_project_a_value_everywhere_is_kept_and_the_project_can_still_switch() {
    let home = home();
    home.write(SETTINGS, &overrides("name-only"));
    let iskillo = open(&home);
    let here = entry(&iskillo, project(&home));
    assert_eq!(
        (here.state, here.listing),
        (State::On, Some(Listing::NameOnly))
    );
    assert_eq!(here.no_switch, None);

    for on in [false, true] {
        let plan = iskillo
            .plan_turn(NAME, Harness::ClaudeCode, project(&home), on)
            .expect("plans");
        iskillo.apply(&plan).expect("applies");
    }

    assert_eq!(read(&home, SETTINGS), Some(overrides("name-only")));
    assert_eq!(
        read(&home, LOCAL),
        Some("{\n  \"skillOverrides\": {}\n}\n".to_owned())
    );
    let here = entry(&iskillo, project(&home));
    assert_eq!(
        (here.state, here.listing),
        (State::On, Some(Listing::NameOnly))
    );
}

#[test]
fn in_a_project_a_value_in_the_file_a_switch_would_write_blocks_that_way_of_saving() {
    // In the Just-me file: no switch in the Project at all (saving shared
    // removes the Just-me value too).
    let home = home();
    home.write(LOCAL, &overrides("user-invocable-only"));
    let iskillo = open(&home);
    let here = entry(&iskillo, project(&home));
    assert_eq!(here.listing, Some(Listing::UserInvocableOnly));
    assert_eq!(here.no_switch, Some(NotPossible::ClaudeCodeListing));
    for sharing in [Sharing::JustMe, Sharing::SharedViaGit] {
        let error = iskillo
            .plan_turn_as(NAME, Harness::ClaudeCode, project(&home), false, sharing)
            .expect_err("refused");
        assert!(
            matches!(error, TurnError::SetInClaudeCode { .. }),
            "{error:?}"
        );
    }
    assert_eq!(read(&home, LOCAL), Some(overrides("user-invocable-only")));
    assert_eq!(read(&home, SHARED), None);

    // In the shared file: only Just me, which leaves it be.
    let home = self::home();
    home.write(SHARED, &overrides("name-only"));
    let iskillo = open(&home);
    let here = entry(&iskillo, project(&home));
    assert_eq!(here.no_switch, None);
    let Some(ProjectSwitch::Saves { choices, .. }) = here.project.map(|p| p.switch) else {
        panic!("a switch");
    };
    assert_eq!(choices, vec![Sharing::JustMe]);
    let error = iskillo
        .plan_turn_as(
            NAME,
            Harness::ClaudeCode,
            project(&home),
            false,
            Sharing::SharedViaGit,
        )
        .expect_err("refused");
    assert!(
        matches!(error, TurnError::SetInClaudeCode { .. }),
        "{error:?}"
    );
    assert_eq!(read(&home, SHARED), Some(overrides("name-only")));
}

#[test]
fn use_everywhere_drops_the_projects_own_listing_and_undo_puts_it_back() {
    let home = home();
    home.write(LOCAL, &overrides("name-only"));
    let iskillo = open(&home);

    let plan = iskillo
        .plan_use_everywhere(NAME, Harness::ClaudeCode, project(&home))
        .expect("plans");
    let made = iskillo.apply(&plan).expect("applies");

    assert_eq!(
        read(&home, LOCAL),
        Some("{\n  \"skillOverrides\": {}\n}\n".to_owned())
    );
    assert_eq!(entry(&iskillo, project(&home)).listing, None);
    iskillo.undo(made.id).expect("undoes");
    assert_eq!(read(&home, LOCAL), Some(overrides("name-only")));
}

#[test]
fn check_my_setup_never_offers_to_overwrite_a_value_iskillo_doesnt_write() {
    let home = FakeHome::builder().claude_code().codex().build();
    home.write(
        ".agents/skills/awq/SKILL.md",
        &format!("---\nname: {NAME}\n---\n"),
    );
    home.link_dir(
        ".claude/skills/awq",
        iskillo_testkit::LinkTarget::Relative("../../.agents/skills/awq"),
    );
    home.write(SETTINGS, &overrides("name-only"));
    home.write_template(
        ".codex/config.toml",
        "[[skills.config]]\npath = \"{{path:.agents/skills/awq/SKILL.md}}\"\nenabled = false\n",
    );

    let check = open(&home).check_my_setup();

    // Claude Code's switch isn't iskillo's to use here, so there's no
    // mismatch to fix (and no fix blocked for a misleading reason).
    let mismatches: Vec<_> = check
        .findings
        .iter()
        .filter(|f| f.id.starts_with("mismatch:"))
        .collect();
    assert!(mismatches.is_empty(), "{mismatches:#?}");
}

// --- The organization's managed settings ---------------------------------------

#[test]
fn a_skill_the_organization_sets_shows_its_value_and_has_no_switch() {
    for (managed, user, state) in [("off", None, State::Off), ("on", Some("off"), State::On)] {
        let home = home();
        home.write(MANAGED, &overrides(managed));
        if let Some(user) = user {
            home.write(SETTINGS, &overrides(user));
        }
        let iskillo = open(&home);

        for scope in [Scope::Global, project(&home)] {
            let entry = entry(&iskillo, scope.clone());
            assert_eq!(entry.state, state, "{managed} in {scope:?}");
            assert_eq!(
                entry.no_switch,
                Some(NotPossible::Organization),
                "{scope:?}"
            );
        }
        let here = entry(&iskillo, project(&home))
            .project
            .expect("a project setting");
        assert_eq!(
            here.switch,
            ProjectSwitch::NotPossible {
                reason: NotPossible::Organization
            }
        );
    }
}

#[test]
fn a_drop_in_file_merges_over_the_managed_file() {
    let home = home();
    home.write(MANAGED, &overrides("on"));
    home.write(
        "etc/claude-code/managed-settings.d/10-skills.json",
        &overrides("off"),
    );

    assert_eq!(entry(&open(&home), Scope::Global).state, State::Off);
}

#[test]
fn switching_a_skill_the_organization_sets_is_refused_and_nothing_written() {
    let home = home();
    home.write(MANAGED, &overrides("off"));
    let iskillo = open(&home);

    for scope in [Scope::Global, project(&home)] {
        let error = iskillo
            .plan_turn(NAME, Harness::ClaudeCode, scope, true)
            .expect_err("refused");
        assert_eq!(
            error,
            TurnError::SetByOrganization {
                item: NAME.to_owned(),
                harness: Harness::ClaudeCode,
            }
        );
    }
    assert_eq!(
        TurnError::SetByOrganization {
            item: NAME.to_owned(),
            harness: Harness::ClaudeCode
        }
        .to_string(),
        "your organization's settings decide whether awq-quantization is on in Claude Code, so it can't be changed here"
    );
    assert_eq!((read(&home, SETTINGS), read(&home, LOCAL)), (None, None));
}
