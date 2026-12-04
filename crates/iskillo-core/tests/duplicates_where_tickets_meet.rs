//! Where Fix duplicates (#36) meets batch 4's other tickets: Uninstall (#33)
//! of a Library Skill OpenCode's own folder links to, before and after the
//! fix; the Seen twice Finding and its fix on the machine fixture and on the
//! one with Bundles (#27) installed.

use iskillo_core::inventory::Scope;
use iskillo_core::{
    Change, Environment, Harness, Iskillo, SetupFinding, SetupFindingKind, UninstallError,
};
use iskillo_testkit::{FakeHome, LinkTarget, bundles as fixture, is_link};
use std::fs;
use std::path::{Path, PathBuf};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment {
        program_folders: vec![home.join(fixture::PATH_FOLDER)],
        ..Environment::stand_in(home.path())
    })
    .expect("opens")
}

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: {name}.\n---\n")
}

const OPENCODE_ALPHA: &str = ".config/opencode/skills/alpha";
const ALPHA_TARGET: &str = "../../../.agents/skills/alpha";

/// alpha is in the Library, and OpenCode's own folder links to it as well
/// (seen twice); solo is only in Claude Code's folder.
fn library_skill_opencode_links_to() -> FakeHome {
    let home = FakeHome::empty();
    home.write(".config/opencode/opencode.jsonc", "{}\n");
    home.write(".agents/skills/alpha/SKILL.md", &skill_md("alpha"));
    home.write(
        ".agents/.skill-lock.json",
        r#"{ "version": 3, "skills": { "alpha": {
            "source": "acme-labs/alpha-skills",
            "sourceType": "github",
            "skillPath": "skills/alpha/SKILL.md",
            "skillFolderHash": "1f0c9a3be2d4c5e6f708192a3b4c5d6e7f809112"
        } } }"#,
    );
    home.link_dir(OPENCODE_ALPHA, LinkTarget::Relative(ALPHA_TARGET));
    home.write(".claude/skills/solo/SKILL.md", &skill_md("solo"));
    home
}

/// What OpenCode's link to alpha holds before any change, as written: the
/// relative path on Unix; on Windows, where links are junctions, the absolute
/// folder the testkit resolved it to.
fn held(home: &FakeHome) -> PathBuf {
    let held = fs::read_link(home.join(OPENCODE_ALPHA)).expect("OpenCode's link to alpha");
    #[cfg(not(windows))]
    assert_eq!(held, PathBuf::from(ALPHA_TARGET));
    #[cfg(windows)]
    assert!(
        held.is_absolute() && held.ends_with(".agents/skills/alpha"),
        "{held:?}"
    );
    held
}

fn seen_twice(iskillo: &Iskillo) -> Option<SetupFinding> {
    iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| matches!(f.kind, SetupFindingKind::SeenTwice { .. }))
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

// --- Uninstall (#33) ----------------------------------------------------------

#[test]
fn uninstalling_a_library_skill_opencodes_folder_links_to_names_that_link_and_undo_makes_it_again()
{
    let home = library_skill_opencode_links_to();
    let iskillo = open(&home);
    let before = snapshot(&home, iskillo.data_dir());
    let held = held(&home);

    let plan = iskillo.plan_uninstall("alpha").expect("plans");

    let opencode = plan
        .harnesses
        .iter()
        .find(|h| h.harness == Harness::OpenCode)
        .expect("OpenCode is affected");
    assert_eq!(opencode.links.len(), 1, "{:?}", opencode.links);
    assert!(
        opencode.links[0].path.ends_with("alpha"),
        "{:?}",
        opencode.links
    );
    assert!(plan.plan.steps.iter().any(|step| {
        step.harness == Some(Harness::OpenCode)
            && matches!(step.change, Change::Unlink { .. })
            && step.file.path == home.join(OPENCODE_ALPHA)
    }));

    let entry = iskillo.uninstall(&plan).expect("uninstalls");
    assert!(fs::symlink_metadata(home.join(OPENCODE_ALPHA)).is_err());
    assert!(!home.join(".agents/skills/alpha").exists());

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(
        fs::read_link(home.join(OPENCODE_ALPHA)).unwrap(),
        held,
        "the link holds exactly what it held"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn after_fix_duplicates_an_uninstall_no_longer_names_opencodes_link_and_both_undo_in_turn() {
    let home = library_skill_opencode_links_to();
    let iskillo = open(&home);
    let before = snapshot(&home, iskillo.data_dir());
    let found = seen_twice(&iskillo).expect("seen twice");
    let fixed = iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans the fix"))
        .expect("fixes");
    assert!(fs::symlink_metadata(home.join(OPENCODE_ALPHA)).is_err());

    let plan = iskillo.plan_uninstall("alpha").expect("plans");

    let opencode_links: Vec<_> = plan
        .harnesses
        .iter()
        .filter(|h| h.harness == Harness::OpenCode)
        .flat_map(|h| h.links.clone())
        .collect();
    assert_eq!(opencode_links, [], "the fix removed it");
    let uninstalled = iskillo.uninstall(&plan).expect("uninstalls");

    iskillo.undo(uninstalled.id).expect("undoes the uninstall");
    iskillo.undo(fixed.id).expect("undoes the fix");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn undoing_the_fix_after_an_uninstall_makes_opencodes_link_again_exactly() {
    // The fix removed OpenCode's link to alpha, then alpha was uninstalled.
    // Undoing the fix makes the link again holding exactly what it held
    // (leading nowhere until the uninstall is undone too), and touches
    // nothing else.
    let home = library_skill_opencode_links_to();
    let iskillo = open(&home);
    let before = snapshot(&home, iskillo.data_dir());
    let held = held(&home);
    let found = seen_twice(&iskillo).expect("seen twice");
    let fixed = iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans the fix"))
        .expect("fixes");
    let uninstalled = iskillo
        .uninstall(&iskillo.plan_uninstall("alpha").expect("plans"))
        .expect("uninstalls");

    iskillo.undo(fixed.id).expect("undoes the fix");

    assert_eq!(fs::read_link(home.join(OPENCODE_ALPHA)).unwrap(), held);
    assert!(!home.join(".agents/skills/alpha").exists());
    iskillo.undo(uninstalled.id).expect("undoes the uninstall");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn a_skill_the_fix_linked_in_from_claude_codes_folder_isnt_uninstalled() {
    let home = library_skill_opencode_links_to();
    let iskillo = open(&home);
    let found = seen_twice(&iskillo).expect("seen twice");
    iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans the fix"))
        .expect("fixes");
    assert!(is_link(&home.join(".config/opencode/skills/solo")));

    let refused = iskillo.plan_uninstall("solo");

    assert!(
        matches!(refused, Err(UninstallError::NotInLibrary { .. })),
        "{refused:?}"
    );
}

// --- Check my setup on the merged fixtures ------------------------------------

#[test]
fn the_machine_still_offers_fix_duplicates_and_its_undo_puts_everything_back() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let before = snapshot(&home, iskillo.data_dir());

    let found = seen_twice(&iskillo).expect("seen twice");
    let fix = found.fix.as_ref().expect("a fix");
    assert_eq!(fix.label, "Fix duplicates");
    let entry = iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans"))
        .expect("fixes");
    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn with_bundles_installed_fix_duplicates_leaves_every_bundle_card_with_its_skills() {
    let home = fixture::with_bundles();
    let iskillo = open(&home);
    let before = snapshot(&home, iskillo.data_dir());
    let cards = |iskillo: &Iskillo| {
        iskillo
            .bundles(Scope::Global)
            .bundles
            .iter()
            .map(|b| {
                let skills: Vec<String> = b
                    .parts
                    .iter()
                    .filter_map(|part| match part {
                        iskillo_core::bundles::BundlePart::Skill { item } => {
                            Some(item.name.clone())
                        }
                        _ => None,
                    })
                    .collect();
                (b.id.clone(), skills)
            })
            .collect::<Vec<_>>()
    };
    let cards_before = cards(&iskillo);

    let found = seen_twice(&iskillo).expect("seen twice");
    assert!(found.fix.is_some());
    let entry = iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans"))
        .expect("fixes");

    assert_eq!(cards(&iskillo), cards_before);
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}
