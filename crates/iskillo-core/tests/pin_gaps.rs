//! Pin a copy: the gaps left after #26 (#82). A pinned copy left behind by
//! Uninstall can be removed; a copy that leaves out links or empty folders
//! says so before pinning; Unpin says beforehand when iskillo's data folder
//! is on another drive; a Library Skill pinned for Claude Code alone stays
//! in My setup; and a Pin planned before the Library changed names the
//! Library's folder.

use iskillo_core::inventory::{HarnessEntry, State, UnseenReason};
use iskillo_core::{
    Change, Environment, Harness, Iskillo, PINS_FILE, PinError, PinState, PlanNote, Scope,
    WriteError,
};
use iskillo_testkit::{FakeHome, is_link};
use std::fs;
use std::path::{Path, PathBuf};

const SKILL: &str = "release-notes";
const LIBRARY_ID: &str = "npx-skills:acme-labs/agent-skills/release-notes";
const CLAUDE_COPY_ID: &str = "folder/release-notes";
const CODEX_COPY_ID: &str = "folder:codex/release-notes";

fn machine() -> (FakeHome, Iskillo) {
    let home = FakeHome::builder().claude_code().codex().library().build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    (home, iskillo)
}

fn pin(iskillo: &Iskillo, item: &str, harness: Harness) -> u64 {
    let plan = iskillo.plan_pin(item, harness).expect("plans the pin");
    iskillo.apply(&plan).expect("pins").id
}

fn uninstall(iskillo: &Iskillo) {
    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    iskillo.uninstall(&plan).expect("uninstalls");
}

fn loaded(iskillo: &Iskillo, harness: Harness, name: &str) -> Vec<(String, HarnessEntry)> {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .filter(|item| item.name == name)
        .filter_map(|item| item.entry(harness).map(|e| (item.id.clone(), e.clone())))
        .filter(|(_, entry)| entry.state == State::On)
        .collect()
}

fn pin_state(iskillo: &Iskillo, id: &str, harness: Harness) -> Option<PinState> {
    iskillo
        .item_detail(id, Scope::Global)
        .expect("found")
        .pins
        .into_iter()
        .find(|p| p.harness == harness)
        .map(|p| p.pin)
}

fn records(iskillo: &Iskillo) -> serde_json::Value {
    let text = fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).expect("a records file");
    serde_json::from_str(&text).unwrap()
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

// --- A pinned copy left after Uninstall can be removed ---------------------------

#[test]
fn after_uninstall_the_claude_code_copy_can_be_removed_and_undone() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);
    uninstall(&iskillo);
    let before = snapshot(&home, iskillo.data_dir());
    let records_before = fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).unwrap();

    // The copy's page says the library's copy is gone and offers to remove it.
    assert!(
        matches!(
            pin_state(&iskillo, CLAUDE_COPY_ID, Harness::ClaudeCode),
            Some(PinState::LibraryGone { remove: None, .. })
        ),
        "{:?}",
        pin_state(&iskillo, CLAUDE_COPY_ID, Harness::ClaudeCode)
    );
    let plan = iskillo
        .plan_remove_pinned_copy(CLAUDE_COPY_ID, Harness::ClaudeCode)
        .expect("plans");
    assert!(
        plan.steps
            .iter()
            .any(|s| matches!(&s.change, Change::RemovePinnedCopy { item } if item == SKILL)),
        "{:?}",
        plan.steps
    );
    let removed = iskillo.apply(&plan).expect("removes");

    assert!(!home.join(".claude/skills/release-notes").exists());
    assert!(loaded(&iskillo, Harness::ClaudeCode, SKILL).is_empty());
    assert!(
        records(&iskillo)["pins"].as_object().unwrap().is_empty(),
        "no pin left"
    );
    assert!(iskillo.inventory(Scope::Global).problems.is_empty());

    iskillo.undo(removed.id).expect("undoes");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert_eq!(
        fs::read_to_string(iskillo.data_dir().join(PINS_FILE)).unwrap(),
        records_before
    );
    assert_eq!(loaded(&iskillo, Harness::ClaudeCode, SKILL).len(), 1);
}

#[test]
fn after_uninstall_the_codex_copy_can_be_removed_with_the_pins_switches() {
    let (home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::Codex);
    uninstall(&iskillo);
    let before = snapshot(&home, iskillo.data_dir());

    let plan = iskillo
        .plan_remove_pinned_copy(CODEX_COPY_ID, Harness::Codex)
        .expect("plans");
    let removed = iskillo.apply(&plan).expect("removes");

    assert!(!home.join(".codex/skills/release-notes").exists());
    assert!(loaded(&iskillo, Harness::Codex, SKILL).is_empty());
    let config = fs::read_to_string(home.join(".codex/config.toml")).unwrap_or_default();
    assert!(
        !config.contains("release-notes"),
        "the pin's switches stay: {config}"
    );
    iskillo.undo(removed.id).expect("undoes");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn removing_a_pinned_copy_is_refused_while_the_library_has_the_skill() {
    let (_home, iskillo) = machine();
    pin(&iskillo, SKILL, Harness::ClaudeCode);

    let refused = iskillo.plan_remove_pinned_copy(CLAUDE_COPY_ID, Harness::ClaudeCode);

    assert!(
        matches!(refused, Err(PinError::LibraryThere { .. })),
        "{refused:?}"
    );
    assert!(matches!(
        pin_state(&iskillo, CLAUDE_COPY_ID, Harness::ClaudeCode),
        Some(PinState::Pinned { unpin: None, .. })
    ));
}

// --- What the copy leaves out is said before pinning -----------------------------

#[test]
fn a_pin_says_which_empty_folders_its_copy_leaves_out() {
    let (home, iskillo) = machine();
    fs::create_dir_all(home.join(".agents/skills/release-notes/drafts/old")).unwrap();
    let note = PlanNote::CopyLeavesOut {
        harness: Harness::Codex,
        skill: SKILL.to_owned(),
        links: Vec::new(),
        empty_folders: vec!["drafts".to_owned()],
    };

    let plan = iskillo.plan_pin(SKILL, Harness::Codex).expect("plans");

    assert!(plan.notes.contains(&note), "{:?}", plan.notes);
    // Said on the Skill's page, before the click.
    match pin_state(&iskillo, LIBRARY_ID, Harness::Codex) {
        Some(PinState::Available { notes }) => assert!(notes.contains(&note), "{notes:?}"),
        other => panic!("{other:?}"),
    }
    iskillo.apply(&plan).expect("pins");
    assert!(!home.join(".codex/skills/release-notes/drafts").exists());
}

#[cfg(unix)]
#[test]
fn a_pin_says_which_links_its_copy_leaves_out() {
    let (home, iskillo) = machine();
    home.write(".agents/skills/release-notes/data/notes.txt", "notes\n");
    std::os::unix::fs::symlink(
        "data/notes.txt",
        home.join(".agents/skills/release-notes/latest.txt"),
    )
    .unwrap();

    let plan = iskillo.plan_pin(SKILL, Harness::ClaudeCode).expect("plans");

    assert!(
        plan.notes.contains(&PlanNote::CopyLeavesOut {
            harness: Harness::ClaudeCode,
            skill: SKILL.to_owned(),
            links: vec!["latest.txt".to_owned()],
            empty_folders: Vec::new(),
        }),
        "{:?}",
        plan.notes
    );
    iskillo.apply(&plan).expect("pins");
    let copy = home.join(".claude/skills/release-notes");
    assert!(copy.join("data/notes.txt").is_file());
    assert!(!is_link(&copy.join("latest.txt")) && !copy.join("latest.txt").exists());
}

#[test]
fn a_pin_of_plain_files_only_says_nothing_of_the_kind() {
    let (_home, iskillo) = machine();

    let plan = iskillo.plan_pin(SKILL, Harness::Codex).expect("plans");

    assert!(plan.notes.is_empty(), "{:?}", plan.notes);
    assert_eq!(
        pin_state(&iskillo, LIBRARY_ID, Harness::Codex),
        Some(PinState::Available { notes: Vec::new() })
    );
}

// --- Unpin with iskillo's data folder on another drive --------------------------

/// The file system `path` (or the nearest folder above it that exists) is on.
#[cfg(target_os = "linux")]
fn device(path: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    let mut at = path;
    loop {
        if let Ok(meta) = fs::metadata(at) {
            return meta.dev();
        }
        at = at.parent().expect("a folder that exists");
    }
}

/// Unpin moves the copy aside into iskillo's data folder whole, which can't
/// be done across file systems: Unpin says so before it's tried. Needs a
/// second file system (`/dev/shm`, a tmpfs on Linux and its CI runners).
#[cfg(target_os = "linux")]
#[test]
fn unpin_says_beforehand_when_iskillos_data_folder_is_on_another_drive() {
    let home = FakeHome::builder().claude_code().codex().library().build();
    let shm = Path::new("/dev/shm");
    if !shm.is_dir() || device(shm) == device(home.path()) {
        eprintln!("skipped: /dev/shm isn't a second file system here");
        return;
    }
    let data = tempfile::tempdir_in(shm).expect("a folder in /dev/shm");
    let iskillo = Iskillo::new(Environment {
        data_dir: data.path().join("iskillo"),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    pin(&iskillo, SKILL, Harness::ClaudeCode);

    let refused = iskillo.plan_unpin(SKILL, Harness::ClaudeCode);

    assert!(
        matches!(refused, Err(PinError::DataFolderOnAnotherDrive { .. })),
        "{refused:?}"
    );
    assert!(
        matches!(
            pin_state(&iskillo, LIBRARY_ID, Harness::ClaudeCode),
            Some(PinState::Pinned {
                unpin: Some(PinError::DataFolderOnAnotherDrive { .. }),
                ..
            })
        ),
        "{:?}",
        pin_state(&iskillo, LIBRARY_ID, Harness::ClaudeCode)
    );
}

// --- Claude Code alone: the Library Skill stays in My setup ----------------------

#[test]
fn for_claude_code_alone_a_pinned_library_skill_stays_listed_with_unpin_on_its_page() {
    let home = FakeHome::builder().claude_code().library().build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    pin(&iskillo, SKILL, Harness::ClaudeCode);

    let inventory = iskillo.inventory(Scope::Global);

    let library = inventory
        .all_skills()
        .find(|item| item.id == LIBRARY_ID)
        .expect("the Library Skill is still listed");
    assert!(library.harnesses.is_empty(), "{:?}", library.harnesses);
    assert!(
        library
            .unseen
            .iter()
            .any(|u| u.harness == Harness::ClaudeCode
                && matches!(u.reason, UnseenReason::Pinned { .. })),
        "{:?}",
        library.unseen
    );
    assert!(matches!(
        pin_state(&iskillo, LIBRARY_ID, Harness::ClaudeCode),
        Some(PinState::Pinned { unpin: None, .. })
    ));
    let plan = iskillo
        .plan_unpin(LIBRARY_ID, Harness::ClaudeCode)
        .expect("plans");
    iskillo.apply(&plan).expect("unpins");
    assert!(is_link(&home.join(".claude/skills/release-notes")));
    let claude = loaded(&iskillo, Harness::ClaudeCode, SKILL);
    assert_eq!(claude.len(), 1, "{claude:?}");
    assert_eq!(claude[0].0, LIBRARY_ID);
}

// --- A Pin planned before the Library changed ------------------------------------

#[test]
fn a_pin_planned_before_the_library_changed_names_the_librarys_folder() {
    let (home, iskillo) = machine();
    let plan = iskillo.plan_pin(SKILL, Harness::ClaudeCode).expect("plans");
    home.write(
        ".agents/skills/release-notes/SKILL.md",
        "changed meanwhile\n",
    );

    let refused = iskillo.apply(&plan);

    match refused {
        Err(WriteError::FolderChangedSincePlanned { folder }) => {
            let shown = Path::new(".agents").join("skills").join("release-notes");
            assert!(folder.ends_with(&*shown.to_string_lossy()), "{folder}");
        }
        other => panic!("{other:?}"),
    }
    assert!(iskillo.activity().unwrap().is_empty());
}
