//! Where batch 5's tickets meet: Pin a copy (#26) and Make available in
//! Codex (#37) both put something at `~/.codex/skills/<name>`; Uninstall
//! (#33) reads both their records; Install of Plugins and MCP Servers (#31)
//! shares Install with Pin's `PinnedThere`.

use iskillo_core::inventory::{Placement, Problem};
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
