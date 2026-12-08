//! Make available in Codex (#37): an Orchestra Skill, which Codex can't see,
//! is linked from Orchestra's folder (no move, no copy) into Codex's own
//! Skills folder, which `npx skills` doesn't track, turned off there, and
//! recorded in iskillo's data folder. One Activity entry, whose Undo puts
//! everything back exactly. When Orchestra uninstalls it, Check my setup
//! offers to remove the link iskillo made, and only that one.

use iskillo_core::inventory::State;
use iskillo_core::{
    CantMakeAvailable, Change, Environment, FolderWrite, Harness, Iskillo, MADE_AVAILABLE_FILE,
    MakeAvailableError, Scope, SetupFindingKind,
};
use iskillo_testkit::{FakeHome, LinkTarget, is_link};
use std::fs;
use std::path::{Path, PathBuf};

const CHART: &str = "orchestra/chart-maker";
const CSV: &str = "orchestra/csv-wrangler";
const FLAKY: &str = "orchestra/flaky-test-hunter";
const CHART_STORE: &str = ".orchestra/skills/01-data-tools/chart-maker";

fn machine() -> (FakeHome, Iskillo) {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .orchestra()
        .build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    (home, iskillo)
}

fn ids(items: &[&str]) -> Vec<String> {
    items.iter().map(|s| (*s).to_owned()).collect()
}

fn make_available(iskillo: &Iskillo, items: &[&str]) -> iskillo_core::ActivityEntry {
    let plan = iskillo
        .plan_make_available(&ids(items))
        .expect("plans making it available");
    iskillo.make_available(&plan).expect("makes it available")
}

fn real(path: &Path) -> PathBuf {
    dunce::canonicalize(path).expect("exists")
}

fn codex_state(iskillo: &Iskillo, id: &str) -> Option<State> {
    let inventory = iskillo.inventory(Scope::Global);
    let item = inventory.all_skills().find(|item| item.id == id)?;
    item.entry(Harness::Codex).map(|entry| entry.state)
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

/// What Orchestra's uninstall leaves: its folder and its links gone.
fn orchestra_uninstalls_chart_maker(home: &FakeHome) {
    fs::remove_dir_all(home.join(CHART_STORE)).unwrap();
    for folder in [".claude/skills", ".config/opencode/skills"] {
        let link = home.join(&format!("{folder}/chart-maker"));
        fs::remove_file(&link)
            .or_else(|_| fs::remove_dir(&link))
            .unwrap();
    }
}

// --- What it does ------------------------------------------------------------

#[test]
fn codex_cant_see_an_orchestra_skill_until_it_is_made_available() {
    let (_home, iskillo) = machine();

    assert_eq!(codex_state(&iskillo, CHART), None);
}

#[test]
fn it_links_the_skill_from_orchestras_folder_into_codexs_own_folder() {
    let (home, iskillo) = machine();

    make_available(&iskillo, &[CHART]);

    let link = home.join(".codex/skills/chart-maker");
    assert!(is_link(&link), "a link, not a copy");
    assert_eq!(real(&link), real(&home.join(CHART_STORE)));
    // Orchestra's folder stays where it was, a real folder, untouched.
    let store = home.join(CHART_STORE);
    assert!(!is_link(&store) && store.join("SKILL.md").is_file());
    assert!(store.join("references/notes.md").is_file());
}

#[test]
fn nothing_goes_into_the_library_npx_skills_tracks() {
    let (home, iskillo) = machine();
    let library_before: Vec<_> = fs::read_dir(home.join(".agents/skills"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    let lock_before = fs::read(home.join(".agents/.skill-lock.json")).unwrap();

    make_available(&iskillo, &[CHART]);

    let library_after: Vec<_> = fs::read_dir(home.join(".agents/skills"))
        .unwrap()
        .map(|e| e.unwrap().file_name())
        .collect();
    assert_eq!(library_after, library_before);
    assert_eq!(
        fs::read(home.join(".agents/.skill-lock.json")).unwrap(),
        lock_before
    );
}

#[test]
fn a_skill_made_available_starts_off_in_codex() {
    let (home, iskillo) = machine();
    let others = |iskillo: &Iskillo| {
        let inventory = iskillo.inventory(Scope::Global);
        let item = inventory.all_skills().find(|i| i.id == CHART).unwrap();
        [Harness::ClaudeCode, Harness::OpenCode].map(|h| item.entry(h).unwrap().state)
    };
    let others_before = others(&iskillo);

    make_available(&iskillo, &[CHART]);

    assert_eq!(codex_state(&iskillo, CHART), Some(State::Off));
    let config = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(config.contains("chart-maker"), "{config}");
    // Claude Code and OpenCode are as they were.
    assert_eq!(others(&iskillo), others_before);
}

#[test]
fn it_is_one_activity_entry_logged_with_its_files_and_link() {
    let (home, iskillo) = machine();

    let entry = make_available(&iskillo, &[CHART]);

    let activity = iskillo.activity().expect("reads Activity");
    assert_eq!(activity.len(), 1);
    assert_eq!(activity[0].id, entry.id);
    assert!(
        entry
            .steps
            .iter()
            .all(|s| s.harness == Some(Harness::Codex))
    );
    assert!(entry.steps.iter().any(|s| s.change
        == Change::Link {
            item: "chart-maker".to_owned()
        }));
    assert!(entry.steps.iter().any(|s| s.change
        == Change::TurnOff {
            item: "chart-maker".to_owned()
        }));
    let files: Vec<&Path> = entry.files.iter().map(|f| f.file.path.as_path()).collect();
    assert!(files.contains(&home.join(".codex/config.toml").as_path()));
    assert!(files.contains(&iskillo.data_dir().join(MADE_AVAILABLE_FILE).as_path()));
    assert!(entry.folders.iter().any(|f| matches!(
        f,
        FolderWrite::AddLink { at, .. } if at.path == home.join(".codex/skills/chart-maker")
    )));
}

#[test]
fn the_link_is_recorded_in_iskillos_data_folder() {
    let (home, iskillo) = machine();

    make_available(&iskillo, &[CHART]);

    let made = iskillo.made_available();
    assert_eq!(made.len(), 1);
    assert_eq!(made[0].harness, Harness::Codex);
    assert_eq!(made[0].skill, "chart-maker");
    assert_eq!(made[0].link.path, home.join(".codex/skills/chart-maker"));
    assert_eq!(real(&made[0].target), real(&home.join(CHART_STORE)));
}

#[test]
fn undo_puts_every_file_and_link_back_exactly_and_drops_the_record() {
    let (home, iskillo) = machine();
    let before = snapshot(&home, iskillo.data_dir());

    let entry = make_available(&iskillo, &[CHART]);
    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(iskillo.made_available().is_empty());
    assert_eq!(codex_state(&iskillo, CHART), None);
}

#[test]
fn a_group_is_made_available_in_one_change_with_one_undo() {
    let (home, iskillo) = machine();
    let before = snapshot(&home, iskillo.data_dir());

    let entry = make_available(&iskillo, &[CHART, CSV, FLAKY]);

    assert_eq!(iskillo.activity().unwrap().len(), 1);
    for id in [CHART, CSV, FLAKY] {
        assert_eq!(codex_state(&iskillo, id), Some(State::Off), "{id}");
    }
    assert_eq!(iskillo.made_available().len(), 3);
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(iskillo.made_available().is_empty());
}

#[test]
fn codex_without_its_own_skills_folder_gets_one_and_undo_takes_it_away() {
    let (home, iskillo) = machine();
    fs::remove_dir_all(home.join(".codex/skills")).unwrap();
    let before = snapshot(&home, iskillo.data_dir());

    let entry = make_available(&iskillo, &[CHART]);

    assert!(is_link(&home.join(".codex/skills/chart-maker")));
    assert!(matches!(entry.folders[0], FolderWrite::MakeFolder { .. }));
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn it_can_be_turned_on_in_codex_afterwards() {
    let (_home, iskillo) = machine();
    make_available(&iskillo, &[CHART]);

    let plan = iskillo
        .plan_turn(CHART, Harness::Codex, Scope::Global, true)
        .expect("plans turning it on");
    iskillo.apply(&plan).expect("turns it on");

    assert_eq!(codex_state(&iskillo, CHART), Some(State::On));
}

// --- What it refuses ---------------------------------------------------------

#[test]
fn the_preview_writes_nothing() {
    let (home, iskillo) = machine();
    let before = snapshot(&home, iskillo.data_dir());

    let plan = iskillo.plan_make_available(&ids(&[CHART])).unwrap();

    assert_eq!(plan.skills.len(), 1);
    assert_eq!(plan.skills[0].name, "chart-maker");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn a_library_skill_is_already_in_codex() {
    let (_home, iskillo) = machine();

    let refused = iskillo.plan_make_available(&ids(&["release-notes"]));

    assert!(
        matches!(
            refused,
            Err(MakeAvailableError::Skill(
                CantMakeAvailable::AlreadyInCodex { .. }
            ))
        ),
        "{refused:?}"
    );
}

#[test]
fn a_folder_of_the_users_own_is_not_another_installers() {
    let (_home, iskillo) = machine();

    let refused = iskillo.plan_make_available(&ids(&["folder/meeting-notes"]));

    assert!(
        matches!(
            refused,
            Err(MakeAvailableError::Skill(
                CantMakeAvailable::NotAnotherInstallers { .. }
            ))
        ),
        "{refused:?}"
    );
}

#[test]
fn something_in_the_way_is_refused_and_nothing_changes() {
    let (home, iskillo) = machine();
    home.write(".codex/skills/chart-maker/notes.txt", "mine\n");
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.plan_make_available(&ids(&[CHART]));

    assert!(
        matches!(
            refused,
            Err(MakeAvailableError::Skill(
                CantMakeAvailable::InTheWay { .. }
            ))
        ),
        "{refused:?}"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn in_a_group_a_skill_in_the_way_is_skipped_and_the_others_are_made_available() {
    let (home, iskillo) = machine();
    home.write(".codex/skills/chart-maker/notes.txt", "mine\n");

    let plan = iskillo
        .plan_make_available(&ids(&[CHART, CSV, FLAKY]))
        .expect("plans the others");

    assert_eq!(plan.skills.len(), 2);
    assert_eq!(plan.skipped.len(), 1);
    assert_eq!(plan.skipped[0].item_id, CHART);
    iskillo.make_available(&plan).expect("makes them available");
    assert_eq!(codex_state(&iskillo, CSV), Some(State::Off));
    assert_eq!(
        fs::read_to_string(home.join(".codex/skills/chart-maker/notes.txt")).unwrap(),
        "mine\n"
    );
}

#[test]
fn codexs_skills_folder_linked_to_the_library_is_refused() {
    let (home, iskillo) = machine();
    fs::remove_dir_all(home.join(".codex/skills")).unwrap();
    home.link_dir(".codex/skills", LinkTarget::InHome(".agents/skills"));

    let refused = iskillo.plan_make_available(&ids(&[CHART]));

    assert!(
        matches!(
            refused,
            Err(MakeAvailableError::CodexFolderIsTheLibrary { .. })
        ),
        "{refused:?}"
    );
}

#[test]
fn something_put_in_its_place_after_the_preview_is_refused() {
    let (home, iskillo) = machine();
    let plan = iskillo.plan_make_available(&ids(&[CHART])).unwrap();
    home.write(".codex/skills/chart-maker/SKILL.md", "---\nname: x\n---\n");

    let refused = iskillo.make_available(&plan);

    assert!(
        matches!(
            refused,
            Err(MakeAvailableError::Skill(
                CantMakeAvailable::InTheWay { .. }
            ))
        ),
        "{refused:?}"
    );
    assert!(!is_link(&home.join(".codex/skills/chart-maker")));
    assert!(iskillo.made_available().is_empty());
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn a_group_that_would_now_be_made_available_differently_is_refused_in_plain_words() {
    let (home, iskillo) = machine();
    let plan = iskillo.plan_make_available(&ids(&[CHART, CSV])).unwrap();
    home.write(".codex/skills/chart-maker/SKILL.md", "---\nname: x\n---\n");

    let refused = iskillo.make_available(&plan);

    assert_eq!(refused, Err(MakeAvailableError::SetupChangedSincePlanned));
    let said = MakeAvailableError::SetupChangedSincePlanned.to_string();
    assert!(!said.contains(&plan.plan.summary), "{said}");
    assert!(said.contains("changed after this was shown"), "{said}");
    assert!(!is_link(&home.join(".codex/skills/csv-wrangler")));
    assert!(iskillo.made_available().is_empty());
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn without_codex_there_is_nothing_to_make_available_in() {
    let home = FakeHome::builder().claude_code().orchestra().build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).unwrap();

    let refused = iskillo.plan_make_available(&ids(&[CHART]));

    assert_eq!(refused.unwrap_err(), MakeAvailableError::CodexNotOnMachine);
}

// --- When the owner uninstalls it ----------------------------------------------

fn dangling_finding(iskillo: &Iskillo, link: &str) -> iskillo_core::SetupFinding {
    iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| matches!(&f.kind, SetupFindingKind::DanglingLink { link: at, .. } if at.path.ends_with(link)))
        .expect("the broken link finding")
}

#[test]
fn when_orchestra_uninstalls_it_check_my_setup_offers_to_remove_the_link_iskillo_made() {
    let (home, iskillo) = machine();
    make_available(&iskillo, &[CHART]);
    orchestra_uninstalls_chart_maker(&home);

    let finding = dangling_finding(&iskillo, "chart-maker");

    assert!(finding.fix.is_some(), "{finding:?}");
    assert!(matches!(
        &finding.kind,
        SetupFindingKind::DanglingLink { made_available: Some(skill), .. } if skill == "chart-maker"
    ));
    let plan = iskillo.plan_setup_fix(&finding.id).expect("plans the fix");
    iskillo.apply(&plan).expect("fixes it");

    let link = home.join(".codex/skills/chart-maker");
    assert!(!link.exists() && !is_link(&link), "no dangling link left");
    assert!(iskillo.made_available().is_empty());
    let config = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    assert!(!config.contains("chart-maker"), "Codex's setting goes too");
    assert!(
        !iskillo
            .check_my_setup()
            .findings
            .iter()
            .any(|f| f.id == finding.id)
    );
}

#[test]
fn the_fix_is_undone_like_any_change() {
    let (home, iskillo) = machine();
    make_available(&iskillo, &[CHART]);
    orchestra_uninstalls_chart_maker(&home);
    let before = snapshot(&home, iskillo.data_dir());
    let made_before = iskillo.made_available();
    let finding = dangling_finding(&iskillo, "chart-maker");

    let entry = iskillo
        .apply(&iskillo.plan_setup_fix(&finding.id).unwrap())
        .unwrap();
    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert_eq!(iskillo.made_available(), made_before);
}

#[test]
fn a_broken_link_iskillo_didnt_make_gets_no_fix() {
    let (home, iskillo) = machine();
    home.link_dir(
        ".codex/skills/gone",
        LinkTarget::InHome(".orchestra/skills/99-gone/gone"),
    );

    let finding = dangling_finding(&iskillo, "gone");

    assert!(finding.fix.is_none());
    assert!(iskillo.plan_setup_fix(&finding.id).is_err());
}

#[test]
fn a_recorded_link_someone_pointed_elsewhere_gets_no_fix() {
    let (home, iskillo) = machine();
    make_available(&iskillo, &[CHART]);
    orchestra_uninstalls_chart_maker(&home);
    let link = home.join(".codex/skills/chart-maker");
    fs::remove_file(&link)
        .or_else(|_| fs::remove_dir(&link))
        .unwrap();
    home.link_dir(
        ".codex/skills/chart-maker",
        LinkTarget::InHome(".orchestra/skills/elsewhere/chart-maker"),
    );

    let finding = dangling_finding(&iskillo, "chart-maker");

    assert!(finding.fix.is_none());
    assert!(iskillo.plan_setup_fix(&finding.id).is_err());
}

#[test]
fn iskillos_own_uninstall_drops_the_record_of_a_link_it_removes_in_the_same_change() {
    // Make available only links Skills Codex can't see, never a Library
    // one, so this record is written by hand: a link in Codex's folder to a
    // Library Skill, recorded as made available, which Uninstall removes.
    let (home, iskillo) = machine();
    home.link_dir(
        ".codex/skills/legacy-deploy",
        LinkTarget::InHome(".agents/skills/legacy-deploy"),
    );
    let link = home.join(".codex/skills/legacy-deploy");
    let target = fs::read_link(&link).unwrap_or_else(|_| home.join(".agents/skills/legacy-deploy"));
    let record = serde_json::json!({
        "codex": {
            link.to_string_lossy(): {
                "skill": "legacy-deploy",
                "target": target.to_string_lossy(),
                "installer": "orchestra",
            }
        }
    });
    fs::create_dir_all(iskillo.data_dir()).unwrap();
    fs::write(
        iskillo.data_dir().join(MADE_AVAILABLE_FILE),
        serde_json::to_string_pretty(&record).unwrap(),
    )
    .unwrap();
    assert_eq!(iskillo.made_available().len(), 1);

    let plan = iskillo.plan_uninstall("legacy-deploy").expect("plans");
    let entry = iskillo.uninstall(&plan).expect("uninstalls");

    assert!(!is_link(&link));
    assert!(iskillo.made_available().is_empty());
    assert_eq!(iskillo.activity().unwrap().len(), 1);
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(iskillo.made_available().len(), 1);
}

// --- A home reached through a link (/home -> /usr/home, an automount) --------

/// iskillo opened on a link to `home`, as on a machine whose home folder is
/// reached through one.
#[cfg(unix)]
fn through_a_link(home: &FakeHome) -> (tempfile::TempDir, Iskillo) {
    let outer = tempfile::tempdir().unwrap();
    let linked = outer.path().join("home-link");
    std::os::unix::fs::symlink(home.path(), &linked).unwrap();
    let iskillo = Iskillo::new(Environment::stand_in(&linked)).expect("opens");
    (outer, iskillo)
}

#[cfg(unix)]
#[test]
fn a_home_reached_through_a_link_still_gets_the_fix_and_loses_the_record() {
    let (home, _) = machine();
    let (_outer, iskillo) = through_a_link(&home);
    make_available(&iskillo, &[CHART]);
    orchestra_uninstalls_chart_maker(&home);

    let finding = dangling_finding(&iskillo, "chart-maker");

    assert!(finding.fix.is_some(), "no fix offered: {finding:?}");
    let plan = iskillo.plan_setup_fix(&finding.id).expect("plans the fix");
    iskillo.apply(&plan).expect("fixes it");
    let link = home.join(".codex/skills/chart-maker");
    assert!(!link.exists() && !is_link(&link), "no dangling link left");
    assert!(iskillo.made_available().is_empty(), "no record left");
}

#[cfg(unix)]
#[test]
fn a_home_reached_through_a_link_still_drops_the_record_on_uninstall() {
    let (home, _) = machine();
    let (outer, iskillo) = through_a_link(&home);
    home.link_dir(
        ".codex/skills/legacy-deploy",
        LinkTarget::InHome(".agents/skills/legacy-deploy"),
    );
    // Recorded under the home as iskillo was given it, through the link.
    let link = outer.path().join("home-link/.codex/skills/legacy-deploy");
    let record = serde_json::json!({
        "codex": {
            link.to_string_lossy(): {
                "skill": "legacy-deploy",
                "target": fs::read_link(&link).unwrap().to_string_lossy(),
                "installer": "orchestra",
            }
        }
    });
    fs::create_dir_all(iskillo.data_dir()).unwrap();
    fs::write(
        iskillo.data_dir().join(MADE_AVAILABLE_FILE),
        serde_json::to_string_pretty(&record).unwrap(),
    )
    .unwrap();
    assert_eq!(iskillo.made_available().len(), 1);

    let plan = iskillo.plan_uninstall("legacy-deploy").expect("plans");
    iskillo.uninstall(&plan).expect("uninstalls");

    assert!(iskillo.made_available().is_empty(), "no record left");
}
