//! Pin a copy (#26): a Harness's copy of a Library Skill is frozen, so
//! Library updates no longer reach it there. Claude Code (Linked): its link
//! is replaced by a copy. Codex (native reader): the Library entry is turned
//! off there and the copy goes into its own folder. OpenCode: not available.
//! Each AI tool loads exactly one Skill of that name before and after. One
//! Activity entry with the Pin record in iskillo's data folder, and one Undo
//! for both.

use iskillo_core::inventory::{HarnessEntry, Placement, State, UnseenReason};
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    Compatibility, Environment, Harness, Iskillo, PINS_FILE, PinError, PinState, Reach, Scope,
    Updatable, WriteError,
};
use iskillo_testkit::{FakeHome, LinkTarget, is_link};
use std::fs;
use std::path::{Path, PathBuf};

const SKILL: &str = "release-notes";
const LIBRARY_ID: &str = "npx-skills:acme-labs/agent-skills/release-notes";
const CLAUDE_COPY_ID: &str = "folder/release-notes";
const CODEX_COPY_ID: &str = "folder:codex/release-notes";

/// Claude Code and Codex with the Library; no OpenCode (which would read
/// Claude Code's folder).
fn machine() -> (FakeHome, Iskillo) {
    let home = FakeHome::builder().claude_code().codex().library().build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    (home, iskillo)
}

fn pin(iskillo: &Iskillo, item: &str, harness: Harness) -> u64 {
    let plan = iskillo.plan_pin(item, harness).expect("plans the pin");
    iskillo.apply(&plan).expect("pins").id
}

fn unpin(iskillo: &Iskillo, item: &str, harness: Harness) -> u64 {
    let plan = iskillo.plan_unpin(item, harness).expect("plans the unpin");
    iskillo.apply(&plan).expect("unpins").id
}

/// Every Skill `harness` loads under `name`, with its entry and item id.
fn loaded(iskillo: &Iskillo, harness: Harness, name: &str) -> Vec<(String, HarnessEntry)> {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .filter(|item| item.name == name)
        .filter_map(|item| item.entry(harness).map(|e| (item.id.clone(), e.clone())))
        .filter(|(_, entry)| entry.state == State::On)
        .collect()
}

fn entry(iskillo: &Iskillo, id: &str, harness: Harness) -> Option<HarnessEntry> {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.id == id)
        .and_then(|item| item.entry(harness).cloned())
}

fn unseen(iskillo: &Iskillo, id: &str, harness: Harness) -> Option<UnseenReason> {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.id == id)
        .and_then(|item| item.unseen.iter().find(|u| u.harness == harness).cloned())
        .map(|u| u.reason)
}

/// Every file under `folder` with its bytes, by path from it.
fn files_in(folder: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(at: &Path, from: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(at).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, from, out);
            } else {
                let rel = path.strip_prefix(from).unwrap().to_path_buf();
                out.push((rel, fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(folder, folder, &mut out);
    out.sort();
    out
}

/// Everything under the home except iskillo's data folder: each file's
/// bytes, each link's target as written, each empty folder.
fn snapshot(home: &FakeHome, data_dir: &Path) -> Vec<(PathBuf, String)> {
    fn walk(at: &Path, skip: &Path, out: &mut Vec<(PathBuf, String)>) {
        let mut entries: Vec<_> = fs::read_dir(at).unwrap().map(Result::unwrap).collect();
        if entries.is_empty() {
            out.push((at.to_path_buf(), "<empty folder>".to_owned()));
        }
        entries.sort_by_key(|e| e.path());
        for entry in entries {
            let path = entry.path();
            if path == skip {
                continue;
            }
            if is_link(&path) {
                let target = fs::read_link(&path).unwrap_or_default();
                out.push((path, format!("link to {}", target.display())));
            } else if path.is_dir() {
                walk(&path, skip, out);
            } else {
                let bytes = fs::read(&path).unwrap();
                out.push((path, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
    }
    let mut out = Vec::new();
    walk(home.path(), data_dir, &mut out);
    out
}

// --- Claude Code: the link becomes a frozen copy -------------------------------

#[test]
fn pinning_in_claude_code_replaces_its_link_with_a_frozen_copy_of_the_library_folder() {
    let (home, iskillo) = machine();
    let library = files_in(&home.join(".agents/skills/release-notes"));

    pin(&iskillo, SKILL, Harness::ClaudeCode);

    let copy = home.join(".claude/skills/release-notes");
    assert!(!is_link(&copy), "a plain folder now");
    assert_eq!(files_in(&copy), library, "exactly the Library's files");
    assert_eq!(
        files_in(&home.join(".agents/skills/release-notes")),
        library,
        "the Library stays as it was"
    );
    // Claude Code loads one release-notes: the copy, pinned, still on.
    let claude = loaded(&iskillo, Harness::ClaudeCode, SKILL);
    assert_eq!(claude.len(), 1, "{claude:?}");
    assert_eq!(claude[0].0, CLAUDE_COPY_ID);
    assert_eq!(claude[0].1.placement, Placement::Pinned);
    // The Library Skill says why Claude Code doesn't use it.
    assert_eq!(entry(&iskillo, LIBRARY_ID, Harness::ClaudeCode), None);
    assert!(matches!(
        unseen(&iskillo, LIBRARY_ID, Harness::ClaudeCode),
        Some(UnseenReason::Pinned { copy }) if copy.path.ends_with(".claude/skills/release-notes")
    ));
    // Codex still reads the Library.
    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "{codex:?}");
    assert_eq!(codex[0].0, LIBRARY_ID);
}

#[test]
fn the_pin_record_is_kept_in_the_data_folder_and_activity_has_one_entry_for_both() {
    let (_home, iskillo) = machine();

    let id = pin(&iskillo, SKILL, Harness::ClaudeCode);

    let record = fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).expect("a record");
    let record: serde_json::Value = serde_json::from_str(&record).unwrap();
    let pins = record["pins"].as_object().expect("pins");
    assert_eq!(pins.len(), 1);
    let pinned = pins.values().next().unwrap();
    assert_eq!(pinned["harness"], "claude");
    assert_eq!(pinned["skill"], SKILL);
    assert!(pinned["since"].is_string());
    let activity = iskillo.activity().expect("reads Activity");
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].id, id);
    assert!(
        activity[0]
            .files
            .iter()
            .any(|f| f.file.path == iskillo.data_dir().join(PINS_FILE)),
        "the record is part of the change"
    );
}

#[test]
fn a_library_change_never_reaches_the_pinned_copy() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    let pinned = files_in(&home.join(".claude/skills/release-notes"));

    // `npx skills update` rewrites the Library folder.
    home.write(
        ".agents/skills/release-notes/SKILL.md",
        "---\nname: release-notes\ndescription: Newer.\n---\nNewer.\n",
    );

    assert_eq!(files_in(&home.join(".claude/skills/release-notes")), pinned);
}

#[test]
fn undoing_a_pin_puts_the_link_back_exactly_and_forgets_the_record() {
    let (home, iskillo) = machine();
    let before = snapshot(&home, iskillo.data_dir());
    let id = pin(&iskillo, SKILL, Harness::ClaudeCode);

    iskillo.undo(id).expect("undoes");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(is_link(&home.join(".claude/skills/release-notes")));
    assert!(!iskillo.data_dir().join(PINS_FILE).exists());
    assert_eq!(
        loaded(&iskillo, Harness::ClaudeCode, SKILL)[0].0,
        LIBRARY_ID
    );
}

#[test]
fn unpin_brings_the_link_back_and_its_undo_brings_back_the_copy_with_any_edits() {
    let (home, iskillo) = machine();
    let before = snapshot(&home, iskillo.data_dir());
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    // The user edits the frozen copy.
    home.write(".claude/skills/release-notes/NOTES.md", "my own notes\n");
    let pinned = snapshot(&home, iskillo.data_dir());

    // Asked about by the copy's id or the Library Skill's.
    let id = unpin(&iskillo, CLAUDE_COPY_ID, Harness::ClaudeCode);

    assert_eq!(
        snapshot(&home, iskillo.data_dir()),
        before,
        "the link is back"
    );
    assert_eq!(
        loaded(&iskillo, Harness::ClaudeCode, SKILL)[0].0,
        LIBRARY_ID
    );
    iskillo.undo(id).expect("undoes the unpin");
    assert_eq!(
        snapshot(&home, iskillo.data_dir()),
        pinned,
        "the copy is back, edits too"
    );
    assert_eq!(
        entry(&iskillo, CLAUDE_COPY_ID, Harness::ClaudeCode).map(|e| e.placement),
        Some(Placement::Pinned)
    );
}

#[test]
fn a_pinned_skill_keeps_its_state_and_switch_in_claude_code() {
    let (home, iskillo) = machine();
    let off = iskillo
        .plan_turn(LIBRARY_ID, Harness::ClaudeCode, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&off).expect("turns off");
    let settings = fs::read_to_string(home.join(".claude/settings.json")).unwrap();

    pin(&iskillo, SKILL, Harness::ClaudeCode);

    assert_eq!(
        fs::read_to_string(home.join(".claude/settings.json")).unwrap(),
        settings,
        "same folder name, same key: nothing to change"
    );
    assert_eq!(
        entry(&iskillo, CLAUDE_COPY_ID, Harness::ClaudeCode).map(|e| e.state),
        Some(State::Off)
    );
    // The pinned copy is switched like any Skill.
    let on = iskillo
        .plan_turn(CLAUDE_COPY_ID, Harness::ClaudeCode, Scope::Global, true)
        .expect("plans");
    iskillo.apply(&on).expect("turns on");
    assert_eq!(
        entry(&iskillo, CLAUDE_COPY_ID, Harness::ClaudeCode).map(|e| e.state),
        Some(State::On)
    );
}

#[test]
fn claude_code_pin_is_unavailable_while_opencode_reads_claude_codes_folder() {
    let home = FakeHome::builder()
        .claude_code()
        .opencode()
        .library()
        .build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

    let refused = iskillo.plan_pin(SKILL, Harness::ClaudeCode);

    assert!(
        matches!(refused, Err(PinError::OpenCodeReadsClaudeFolder { .. })),
        "{refused:?}"
    );
    // Once OpenCode's service skips Claude Code's folder, it's available.
    home.write(
        ".config/opencode/service.json",
        r#"{ "env": { "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS": "1" } }"#,
    );
    assert!(iskillo.plan_pin(SKILL, Harness::ClaudeCode).is_ok());
}

// --- Codex: the Library entry goes off there, the copy into its own folder ----

#[test]
fn pinning_in_codex_turns_the_library_entry_off_there_and_puts_the_copy_in_its_own_folder() {
    let (home, iskillo) = machine();
    let library = files_in(&home.join(".agents/skills/release-notes"));

    pin(&iskillo, SKILL, Harness::Codex);

    let copy = home.join(".codex/skills/release-notes");
    assert_eq!(files_in(&copy), library);
    let config = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(config.contains("enabled = false"), "{config}");
    // Codex loads one release-notes: the pinned copy.
    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "{codex:?}");
    assert_eq!(codex[0].0, CODEX_COPY_ID);
    assert_eq!(codex[0].1.placement, Placement::Pinned);
    assert_eq!(entry(&iskillo, LIBRARY_ID, Harness::Codex), None);
    assert!(matches!(
        unseen(&iskillo, LIBRARY_ID, Harness::Codex),
        Some(UnseenReason::Pinned { .. })
    ));
    // Claude Code still uses the Library through its link.
    assert_eq!(
        entry(&iskillo, LIBRARY_ID, Harness::ClaudeCode).map(|e| e.placement),
        Some(Placement::Linked)
    );
    // The Library entry Codex has turned off can't be switched back on there.
    assert!(
        iskillo
            .plan_turn(LIBRARY_ID, Harness::Codex, Scope::Global, true)
            .is_err()
    );
}

#[test]
fn a_codex_pin_keeps_the_state_the_library_entry_had() {
    let (_home, iskillo) = machine();
    let off = iskillo
        .plan_turn(LIBRARY_ID, Harness::Codex, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&off).expect("turns off");

    pin(&iskillo, SKILL, Harness::Codex);

    assert_eq!(
        entry(&iskillo, CODEX_COPY_ID, Harness::Codex).map(|e| e.state),
        Some(State::Off)
    );
    assert!(loaded(&iskillo, Harness::Codex, SKILL).is_empty());
}

#[test]
fn undoing_a_codex_pin_and_unpinning_both_put_everything_back() {
    let (home, iskillo) = machine();
    let before = snapshot(&home, iskillo.data_dir());

    let id = pin(&iskillo, SKILL, Harness::Codex);
    iskillo.undo(id).expect("undoes");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);

    pin(&iskillo, SKILL, Harness::Codex);
    unpin(&iskillo, LIBRARY_ID, Harness::Codex);
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "{codex:?}");
    assert_eq!(codex[0].0, LIBRARY_ID);
}

#[test]
fn unpinning_a_codex_copy_that_was_turned_off_leaves_the_library_entry_off() {
    let (_home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);
    let off = iskillo
        .plan_turn(CODEX_COPY_ID, Harness::Codex, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&off).expect("turns the copy off");

    unpin(&iskillo, CODEX_COPY_ID, Harness::Codex);

    assert_eq!(
        entry(&iskillo, LIBRARY_ID, Harness::Codex).map(|e| e.state),
        Some(State::Off)
    );
}

#[test]
fn something_already_in_codexs_folder_makes_pin_unavailable_there() {
    let (home, iskillo) = machine();
    home.write(".codex/skills/release-notes/README.md", "someone's own\n");

    let refused = iskillo.plan_pin(SKILL, Harness::Codex);

    assert!(
        matches!(refused, Err(PinError::InTheWay { .. })),
        "{refused:?}"
    );
}

// --- Where Pin isn't available ---------------------------------------------------

#[test]
fn opencode_pin_is_unavailable_because_it_switches_skills_by_name() {
    let home = FakeHome::builder().opencode().library().build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

    let refused = iskillo.plan_pin(SKILL, Harness::OpenCode);

    assert!(
        matches!(refused, Err(PinError::OpenCodeKeysByName { .. })),
        "{refused:?}"
    );
}

#[test]
fn only_library_skills_are_pinned() {
    let home = FakeHome::builder()
        .claude_code()
        .library()
        .orchestra()
        .build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

    let orchestra = iskillo.plan_pin("chart-maker", Harness::ClaudeCode);
    let own_folder = iskillo.plan_pin("meeting-notes", Harness::ClaudeCode);

    assert!(
        matches!(orchestra, Err(PinError::InstalledBy { .. })),
        "{orchestra:?}"
    );
    assert!(
        matches!(own_folder, Err(PinError::NotInLibrary { .. })),
        "{own_folder:?}"
    );
}

#[test]
fn a_skill_already_pinned_there_is_not_pinned_again() {
    let (_home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);

    let again = iskillo.plan_pin(CLAUDE_COPY_ID, Harness::ClaudeCode);

    assert!(
        matches!(again, Err(PinError::AlreadyPinned { .. })),
        "{again:?}"
    );
}

#[test]
fn a_pin_planned_before_the_library_folder_changed_writes_nothing() {
    let (home, iskillo) = machine();
    let plan = iskillo.plan_pin(SKILL, Harness::ClaudeCode).expect("plans");
    home.write(
        ".agents/skills/release-notes/SKILL.md",
        "changed meanwhile\n",
    );
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.apply(&plan);

    assert!(
        matches!(refused, Err(WriteError::FolderChangedSincePlanned { .. })),
        "{refused:?}"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(iskillo.activity().unwrap().is_empty());
}

// --- Where Pin meets Item detail, Item Updates and Uninstall ---------------------

#[test]
fn item_detail_offers_pin_and_unpin_under_each_ai_tool() {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .build();
    home.write(
        ".config/opencode/service.json",
        r#"{ "env": { "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS": "1" } }"#,
    );
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let state = |id: &str, harness: Harness| {
        iskillo
            .item_detail(id, Scope::Global)
            .expect("found")
            .pins
            .into_iter()
            .find(|p| p.harness == harness)
            .map(|p| p.pin)
    };
    assert!(matches!(
        state(LIBRARY_ID, Harness::ClaudeCode),
        Some(PinState::Available { .. })
    ));
    assert_eq!(
        state(LIBRARY_ID, Harness::Codex),
        Some(PinState::Available { notes: Vec::new() })
    );
    assert!(matches!(
        state(LIBRARY_ID, Harness::OpenCode),
        Some(PinState::Unavailable {
            reason: PinError::OpenCodeKeysByName { .. }
        })
    ));

    pin(&iskillo, SKILL, Harness::ClaudeCode);

    for id in [LIBRARY_ID, CLAUDE_COPY_ID] {
        assert!(
            matches!(
                state(id, Harness::ClaudeCode),
                Some(PinState::Pinned { unpin: None, .. })
            ),
            "{id}: {:?}",
            state(id, Harness::ClaudeCode)
        );
    }
}

#[test]
fn a_library_skill_pinned_in_codex_still_works_there_as_its_copy() {
    let (_home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);

    let detail = iskillo
        .item_detail(LIBRARY_ID, Scope::Global)
        .expect("found");

    let compatibility = detail
        .compatibility
        .iter()
        .find(|c| c.harness == Harness::Codex)
        .map(|c| c.compatibility.clone());
    assert_eq!(compatibility, Some(Compatibility::Works));
    let reach = detail
        .reach
        .iter()
        .find(|r| r.harness == Harness::Codex)
        .map(|r| r.reach.clone());
    assert!(
        matches!(
            reach,
            Some(Reach::Unseen {
                reason: UnseenReason::Pinned { .. }
            })
        ),
        "{reach:?}"
    );
    let copy = iskillo
        .item_detail(CODEX_COPY_ID, Scope::Global)
        .expect("found");
    assert!(
        copy.reach
            .iter()
            .any(|r| r.harness == Harness::Codex && matches!(r.reach, Reach::Pinned { .. }))
    );
}

#[test]
fn an_update_of_a_pinned_skill_names_the_ai_tools_it_does_not_reach() {
    let (home, _) = machine();
    let tree = serde_json::json!({
        "sha": "c".repeat(40),
        "truncated": false,
        "tree": [
            { "path": "skills", "type": "tree", "sha": "a".repeat(40) },
            { "path": "skills/release-notes", "type": "tree", "sha": "9".repeat(40) },
        ],
    })
    .to_string();
    let sources = CannedSources::new().answer(
        "https://api.github.com/repos/acme-labs/agent-skills/git/trees/HEAD?recursive=1",
        tree,
    );
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(sources),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    iskillo.check_item_updates().expect("checks");

    let updates = iskillo.item_updates().expect("kept");

    let update = updates
        .items
        .iter()
        .find(|u| matches!(&u.item, Updatable::Skill { name, .. } if name == SKILL))
        .expect("a result");
    assert_eq!(update.pinned, vec![Harness::ClaudeCode]);
    assert!(update.item_ids.contains(&LIBRARY_ID.to_owned()));
    assert!(
        !update.item_ids.contains(&CLAUDE_COPY_ID.to_owned()),
        "the pinned copy isn't marked as having an update"
    );
}

#[test]
fn uninstall_leaves_a_pinned_copy_and_names_it() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    let copy = files_in(&home.join(".claude/skills/release-notes"));

    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    assert_eq!(plan.pinned.len(), 1, "{:?}", plan.pinned);
    assert_eq!(plan.pinned[0].harness, Harness::ClaudeCode);
    let entry = iskillo.uninstall(&plan).expect("uninstalls");

    assert!(!home.join(".agents/skills/release-notes").exists());
    assert_eq!(files_in(&home.join(".claude/skills/release-notes")), copy);
    assert_eq!(
        loaded(&iskillo, Harness::ClaudeCode, SKILL)[0].0,
        CLAUDE_COPY_ID,
        "Claude Code keeps using the pinned copy"
    );
    assert!(matches!(
        iskillo.plan_unpin(CLAUDE_COPY_ID, Harness::ClaudeCode),
        Err(PinError::LibraryGone { .. })
    ));
    iskillo.undo(entry.id).expect("undoes the uninstall");
    assert!(
        iskillo
            .plan_unpin(CLAUDE_COPY_ID, Harness::ClaudeCode)
            .is_ok()
    );
}

#[test]
fn uninstall_after_a_codex_pin_leaves_codex_with_the_copy() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);

    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    assert_eq!(plan.pinned.len(), 1);
    iskillo.uninstall(&plan).expect("uninstalls");

    assert!(home.join(".codex/skills/release-notes/SKILL.md").is_file());
    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "{codex:?}");
    assert_eq!(codex[0].0, CODEX_COPY_ID);
}

/// What `npx skills add` puts back: the Library folder as it was.
fn put_back(folder: &Path, files: Vec<(PathBuf, Vec<u8>)>) {
    for (rel, bytes) in files {
        let to = folder.join(rel);
        fs::create_dir_all(to.parent().unwrap()).unwrap();
        fs::write(to, bytes).unwrap();
    }
}

#[test]
fn uninstall_keeps_the_codex_switch_a_pin_depends_on() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);
    let config = fs::read_to_string(home.join(".codex/config.toml")).unwrap();

    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");

    assert!(
        plan.kept.iter().any(|kept| kept.harness == Harness::Codex
            && kept.reason == iskillo_core::KeptReason::PinnedThere),
        "{:?}",
        plan.kept
    );
    iskillo.uninstall(&plan).expect("uninstalls");
    assert_eq!(
        fs::read_to_string(home.join(".codex/config.toml")).unwrap(),
        config
    );
}

/// Review #26: Codex pin, Uninstall, then `npx skills add` puts the Skill
/// back in the Library. Codex must not load two release-notes.
#[test]
fn a_codex_pin_survives_uninstall_and_the_skill_coming_back() {
    let (home, iskillo) = machine();
    let library = home.join(".agents/skills/release-notes");
    let saved = files_in(&library);
    pin(&iskillo, SKILL, Harness::Codex);
    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    iskillo.uninstall(&plan).expect("uninstalls");

    put_back(&library, saved);

    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "Codex loads two: {codex:?}");
    assert_eq!(codex[0].0, CODEX_COPY_ID);
    // The pin is whole again: Unpin works.
    unpin(&iskillo, SKILL, Harness::Codex);
    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "{codex:?}");
    // The Library's (with no lock record now, a plain Library entry).
    assert_ne!(codex[0].0, CODEX_COPY_ID);
    assert!(!home.join(".codex/skills/release-notes").exists());
}

/// Codex pin, Uninstall, then iskillo's own Install of the same Skill: it
/// leaves Codex on the pinned copy, says so, and Codex loads one.
#[test]
fn installing_a_skill_again_leaves_codex_on_its_pinned_copy() {
    use iskillo_core::{InstallChoices, TargetNote};
    use iskillo_testkit::github::FakeRepo;

    let home = FakeHome::builder().claude_code().codex().library().build();
    let repo = FakeRepo::new("acme-labs", "agent-skills").file(
        "skills/release-notes/SKILL.md",
        "---\nname: release-notes\ndescription: Draft release notes.\n---\n",
    );
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    pin(&iskillo, SKILL, Harness::Codex);
    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    iskillo.uninstall(&plan).expect("uninstalls");
    let check = iskillo.check_source(&repo.link()).expect("checks");

    let choices = InstallChoices {
        turn_on: true,
        ..InstallChoices::default()
    };
    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");

    let codex = plan
        .targets
        .iter()
        .find(|t| t.harness == Harness::Codex)
        .expect("Codex is a target");
    assert!(!codex.ticked, "{codex:?}");
    assert!(codex.notes.contains(&TargetNote::PinnedThere), "{codex:?}");
    assert!(!plan.outcome.gets_it.contains(&Harness::Codex));
    assert!(!plan.outcome.turned_off_in.contains(&Harness::Codex));
    iskillo.install(&check.copy, &plan).expect("installs");

    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "Codex loads two: {codex:?}");
    assert_eq!(codex[0].0, CODEX_COPY_ID);
    assert_eq!(loaded(&iskillo, Harness::ClaudeCode, SKILL).len(), 1);
}

/// Review #26: `npx skills update -g` with Claude Code installed calls
/// `createSymlink(canonicalDir, agentDir)` for `~/.claude/skills/<name>`,
/// which `rm -r`s a real folder there and makes the link again
/// (vercel-labs/skills 71e158f, src/agents/installer.ts:283-314). The pinned
/// copy is then gone, and iskillo should at least say so.
#[cfg(unix)]
#[test]
fn review_npx_skills_update_replacing_a_claude_pin_is_not_silent() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    let copy = home.join(".claude/skills/release-notes");
    // What npx skills update does to it.
    fs::remove_dir_all(&copy).unwrap();
    std::os::unix::fs::symlink("../../.agents/skills/release-notes", &copy).unwrap();

    let inventory = iskillo.inventory(Scope::Global);
    let record = fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).unwrap();
    assert!(
        record.contains("release-notes"),
        "the record stays: {record}"
    );
    assert!(
        !inventory.problems.is_empty(),
        "a pin whose copy npx skills replaced is silently dropped"
    );
}

/// What `npx skills update` does to a Claude Code pin: the copy goes and the
/// link to the Library is made again, as it was before the Pin.
fn npx_skills_relinks(home: &FakeHome) {
    fs::remove_dir_all(home.join(".claude/skills/release-notes")).unwrap();
    home.link_dir(
        ".claude/skills/release-notes",
        LinkTarget::Relative("../../.agents/skills/release-notes"),
    );
}

#[test]
fn a_claude_pin_npx_skills_replaced_is_a_problem_and_its_page_says_so() {
    use iskillo_core::inventory::Problem;
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);

    npx_skills_relinks(&home);

    let inventory = iskillo.inventory(Scope::Global);
    assert!(
        inventory.problems.iter().any(|p| matches!(
            p,
            Problem::PinnedCopyReplaced {
                harness: Harness::ClaudeCode,
                skill,
                replaced_by_link: true,
                ..
            } if skill == SKILL
        )),
        "{:?}",
        inventory.problems
    );
    let detail = iskillo
        .item_detail(LIBRARY_ID, Scope::Global)
        .expect("found");
    let claude = detail
        .pins
        .iter()
        .find(|p| p.harness == Harness::ClaudeCode)
        .map(|p| p.pin.clone());
    assert!(
        matches!(
            claude,
            Some(PinState::Replaced {
                replaced_by_link: true,
                pin_again: None,
                ..
            })
        ),
        "{claude:?}"
    );
}

#[test]
fn forgetting_a_replaced_pin_is_one_undoable_change_and_pin_is_offered_again() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    npx_skills_relinks(&home);
    let records = fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).unwrap();

    let plan = iskillo
        .plan_forget_pin(LIBRARY_ID, Harness::ClaudeCode)
        .expect("plans");
    let entry = iskillo.apply(&plan).expect("forgets");

    assert!(iskillo.inventory(Scope::Global).problems.is_empty());
    let state = |iskillo: &Iskillo| {
        iskillo
            .item_detail(LIBRARY_ID, Scope::Global)
            .expect("found")
            .pins
            .into_iter()
            .find(|p| p.harness == Harness::ClaudeCode)
            .map(|p| p.pin)
    };
    assert!(matches!(state(&iskillo), Some(PinState::Available { .. })));
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(
        fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).unwrap(),
        records
    );
    assert!(matches!(state(&iskillo), Some(PinState::Replaced { .. })));
    // A live Pin isn't forgotten: it's unpinned.
    let (_home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    assert!(matches!(
        iskillo.plan_forget_pin(LIBRARY_ID, Harness::ClaudeCode),
        Err(PinError::NotReplaced { .. })
    ));
}

#[test]
fn pinning_again_after_npx_skills_replaced_the_copy_freezes_a_new_one() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    npx_skills_relinks(&home);
    home.write(".agents/skills/release-notes/SKILL.md", "updated\n");

    pin(&iskillo, SKILL, Harness::ClaudeCode);

    let copy = home.join(".claude/skills/release-notes");
    assert!(!is_link(&copy));
    assert_eq!(
        fs::read_to_string(copy.join("SKILL.md")).unwrap(),
        "updated\n"
    );
    assert!(iskillo.inventory(Scope::Global).problems.is_empty());
    let records = fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).unwrap();
    assert_eq!(records.matches("\"skill\"").count(), 1, "{records}");
}

#[test]
fn a_claude_code_pin_says_npx_skills_replaces_it_and_a_codex_pin_does_not() {
    use iskillo_core::PlanNote;
    let (_home, iskillo) = machine();

    let claude = iskillo.plan_pin(SKILL, Harness::ClaudeCode).expect("plans");
    let codex = iskillo.plan_pin(SKILL, Harness::Codex).expect("plans");

    assert_eq!(
        claude.notes,
        vec![PlanNote::NpxSkillsReplacesPin {
            harness: Harness::ClaudeCode,
            skill: SKILL.to_owned()
        }]
    );
    assert!(claude.notes[0].to_string().contains("npx skills update"));
    assert!(codex.notes.is_empty(), "{:?}", codex.notes);
}

// --- #82: a Codex pin whose copy the user deleted -----------------------------

/// The Pin records in iskillo's data folder, as JSON.
fn records(iskillo: &Iskillo) -> serde_json::Value {
    let text = fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).expect("a records file");
    serde_json::from_str(&text).unwrap()
}

/// Review #26 (#82): the user deletes Codex's pinned copy, then pins again.
/// The first Pin's own path rule turned the Library entry off, but the new
/// copy must get the state the Library entry had before that Pin: on.
#[test]
fn review2_codex_pin_again_after_copy_deleted_keeps_it_on() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);
    fs::remove_dir_all(home.join(".codex/skills/release-notes")).unwrap();

    pin(&iskillo, SKILL, Harness::Codex);

    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "Codex loads none or two: {codex:?}");
    assert_eq!(codex[0].0, CODEX_COPY_ID);
    assert_eq!(codex[0].1.placement, Placement::Pinned);
}

#[test]
fn a_codex_pin_records_the_state_the_library_entry_had() {
    let (_home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);
    let pinned = records(&iskillo);
    let record = pinned["pins"].as_object().unwrap().values().next().unwrap();
    assert_eq!(record["libraryOn"], true, "{record}");

    // Claude Code's pin has nothing of the kind to remember.
    let (_home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    let pinned = records(&iskillo);
    let record = pinned["pins"].as_object().unwrap().values().next().unwrap();
    assert!(record.get("libraryOn").is_none(), "{record}");
}

#[test]
fn pinning_again_in_codex_keeps_a_library_entry_that_was_off_off() {
    let (home, iskillo) = machine();
    let off = iskillo
        .plan_turn(LIBRARY_ID, Harness::Codex, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&off).expect("turns off");
    pin(&iskillo, SKILL, Harness::Codex);
    fs::remove_dir_all(home.join(".codex/skills/release-notes")).unwrap();

    pin(&iskillo, SKILL, Harness::Codex);

    assert_eq!(
        entry(&iskillo, CODEX_COPY_ID, Harness::Codex).map(|e| e.state),
        Some(State::Off)
    );
    assert!(loaded(&iskillo, Harness::Codex, SKILL).is_empty());
}

/// Forgetting a Codex pin whose copy is gone takes away the Pin's own switch
/// too: the Library entry gets back the state it had before the Pin, so
/// Codex loads it again.
#[test]
fn forgetting_a_codex_pin_whose_copy_was_deleted_turns_the_library_entry_back_on() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);
    fs::remove_dir_all(home.join(".codex/skills/release-notes")).unwrap();
    let before = snapshot(&home, iskillo.data_dir());
    let records_before = fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).unwrap();

    let plan = iskillo
        .plan_forget_pin(LIBRARY_ID, Harness::Codex)
        .expect("plans");
    let forgot = iskillo.apply(&plan).expect("forgets");

    let codex = loaded(&iskillo, Harness::Codex, SKILL);
    assert_eq!(codex.len(), 1, "Codex loads nothing: {codex:?}");
    assert_eq!(codex[0].0, LIBRARY_ID);
    assert!(iskillo.inventory(Scope::Global).problems.is_empty());
    assert_eq!(activity_len(&iskillo), 2, "one entry for the forget");

    iskillo.undo(forgot.id).expect("undoes");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert_eq!(
        fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).unwrap(),
        records_before
    );
}

#[test]
fn forgetting_a_codex_pin_of_a_library_entry_that_was_off_leaves_it_off() {
    let (home, iskillo) = machine();
    let off = iskillo
        .plan_turn(LIBRARY_ID, Harness::Codex, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&off).expect("turns off");
    pin(&iskillo, SKILL, Harness::Codex);
    fs::remove_dir_all(home.join(".codex/skills/release-notes")).unwrap();

    let plan = iskillo
        .plan_forget_pin(LIBRARY_ID, Harness::Codex)
        .expect("plans");
    iskillo.apply(&plan).expect("forgets");

    assert_eq!(
        entry(&iskillo, LIBRARY_ID, Harness::Codex).map(|e| e.state),
        Some(State::Off)
    );
}

/// A Codex pin recorded before iskillo kept the Library entry's state: Pin
/// again and Forget give the Library entry the state Codex's rules for every
/// Skill of that name give it (on, unless a rule by name turns it off), and
/// the plan says that's a guess.
#[test]
fn a_codex_pin_recorded_without_the_library_state_falls_back_to_codexs_rules_by_name_and_says_so() {
    use iskillo_core::PlanNote;
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);
    let file = iskillo.data_dir().join(PINS_FILE);
    let text = fs::read_to_string(&file).unwrap();
    let old = text.replace("\"libraryOn\": true,", "");
    assert_ne!(old, text, "the record had the field: {text}");
    fs::write(&file, old).unwrap();
    fs::remove_dir_all(home.join(".codex/skills/release-notes")).unwrap();

    let plan = iskillo.plan_pin(SKILL, Harness::Codex).expect("plans");

    assert!(
        plan.notes.contains(&PlanNote::EarlierStateGuessed {
            harness: Harness::Codex,
            skill: SKILL.to_owned(),
            on: true,
        }),
        "{:?}",
        plan.notes
    );
    iskillo.apply(&plan).expect("pins again");
    assert_eq!(
        entry(&iskillo, CODEX_COPY_ID, Harness::Codex).map(|e| e.state),
        Some(State::On)
    );
}

fn activity_len(iskillo: &Iskillo) -> usize {
    iskillo.activity().expect("reads Activity").len()
}
