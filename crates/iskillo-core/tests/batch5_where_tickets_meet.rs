//! Where batch 5's tickets meet: Pin a copy (#26) and Make available in
//! Codex (#37) both put something at `~/.codex/skills/<name>`; Uninstall
//! (#33) reads both their records; Install of Plugins and MCP Servers (#31)
//! shares Install with Pin's `PinnedThere`.

use iskillo_core::inventory::{Placement, Problem, State};
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    CantMakeAvailable, Environment, Harness, InstallChoices, Iskillo, KeptReason,
    MakeAvailableError, PinError, PinState, SafetyCheck, Scope, SetupFindingKind, TargetNote,
};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, LinkTarget, is_link};
use std::fs;
use std::path::Path;

const SKILL: &str = "release-notes";
const LIBRARY_ID: &str = "npx-skills:acme-labs/agent-skills/release-notes";
const CODEX_PLACE: &str = ".codex/skills/release-notes";
/// An Orchestra Skill whose folder has the Library Skill's folder name.
const ORCHESTRA_STORE: &str = ".orchestra/skills/03-docs/release-notes";
const ORCHESTRA_NAME: &str = "orchestra-release-notes";
const CHART: &str = "orchestra/chart-maker";

/// Claude Code, Codex, the Library and Orchestra, plus an Orchestra Skill
/// kept in a folder named like the Library's release-notes (linked into
/// Claude Code under another name). No OpenCode.
fn machine() -> (FakeHome, Iskillo) {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .library()
        .orchestra()
        .build();
    home.write(
        &format!("{ORCHESTRA_STORE}/SKILL.md"),
        &format!("---\nname: {ORCHESTRA_NAME}\ndescription: Orchestra's notes.\n---\n\nNotes.\n"),
    );
    home.link_dir(
        &format!(".claude/skills/{ORCHESTRA_NAME}"),
        LinkTarget::InHome(ORCHESTRA_STORE),
    );
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    (home, iskillo)
}

/// The Orchestra Skill's id, as the inventory gives it.
fn orchestra_id(iskillo: &Iskillo) -> String {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.folder.path.ends_with("03-docs/release-notes"))
        .map(|item| item.id.clone())
        .expect("the Orchestra Skill is in the inventory")
}

fn make_available(iskillo: &Iskillo, ids: &[String]) {
    let planned = iskillo
        .plan_make_available(ids)
        .expect("plans making it available");
    iskillo
        .make_available(&planned)
        .expect("makes it available");
}

fn pin_codex(iskillo: &Iskillo) {
    let plan = iskillo
        .plan_pin(SKILL, Harness::Codex)
        .expect("plans the pin");
    iskillo.apply(&plan).expect("pins");
}

fn codex_pin_state(iskillo: &Iskillo) -> PinState {
    iskillo
        .item_detail(LIBRARY_ID, Scope::Global)
        .expect("the Library Skill's page")
        .pins
        .into_iter()
        .find(|p| p.harness == Harness::Codex)
        .expect("Codex's pin state")
        .pin
}

/// Every file under `folder`, by path from it, with its bytes.
fn files_in(folder: &Path) -> Vec<(std::path::PathBuf, Vec<u8>)> {
    fn walk(at: &Path, from: &Path, out: &mut Vec<(std::path::PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(at).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() {
                walk(&path, from, out);
            } else {
                out.push((
                    path.strip_prefix(from).unwrap().to_path_buf(),
                    fs::read(&path).unwrap(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(folder, folder, &mut out);
    out.sort();
    out
}

// --- Pin and Make available at the same place in Codex's folder ----------------

#[test]
fn pin_for_codex_is_refused_while_a_made_available_link_is_at_its_place() {
    let (home, iskillo) = machine();
    make_available(&iskillo, &[orchestra_id(&iskillo)]);
    assert!(is_link(&home.join(CODEX_PLACE)));

    let refused = iskillo.plan_pin(SKILL, Harness::Codex);

    assert!(
        matches!(refused, Err(PinError::InTheWay { .. })),
        "{refused:?}"
    );
    assert!(matches!(
        codex_pin_state(&iskillo),
        PinState::Unavailable {
            reason: PinError::InTheWay { .. }
        }
    ));
    assert!(is_link(&home.join(CODEX_PLACE)), "the link is left alone");
}

#[test]
fn make_available_is_refused_while_a_pinned_copy_is_at_its_place() {
    let (home, iskillo) = machine();
    pin_codex(&iskillo);
    let copy = files_in(&home.join(CODEX_PLACE));

    let refused = iskillo.plan_make_available(&[orchestra_id(&iskillo)]);

    assert!(
        matches!(
            refused,
            Err(MakeAvailableError::Skill(
                CantMakeAvailable::InTheWay { .. }
            ))
        ),
        "{refused:?}"
    );
    assert!(!is_link(&home.join(CODEX_PLACE)));
    assert_eq!(files_in(&home.join(CODEX_PLACE)), copy);
    assert!(iskillo.made_available().is_empty());
}

/// A Codex pin whose copy the user deleted, then Make available put its
/// link at the same place: the link is the Orchestra Skill's, never taken
/// for the pinned copy.
#[test]
fn pin_never_takes_a_made_available_link_for_its_pinned_copy() {
    let (home, iskillo) = machine();
    pin_codex(&iskillo);
    fs::remove_dir_all(home.join(CODEX_PLACE)).unwrap();
    make_available(&iskillo, &[orchestra_id(&iskillo)]);
    assert!(is_link(&home.join(CODEX_PLACE)));

    let inventory = iskillo.inventory(Scope::Global);
    let pinned: Vec<_> = inventory
        .all_skills()
        .filter_map(|item| item.entry(Harness::Codex).map(|e| (item, e)))
        .filter(|(_, e)| e.placement == Placement::Pinned)
        .map(|(item, _)| item.id.clone())
        .collect();
    assert!(pinned.is_empty(), "taken for a pinned copy: {pinned:?}");
    let orchestra = inventory
        .all_skills()
        .find(|item| item.name == ORCHESTRA_NAME)
        .expect("the Orchestra Skill");
    assert!(
        orchestra.entry(Harness::Codex).is_some(),
        "Codex sees the Orchestra Skill through its link"
    );
    assert!(
        inventory.problems.iter().any(|p| matches!(
            p,
            Problem::PinnedCopyReplaced { harness: Harness::Codex, skill, .. } if skill == SKILL
        )),
        "the pin's copy is gone, and says so: {:?}",
        inventory.problems
    );
    assert!(matches!(
        codex_pin_state(&iskillo),
        PinState::Replaced { .. }
    ));
}

/// The Orchestra Skill's state in Codex.
fn orchestra_in_codex(iskillo: &Iskillo) -> Option<State> {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.name == ORCHESTRA_NAME)
        .and_then(|item| item.entry(Harness::Codex).map(|e| e.state))
}

/// Forget of a Codex pin whose copy is gone, with Make available's link now
/// at the copy's place: the copy's rules are the Pin's, the link's are the
/// Orchestra Skill's, and Forget leaves those alone (#82).
#[test]
fn review_forget_leaves_the_made_available_skills_switch_alone() {
    let (home, iskillo) = machine();
    pin_codex(&iskillo);
    fs::remove_dir_all(home.join(CODEX_PLACE)).unwrap();
    make_available(&iskillo, &[orchestra_id(&iskillo)]);
    let before = orchestra_in_codex(&iskillo);
    assert_eq!(before, Some(State::Off), "Make available turns it off");

    let plan = iskillo
        .plan_forget_pin(SKILL, Harness::Codex)
        .expect("plans");
    iskillo.apply(&plan).expect("forgets");

    assert_eq!(orchestra_in_codex(&iskillo), before);
}

/// Unpin of that pin is refused (its copy is gone) and never moves the
/// Orchestra Skill's link aside or touches its switch.
#[test]
fn unpin_never_takes_a_made_available_link_for_the_pinned_copy() {
    let (home, iskillo) = machine();
    pin_codex(&iskillo);
    fs::remove_dir_all(home.join(CODEX_PLACE)).unwrap();
    make_available(&iskillo, &[orchestra_id(&iskillo)]);

    let refused = iskillo.plan_unpin(SKILL, Harness::Codex);

    assert!(refused.is_err(), "{refused:?}");
    assert!(is_link(&home.join(CODEX_PLACE)));
    assert_eq!(orchestra_in_codex(&iskillo), Some(State::Off));
}

/// A made-available link left dangling by Orchestra, then removed by the
/// user and replaced by a Codex pin: the record still names the place, but
/// the pinned copy is never a dangling link to remove.
#[test]
fn make_availables_dangling_fix_never_touches_a_pinned_copy() {
    let (home, iskillo) = machine();
    make_available(&iskillo, &[orchestra_id(&iskillo)]);
    fs::remove_dir_all(home.join(ORCHESTRA_STORE)).unwrap();
    let link = home.join(&format!(".claude/skills/{ORCHESTRA_NAME}"));
    fs::remove_file(&link)
        .or_else(|_| fs::remove_dir(&link))
        .unwrap();
    let dangling = home.join(CODEX_PLACE);
    fs::remove_file(&dangling)
        .or_else(|_| fs::remove_dir(&dangling))
        .unwrap();
    pin_codex(&iskillo);
    let copy = files_in(&home.join(CODEX_PLACE));
    assert_eq!(iskillo.made_available().len(), 1, "the record stays");

    let findings = iskillo.check_my_setup().findings;
    assert!(
        !findings.iter().any(|f| matches!(
            &f.kind,
            SetupFindingKind::DanglingLink { link, .. } if link.path.ends_with("release-notes")
        )),
        "{findings:?}"
    );
    assert_eq!(files_in(&home.join(CODEX_PLACE)), copy);
    assert!(matches!(codex_pin_state(&iskillo), PinState::Pinned { .. }));
}

// --- Uninstall with both records -----------------------------------------------

#[test]
fn uninstalling_a_pinned_library_skill_leaves_made_available_records_alone() {
    let (home, iskillo) = machine();
    make_available(&iskillo, &[CHART.to_owned()]);
    pin_codex(&iskillo);
    let record = iskillo.made_available();
    let record_file = iskillo.data_dir().join(iskillo_core::MADE_AVAILABLE_FILE);
    let record_bytes = fs::read(&record_file).unwrap();

    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    assert!(
        plan.kept
            .iter()
            .any(|k| k.harness == Harness::Codex && k.reason == KeptReason::PinnedThere),
        "{:?}",
        plan.kept
    );
    assert_eq!(plan.pinned.len(), 1);
    let entry = iskillo.uninstall(&plan).expect("uninstalls");

    assert_eq!(iskillo.made_available(), record);
    assert_eq!(fs::read(&record_file).unwrap(), record_bytes);
    assert!(is_link(&home.join(".codex/skills/chart-maker")));
    assert!(home.join(CODEX_PLACE).join("SKILL.md").is_file());

    iskillo.undo(entry.id).expect("undoes the uninstall");
    assert_eq!(iskillo.made_available(), record);
    assert!(matches!(codex_pin_state(&iskillo), PinState::Pinned { .. }));
}

// --- Install of a Plugin or MCP Server isn't touched by pins --------------------

fn core_for(home: &FakeHome, repo: &FakeRepo) -> (Iskillo, SafetyCheck) {
    let sources = CannedSources::new().answer_all(repo.answers());
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(sources),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let check = iskillo.check_source(&repo.link()).expect("checks");
    (iskillo, check)
}

/// A Plugin named like the pinned Skill.
fn release_notes_plugin() -> FakeRepo {
    FakeRepo::new("acme", "release-notes")
        .file(
            ".claude-plugin/plugin.json",
            r#"{ "name": "release-notes", "version": "1.0.0", "description": "Release notes." }"#,
        )
        .file("commands/notes.md", "Write release notes.\n")
        .file("README.md", "# Release notes\n")
}

/// An MCP Server named like the pinned Skill.
fn release_notes_server() -> FakeRepo {
    FakeRepo::new("acme", "release-notes")
        .file("README.md", "# Release notes\n")
        .file(
            "package.json",
            r#"{ "name": "@acme/release-notes", "version": "1.0.0" }"#,
        )
        .file(
            "server.json",
            r#"{
  "name": "io.github.acme/release-notes",
  "description": "Release notes.",
  "version": "1.0.0",
  "packages": [ { "registryType": "npm", "identifier": "@acme/release-notes", "version": "1.0.0",
                  "transport": { "type": "stdio" } } ]
}"#,
        )
}

fn pinned_home() -> FakeHome {
    let (home, iskillo) = machine();
    pin_codex(&iskillo);
    assert!(matches!(codex_pin_state(&iskillo), PinState::Pinned { .. }));
    home
}

#[test]
fn installing_a_plugin_named_like_a_pinned_skill_ignores_the_pin() {
    let home = pinned_home();
    let copy = files_in(&home.join(CODEX_PLACE));
    let (iskillo, check) = core_for(&home, &release_notes_plugin());

    let plan = iskillo
        .plan_install(
            &check.copy,
            &InstallChoices {
                turn_on: true,
                ..InstallChoices::default()
            },
        )
        .expect("plans");

    for target in &plan.targets {
        assert!(
            !target.notes.contains(&TargetNote::PinnedThere),
            "{target:?}"
        );
    }
    let codex = plan
        .targets
        .iter()
        .find(|t| t.harness == Harness::Codex)
        .expect("Codex is a target");
    assert!(codex.ticked, "{codex:?}");
    iskillo.install(&check.copy, &plan).expect("installs");
    assert_eq!(files_in(&home.join(CODEX_PLACE)), copy);
    assert!(matches!(codex_pin_state(&iskillo), PinState::Pinned { .. }));
}

#[test]
fn installing_an_mcp_server_named_like_a_pinned_skill_ignores_the_pin() {
    let home = pinned_home();
    let copy = files_in(&home.join(CODEX_PLACE));
    let (iskillo, check) = core_for(&home, &release_notes_server());

    let plan = iskillo
        .plan_install(
            &check.copy,
            &InstallChoices {
                turn_on: true,
                ..InstallChoices::default()
            },
        )
        .expect("plans");

    for target in &plan.targets {
        assert!(
            !target.notes.contains(&TargetNote::PinnedThere),
            "{target:?}"
        );
    }
    let codex = plan
        .targets
        .iter()
        .find(|t| t.harness == Harness::Codex)
        .expect("Codex is a target");
    assert!(codex.ticked, "{codex:?}");
    iskillo.install(&check.copy, &plan).expect("installs");
    assert_eq!(files_in(&home.join(CODEX_PLACE)), copy);
    assert!(matches!(codex_pin_state(&iskillo), PinState::Pinned { .. }));
}

// --- From the batch 5 merge review ------------------------------------------

/// Every file and link under the home, with bytes or link text, leaving out
/// iskillo's data folder and the folders it's in.
fn snapshot(home: &FakeHome, iskillo: &Iskillo) -> Vec<(std::path::PathBuf, String)> {
    fn walk(at: &Path, from: &Path, data: &Path, out: &mut Vec<(std::path::PathBuf, String)>) {
        for entry in fs::read_dir(at).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path == data {
                continue;
            }
            // The data folder's own parents come and go with it.
            if data.starts_with(&path) && path.is_dir() {
                walk(&path, from, data, out);
                continue;
            }
            let rel = path.strip_prefix(from).unwrap().to_path_buf();
            let meta = fs::symlink_metadata(&path).unwrap();
            if meta.file_type().is_symlink() {
                out.push((
                    rel,
                    format!("link:{}", fs::read_link(&path).unwrap().display()),
                ));
            } else if meta.is_dir() {
                out.push((rel.clone(), "dir".into()));
                walk(&path, from, data, out);
            } else {
                out.push((
                    rel,
                    String::from_utf8_lossy(&fs::read(&path).unwrap()).into_owned(),
                ));
            }
        }
    }
    let mut out = Vec::new();
    walk(home.path(), home.path(), iskillo.data_dir(), &mut out);
    out.sort();
    out
}

#[test]
fn uninstall_of_a_claude_pinned_skill_with_a_made_available_twin() {
    let (home, _) = machine();
    let _ = fs::remove_dir_all(home.join(".config/opencode"));
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    make_available(&iskillo, &[orchestra_id(&iskillo)]);
    let plan = iskillo
        .plan_pin(SKILL, Harness::ClaudeCode)
        .expect("plans the Claude pin");
    iskillo.apply(&plan).expect("pins");
    let link = fs::read_link(home.join(CODEX_PLACE)).unwrap();
    let before = snapshot(&home, &iskillo);
    let record = iskillo.made_available();

    let planned = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    assert!(
        !planned
            .plan
            .folders
            .iter()
            .any(|f| f.at().path.ends_with(CODEX_PLACE)),
        "{:?}",
        planned.plan.folders
    );
    assert_eq!(planned.pinned.len(), 1, "{:?}", planned.pinned);
    let entry = iskillo.uninstall(&planned).expect("uninstalls");

    assert_eq!(fs::read_link(home.join(CODEX_PLACE)).unwrap(), link);
    assert_eq!(iskillo.made_available(), record);
    assert!(home.join(".claude/skills/release-notes/SKILL.md").is_file());
    assert!(!home.join(".agents/skills/release-notes").exists());
    let findings = iskillo.check_my_setup().findings;
    assert!(
        !findings
            .iter()
            .any(|f| matches!(&f.kind, SetupFindingKind::DanglingLink { .. })),
        "{findings:?}"
    );
    // Orchestra's twin is still seen by Codex, on its own path rule.
    let inventory = iskillo.inventory(Scope::Global);
    let orchestra = inventory
        .all_skills()
        .find(|item| item.name == ORCHESTRA_NAME)
        .unwrap();
    assert_eq!(orchestra.entry(Harness::Codex).unwrap().state, State::Off);

    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(snapshot(&home, &iskillo), before);
}

#[test]
fn bulk_switches_over_a_pinned_copy_and_a_made_available_skill() {
    let (home, iskillo) = machine();
    make_available(&iskillo, &[CHART.to_owned()]);
    pin_codex(&iskillo);
    let before = snapshot(&home, &iskillo);
    let inventory = iskillo.inventory(Scope::Global);
    let copy_id = inventory
        .all_skills()
        .find(|item| {
            item.entry(Harness::Codex)
                .is_some_and(|e| e.placement == Placement::Pinned)
        })
        .map(|item| item.id.clone())
        .expect("the pinned copy is an Item");
    let state = |iskillo: &Iskillo, id: &str| {
        iskillo
            .inventory(Scope::Global)
            .all_skills()
            .find(|item| item.id == id)
            .and_then(|item| item.entry(Harness::Codex).map(|e| e.state))
    };
    let library_codex = |iskillo: &Iskillo| {
        iskillo
            .inventory(Scope::Global)
            .all_skills()
            .find(|item| item.id == LIBRARY_ID)
            .and_then(|item| item.entry(Harness::Codex).map(|e| (e.state, e.placement)))
    };
    let library_before = library_codex(&iskillo);
    assert_eq!(state(&iskillo, CHART), Some(State::Off));
    assert_eq!(state(&iskillo, &copy_id), Some(State::On));

    let off = iskillo.plan_bulk_turn(
        &[
            (copy_id.clone(), Harness::Codex),
            (CHART.to_owned(), Harness::Codex),
        ],
        Scope::Global,
        false,
    );
    assert!(off.skipped.is_empty(), "{:?}", off.skipped);
    assert!(off.also.is_empty(), "{:?}", off.also);
    let off_entry = iskillo.apply(&off.plan).expect("turns off");
    assert_eq!(state(&iskillo, &copy_id), Some(State::Off));
    assert_eq!(library_codex(&iskillo), library_before);

    let on = iskillo.plan_bulk_turn(
        &[
            (copy_id.clone(), Harness::Codex),
            (CHART.to_owned(), Harness::Codex),
        ],
        Scope::Global,
        true,
    );
    assert!(on.skipped.is_empty(), "{:?}", on.skipped);
    assert!(on.also.is_empty(), "{:?}", on.also);
    let on_entry = iskillo.apply(&on.plan).expect("turns on");
    assert_eq!(state(&iskillo, &copy_id), Some(State::On));
    assert_eq!(state(&iskillo, CHART), Some(State::On));
    assert_eq!(
        library_codex(&iskillo),
        library_before,
        "the Library entry stays off"
    );

    iskillo.undo(on_entry.id).expect("undoes on");
    iskillo.undo(off_entry.id).expect("undoes off");
    assert_eq!(snapshot(&home, &iskillo), before);
    // Unpin still works, and Make available's Undo too.
    let unpin = iskillo
        .plan_unpin(SKILL, Harness::Codex)
        .expect("plans unpin");
    iskillo.apply(&unpin).expect("unpins");
}

#[test]
fn undo_of_make_available_keeps_codex_folder_holding_a_pinned_copy() {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .library()
        .orchestra()
        .build();
    fs::remove_dir_all(home.join(".codex/skills")).unwrap();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let start = snapshot(&home, &iskillo);
    let planned = iskillo
        .plan_make_available(&[CHART.to_owned()])
        .expect("plans");
    let made = iskillo.make_available(&planned).expect("makes available");
    pin_codex(&iskillo);
    let copy = files_in(&home.join(CODEX_PLACE));

    iskillo.undo(made.id).expect("undoes Make available");

    assert!(home.join(".codex/skills").is_dir());
    assert_eq!(files_in(&home.join(CODEX_PLACE)), copy);
    assert!(!home.join(".codex/skills/chart-maker").exists());
    assert!(matches!(codex_pin_state(&iskillo), PinState::Pinned { .. }));
    let unpin = iskillo
        .plan_unpin(SKILL, Harness::Codex)
        .expect("plans unpin");
    iskillo.apply(&unpin).expect("unpins");
    let _ = start;
}

#[test]
fn pin_then_make_available_then_undo_both_puts_codex_folder_back() {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .library()
        .orchestra()
        .build();
    fs::remove_dir_all(home.join(".codex/skills")).unwrap();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let start = snapshot(&home, &iskillo);
    let plan = iskillo
        .plan_pin(SKILL, Harness::Codex)
        .expect("plans the pin");
    let pinned = iskillo.apply(&plan).expect("pins");
    let planned = iskillo
        .plan_make_available(&[CHART.to_owned()])
        .expect("plans");
    let made = iskillo.make_available(&planned).expect("makes available");
    iskillo.undo(made.id).expect("undoes Make available");
    iskillo.undo(pinned.id).expect("undoes the pin");
    let after = snapshot(&home, &iskillo);
    let extra: Vec<_> = after.iter().filter(|e| !start.contains(e)).collect();
    let missing: Vec<_> = start.iter().filter(|e| !after.contains(e)).collect();
    assert!(
        extra.is_empty() && missing.is_empty(),
        "extra {extra:?} missing {missing:?}"
    );
}

/// The app's toast words an Undo from the entry `undo` returns
/// (`undoneWords(entry.steps)`); the UI's fake core says that entry has the
/// reverse steps (Unpin for an undone Pin). The real core returns the
/// original entry, steps as they were.
#[test]
fn undo_of_a_pin_returns_the_pin_entry_with_its_forward_steps() {
    let (_home, iskillo) = machine();
    let plan = iskillo
        .plan_pin(SKILL, Harness::Codex)
        .expect("plans the pin");
    let pinned = iskillo.apply(&plan).expect("pins");
    let undone = iskillo.undo(pinned.id).expect("undoes");
    assert!(
        undone
            .steps
            .iter()
            .any(|s| matches!(s.change, iskillo_core::Change::Pin { .. })),
        "{:?}",
        undone.steps
    );
    assert!(
        !undone
            .steps
            .iter()
            .any(|s| matches!(s.change, iskillo_core::Change::Unpin { .. })),
        "the UI fake's reversed steps would be right: {:?}",
        undone.steps
    );
}
