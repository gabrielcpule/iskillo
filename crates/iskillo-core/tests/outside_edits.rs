//! Noticing outside edits (story 70): what the app watches so it can refresh
//! when another tool or a person changes a Harness's files, and how a change
//! is applied when its files changed after it was planned.

use iskillo_core::inventory::Scope;
use iskillo_core::{
    ActivityEntry, Environment, Harness, Iskillo, Plan, TurnError, WatchedKind, WriteError,
};
use iskillo_testkit::FakeHome;
use std::fs;
use std::path::MAIN_SEPARATOR as SEP;

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

/// `(shown path, kind)` for each watched path, in order.
fn watched(iskillo: &Iskillo) -> Vec<(String, WatchedKind)> {
    iskillo
        .watched_paths()
        .into_iter()
        .map(|watched| (watched.path.shown, watched.kind))
        .collect()
}

fn shown(rel: &str) -> String {
    format!("~{SEP}{}", rel.replace('/', std::path::MAIN_SEPARATOR_STR))
}

#[test]
fn every_settings_file_skills_folder_and_the_library_lock_is_watched_once() {
    let home = FakeHome::machine();

    let iskillo = open(&home);
    let paths = watched(&iskillo);

    use WatchedKind::{File, Folder};
    let mut expected: Vec<(String, WatchedKind)> = [
        // Claude Code
        (".claude/settings.json", File),
        (".claude/plugins/installed_plugins.json", File),
        (
            ".claude/iskillo-marketplace/.claude-plugin/marketplace.json",
            File,
        ),
        (".claude.json", File),
        (".claude/skills", Folder),
        // Codex
        (".codex/config.toml", File),
        (".agents/skills", Folder),
        (".codex/skills", Folder),
        // OpenCode (it also reads the two Skills folders above)
        (".config/opencode/opencode.json", File),
        (".config/opencode/opencode.jsonc", File),
        (".config/opencode/service.json", File),
        (".config/opencode/skills", Folder),
        // Plugins Codex and OpenCode find in folders
        (".codex/plugins/cache", Folder),
        (".config/opencode/plugin", Folder),
        (".config/opencode/plugins", Folder),
        // Hook and instruction files with a Bundle's outside parts
        (".codex/hooks.json", File),
        (".claude/CLAUDE.md", File),
        (".codex/AGENTS.md", File),
        // The Library's lock, written by npx skills
        (".agents/.skill-lock.json", File),
    ]
    .into_iter()
    .map(|(rel, kind)| (shown(rel), kind))
    .collect();
    // iskillo's own Pin and Make available records, before the lock: the
    // CLI or another window writes them too.
    let data = iskillo
        .data_dir()
        .strip_prefix(home.path())
        .expect("the data folder is in the fake home")
        .to_string_lossy()
        .replace('\\', "/");
    let lock = expected.pop().expect("the lock");
    expected.push((shown(&format!("{data}/pins.json")), File));
    expected.push((shown(&format!("{data}/made-available.json")), File));
    expected.push(lock);
    assert_eq!(paths, expected);
}

#[test]
fn watched_paths_are_in_the_home_and_never_the_home_itself() {
    let home = FakeHome::machine();

    let watched = open(&home).watched_paths();

    for path in &watched {
        assert!(path.path.path.starts_with(home.path()), "{path:?}");
        assert_ne!(
            path.path.path,
            home.path(),
            "the whole home is never watched"
        );
    }
    assert_eq!(
        watched[0].path.path,
        home.join(".claude/settings.json"),
        "real paths, not just shown ones"
    );
}

#[test]
fn paths_that_do_not_exist_yet_are_still_watched() {
    // No Harness has been set up yet: their files may appear later.
    let home = FakeHome::empty();

    let paths = watched(&open(&home));

    assert_eq!(paths.len(), 21);
    assert!(paths.contains(&(shown(".codex/config.toml"), WatchedKind::File)));
}

#[test]
fn the_lock_is_watched_under_xdg_state_home_when_that_is_set() {
    let home = FakeHome::empty();
    let state = home.join(".local/state");
    let iskillo = Iskillo::new(Environment {
        xdg_state_home: Some(state.clone()),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");

    let lock = iskillo.watched_paths().pop().expect("the lock");

    assert_eq!(
        lock.path.path,
        state.join("skills").join(".skill-lock.json")
    );
    assert_eq!(lock.kind, WatchedKind::File);
}

// --- A change whose files changed after it was planned -----------------------

const SETTINGS: &str = ".claude/settings.json";
const CODEX_CONFIG: &str = ".codex/config.toml";

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn plan_off(iskillo: &Iskillo, skill: &str, harness: Harness) -> Plan {
    iskillo
        .plan_turn(skill, harness, Scope::Global, false)
        .unwrap_or_else(|e| panic!("planning {skill}: {e}"))
}

/// Applies `plan`, planning turning `skill` off in `harness` again if its
/// files changed since.
fn apply_off(
    iskillo: &Iskillo,
    plan: &Plan,
    skill: &str,
    harness: Harness,
) -> Result<ActivityEntry, WriteError> {
    iskillo.apply_replanning(plan, |iskillo| {
        iskillo.plan_turn(skill, harness, Scope::Global, false)
    })
}

#[test]
fn an_edit_elsewhere_in_the_file_is_kept_and_the_change_is_planned_again_on_top() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, "csv-wrangler", Harness::ClaudeCode);
    let edited = read(&home, SETTINGS).replace("\"opus\"", "\"sonnet\"");
    home.write(SETTINGS, &edited);

    let entry = apply_off(&iskillo, &plan, "csv-wrangler", Harness::ClaudeCode).expect("applied");

    let now = read(&home, SETTINGS);
    assert!(now.contains("\"sonnet\""), "the outside edit stays: {now}");
    assert!(now.contains("\"csv-wrangler\": \"off\""), "{now}");
    assert_eq!(entry.steps, plan.steps);
    assert_eq!(iskillo.activity().unwrap().len(), 1);
}

#[test]
fn an_edit_to_the_same_switch_refuses_the_change_and_writes_nothing() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, "csv-wrangler", Harness::ClaudeCode);
    // Someone set the same Skill's override to something else meanwhile.
    let original = read(&home, SETTINGS);
    let edited = original.replacen(
        "\"skillOverrides\": {",
        "\"skillOverrides\": {\n    \"csv-wrangler\": \"name-only\",",
        1,
    );
    assert_ne!(edited, original, "the fixture has skillOverrides");
    home.write(SETTINGS, &edited);

    let error =
        apply_off(&iskillo, &plan, "csv-wrangler", Harness::ClaudeCode).expect_err("refused");

    assert_eq!(
        error,
        WriteError::ChangedSincePlanned {
            file: plan.files[0].file.shown.clone()
        }
    );
    assert_eq!(read(&home, SETTINGS), edited);
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn an_outside_edit_that_already_made_the_change_writes_nothing() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, "csv-wrangler", Harness::ClaudeCode);
    // Another tool turned it off first.
    let off = read(&home, SETTINGS).replacen(
        "\"skillOverrides\": {",
        "\"skillOverrides\": {\n    \"csv-wrangler\": \"off\",",
        1,
    );
    home.write(SETTINGS, &off);

    let error =
        apply_off(&iskillo, &plan, "csv-wrangler", Harness::ClaudeCode).expect_err("refused");

    assert!(
        matches!(error, WriteError::ChangedSincePlanned { .. }),
        "{error:?}"
    );
    assert_eq!(read(&home, SETTINGS), off);
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn a_codex_change_is_planned_again_after_a_hand_edit_elsewhere_in_config_toml() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let skill = "npx-skills:acme-labs/agent-skills/release-notes";
    let plan = plan_off(&iskillo, skill, Harness::Codex);
    let edited = read(&home, CODEX_CONFIG).replace(
        "approval_policy = \"on-request\"",
        "approval_policy = \"never\"",
    );
    home.write(CODEX_CONFIG, &edited);

    apply_off(&iskillo, &plan, skill, Harness::Codex).expect("applied");

    let now = read(&home, CODEX_CONFIG);
    assert!(now.contains("approval_policy = \"never\""), "{now}");
    assert!(now.contains("# Codex settings. Edited by hand; keep the comments."));
    assert_eq!(
        now.matches("enabled = false").count(),
        edited.matches("enabled = false").count() + 1
    );
}

#[test]
fn a_change_that_can_no_longer_be_planned_is_refused_as_changed() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, "csv-wrangler", Harness::ClaudeCode);
    home.write(SETTINGS, "{ not json");

    let error = iskillo
        .apply_replanning(&plan, |_| {
            Err::<Plan, _>(TurnError::NotFound("csv-wrangler".into()))
        })
        .expect_err("refused");

    assert!(
        matches!(error, WriteError::ChangedSincePlanned { .. }),
        "{error:?}"
    );
    assert_eq!(read(&home, SETTINGS), "{ not json");
}

#[test]
fn an_unchanged_file_is_applied_without_planning_again() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, "csv-wrangler", Harness::ClaudeCode);

    iskillo
        .apply_replanning(&plan, |_| -> Result<Plan, TurnError> {
            panic!("nothing changed, so nothing is planned again")
        })
        .expect("applied");
}

#[test]
fn a_refusal_names_the_harness_whose_file_changed() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, "release-notes", Harness::Codex);

    assert_eq!(
        plan.harness_of(&plan.files[0].file.shown),
        Some(Harness::Codex)
    );
    assert_eq!(plan.harness_of("~/somewhere/else.json"), None);
}

// --- Every Harness's switch file: plain apply and Undo refuse ----------------

const OPENCODE_SETTINGS: &str = ".config/opencode/opencode.jsonc";

/// The Skill each Harness can turn off in the machine fixture, and its
/// switch file.
const SWITCHES: [(Harness, &str, &str); 3] = [
    (Harness::ClaudeCode, "csv-wrangler", SETTINGS),
    (Harness::Codex, "release-notes", CODEX_CONFIG),
    (Harness::OpenCode, "csv-wrangler", OPENCODE_SETTINGS),
];

#[test]
fn an_outside_edit_between_planning_and_applying_writes_nothing_for_any_harness() {
    for (harness, skill, rel) in SWITCHES {
        let home = FakeHome::machine();
        let iskillo = open(&home);
        let plan = plan_off(&iskillo, skill, harness);
        let edited = format!("{}\n", read(&home, rel));
        home.write(rel, &edited);

        let error = iskillo.apply(&plan).expect_err("refused");

        assert_eq!(
            error,
            WriteError::ChangedSincePlanned {
                file: plan.files[0].file.shown.clone()
            },
            "{harness}"
        );
        assert_eq!(read(&home, rel), edited, "{harness}");
        assert!(iskillo.activity().unwrap().is_empty(), "{harness}");
    }
}

#[test]
fn undo_is_refused_when_another_tool_turned_the_skill_back_on_for_any_harness() {
    for (harness, skill, rel) in SWITCHES {
        let home = FakeHome::machine();
        let iskillo = open(&home);
        let before = read(&home, rel);
        let entry = iskillo
            .apply(&plan_off(&iskillo, skill, harness))
            .expect("turns off");
        // Another tool puts the file back as it was: the Skill is on again.
        home.write(rel, &before);

        let error = iskillo.undo(entry.id).expect_err("refused");

        assert_eq!(
            error,
            WriteError::ChangedSince {
                file: entry.files[0].file.shown.clone()
            },
            "{harness}"
        );
        assert_eq!(read(&home, rel), before, "{harness}");
        assert_eq!(iskillo.activity().unwrap()[0].undone_at, None, "{harness}");
    }
}
