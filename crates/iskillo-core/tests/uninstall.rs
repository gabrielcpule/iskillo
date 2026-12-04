//! Uninstall with impact preview (#33): a Library Skill goes from the Library
//! (its folder, moved aside into iskillo's data folder, and its lock record),
//! from the links to it in each AI tool's own Skills folder, and from every
//! AI tool's settings that are only about it. One Activity entry, whose Undo
//! puts everything back exactly. Skills another installer (Orchestra) or a
//! Plugin owns are refused, naming who to uninstall them with.

use iskillo_core::{
    Change, Environment, Harness, Installer, Iskillo, KeptReason, Scope, Sharing, UninstallError,
    UninstallPlan,
};
use iskillo_testkit::{FakeHome, LinkTarget, is_link, names};
use std::fs;
use std::path::{Path, PathBuf};

const LEGACY: &str = "legacy-deploy";
const LEGACY_ID: &str = "npx-skills:jordan-example/deploy-skills/legacy-deploy";

fn machine() -> (FakeHome, Iskillo) {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .orchestra()
        .projects()
        .build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    (home, iskillo)
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_default()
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

fn uninstall(iskillo: &Iskillo, item: &str) -> UninstallPlan {
    let plan = iskillo.plan_uninstall(item).expect("plans the uninstall");
    iskillo.uninstall(&plan).expect("uninstalls");
    plan
}

fn in_inventory(iskillo: &Iskillo, name: &str) -> bool {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .any(|item| item.name == name)
}

// --- What it removes ---------------------------------------------------------

#[test]
fn uninstalling_removes_the_library_folder_its_lock_record_its_link_and_its_settings() {
    let (home, iskillo) = machine();

    uninstall(&iskillo, LEGACY_ID);

    assert!(!home.join(".agents/skills/legacy-deploy").exists());
    let link = home.join(".claude/skills/legacy-deploy");
    assert!(
        fs::symlink_metadata(&link).is_err(),
        "Claude Code's link is gone"
    );
    let lock = read(&home, ".agents/.skill-lock.json");
    assert!(!lock.contains("legacy-deploy"), "{lock}");
    assert!(lock.contains("\"release-notes\": {"), "other records stay");
    assert!(lock.contains("\"lastSelectedAgents\""), "other fields stay");
    assert!(!read(&home, ".claude/settings.json").contains("legacy-deploy"));
    assert!(read(&home, ".claude/settings.json").contains("\"chart-maker\": \"off\""));
    assert!(!read(&home, ".codex/config.toml").contains("legacy-deploy"));
    assert!(read(&home, ".codex/config.toml").contains("[marketplaces.acme-tools]"));
    assert!(!read(&home, ".config/opencode/opencode.jsonc").contains("legacy-deploy"));
    assert!(!in_inventory(&iskillo, LEGACY));
    assert!(in_inventory(&iskillo, "release-notes"));
}

#[test]
fn an_uninstall_is_one_activity_entry() {
    let (_home, iskillo) = machine();

    uninstall(&iskillo, LEGACY_ID);

    let activity = iskillo.activity().expect("reads Activity");
    assert_eq!(activity.len(), 1);
    assert!(
        activity[0].summary.contains(LEGACY),
        "{}",
        activity[0].summary
    );
    assert!(!activity[0].unfinished);
}

#[test]
fn a_skill_can_be_named_by_its_name_too() {
    let (home, iskillo) = machine();

    uninstall(&iskillo, LEGACY);

    assert!(!home.join(".agents/skills/legacy-deploy").exists());
}

#[test]
fn the_library_folder_is_kept_in_the_data_folder_until_the_uninstall_is_undone() {
    let (home, iskillo) = machine();
    let skill_md = read(&home, ".agents/skills/release-notes/SKILL.md");

    uninstall(&iskillo, "release-notes");

    let kept: Vec<PathBuf> = walk_files(iskillo.data_dir())
        .into_iter()
        .filter(|path| path.ends_with("templates/notes.md"))
        .collect();
    assert_eq!(kept.len(), 1, "the folder is moved aside, not deleted");
    let folder = kept[0].parent().unwrap().parent().unwrap();
    assert_eq!(
        fs::read_to_string(folder.join("SKILL.md")).unwrap(),
        skill_md
    );
}

fn walk_files(at: &Path) -> Vec<PathBuf> {
    let mut out = Vec::new();
    if let Ok(entries) = fs::read_dir(at) {
        for entry in entries.map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() && !is_link(&path) {
                out.extend(walk_files(&path));
            } else {
                out.push(path);
            }
        }
    }
    out
}

// --- The preview ---------------------------------------------------------------

#[test]
fn the_preview_names_every_ai_tool_and_every_file_and_writes_nothing() {
    let (home, iskillo) = machine();
    let before = snapshot(&home, iskillo.data_dir());

    let plan = iskillo.plan_uninstall(LEGACY_ID).expect("plans");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert_eq!(plan.skill, LEGACY);
    let tools: Vec<Harness> = plan.harnesses.iter().map(|h| h.harness).collect();
    assert_eq!(
        tools,
        [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode]
    );
    let claude = &plan.harnesses[0];
    assert!(!claude.reads_library);
    assert_eq!(claude.links.len(), 1);
    assert!(plan.harnesses[1].reads_library);
    let shown: Vec<&str> = plan
        .plan
        .steps
        .iter()
        .map(|step| step.file.shown.as_str())
        .collect();
    let sep = std::path::MAIN_SEPARATOR;
    for expected in [
        format!("~{sep}.agents{sep}skills{sep}legacy-deploy"),
        format!("~{sep}.agents{sep}.skill-lock.json"),
        format!("~{sep}.claude{sep}skills{sep}legacy-deploy"),
        format!("~{sep}.claude{sep}settings.json"),
        format!("~{sep}.codex{sep}config.toml"),
        format!("~{sep}.config{sep}opencode{sep}opencode.jsonc"),
    ] {
        assert!(
            shown.contains(&expected.as_str()),
            "{expected} in {shown:?}"
        );
    }
    let library = &plan.plan.steps[0];
    assert_eq!(library.harness, None);
    assert!(matches!(library.change, Change::Uninstall { .. }));
    // Every file written has a step, and every folder or link too.
    for write in &plan.plan.files {
        assert!(
            shown.contains(&write.file.shown.as_str()),
            "{}",
            write.file.shown
        );
    }
    for folder in &plan.plan.folders {
        assert!(
            shown.contains(&folder.at().shown.as_str()),
            "{}",
            folder.at().shown
        );
    }
}

#[test]
fn a_projects_just_me_setting_is_cleared_and_its_shared_one_is_kept_and_named() {
    let (home, iskillo) = machine();
    // Shared via git in acme-web: "sql-formatter": "on".
    let shared = read(&home, "code/acme-web/.claude/settings.json");

    let plan = uninstall(&iskillo, "sql-formatter");

    assert_eq!(read(&home, "code/acme-web/.claude/settings.json"), shared);
    let kept = plan
        .kept
        .iter()
        .find(|kept| kept.file.path.ends_with("settings.json"))
        .expect("the shared setting is named");
    assert_eq!(kept.harness, Harness::ClaudeCode);
    assert_eq!(kept.reason, KeptReason::SharedViaGit);
    assert_eq!(kept.project.as_deref(), Some("acme-web"));

    // Just me in acme-web: "release-notes": "off".
    let plan = uninstall(&iskillo, "release-notes");

    assert!(!read(&home, "code/acme-web/.claude/settings.local.json").contains("release-notes"));
    let step = plan
        .plan
        .steps
        .iter()
        .find(|step| step.file.path.ends_with("settings.local.json"))
        .expect("a step for the Just-me file");
    assert_eq!(step.sharing, Some(Sharing::JustMe));
    assert_eq!(
        step.project.as_ref().map(|p| p.path.clone()),
        Some(dunce::canonicalize(home.join(names::ACME_WEB)).unwrap())
    );
}

#[test]
fn a_projects_link_to_the_skill_is_left_and_named_as_what_stops_working() {
    let (home, iskillo) = machine();
    let link = home.link_dir(
        "code/acme-web/.claude/skills/legacy-deploy",
        LinkTarget::InHome(".agents/skills/legacy-deploy"),
    );

    let plan = uninstall(&iskillo, LEGACY_ID);

    let broken = plan
        .broken_links
        .iter()
        .find(|broken| broken.link.path == link)
        .expect("the Project's link is named");
    assert_eq!(broken.project.as_deref(), Some("acme-web"));
    assert!(is_link(&link), "a Project's own files are left alone");
}

#[test]
fn a_setting_another_skill_shares_is_kept_and_named() {
    let (home, iskillo) = machine();
    // acme-web's own Skill, which Claude Code knows by the same key, is off
    // through the global "legacy-deploy": "off".
    home.write(
        "code/acme-web/.claude/skills/legacy-deploy/SKILL.md",
        "---\nname: legacy-deploy\ndescription: Deploy acme-web the old way.\n---\n",
    );
    let settings = read(&home, ".claude/settings.json");

    let plan = uninstall(&iskillo, LEGACY_ID);

    assert_eq!(read(&home, ".claude/settings.json"), settings);
    let kept = plan
        .kept
        .iter()
        .find(|kept| kept.harness == Harness::ClaudeCode)
        .expect("the shared key is named");
    assert!(
        matches!(&kept.reason, KeptReason::OtherSkillsUseIt { skills } if skills.contains(&LEGACY.to_owned())),
        "{:?}",
        kept.reason
    );
    assert!(!home.join(".agents/skills/legacy-deploy").exists());
}

#[test]
fn a_link_to_it_inside_the_library_goes_too_and_comes_back_with_undo() {
    let (home, iskillo) = machine();
    home.link_dir(
        ".agents/skills/deploy-alias",
        LinkTarget::Relative("legacy-deploy"),
    );
    let alias = home.join(".agents/skills/deploy-alias");
    // As written: the relative path on Unix; on Windows, where links are
    // junctions, the absolute folder the testkit resolved it to.
    let held = fs::read_link(&alias).expect("the alias is a link");
    #[cfg(not(windows))]
    assert_eq!(held, PathBuf::from("legacy-deploy"));
    #[cfg(windows)]
    assert!(
        held.is_absolute() && held.ends_with(".agents/skills/legacy-deploy"),
        "{held:?}"
    );
    let before = snapshot(&home, iskillo.data_dir());

    let plan = uninstall(&iskillo, LEGACY_ID);

    assert!(!is_link(&alias));
    let step = plan
        .plan
        .steps
        .iter()
        .find(|step| step.file.path.ends_with("deploy-alias"))
        .expect("a step for the link");
    assert!(
        matches!(step.change, Change::Unlink { .. }),
        "{:?}",
        step.change
    );
    assert_eq!(step.harness, None, "it's the Library's own link");
    let id = iskillo.activity().expect("reads Activity")[0].id;
    iskillo.undo(id).expect("undoes");
    assert_eq!(
        fs::read_link(&alias).unwrap(),
        held,
        "the link holds exactly what it held"
    );
    let after = snapshot(&home, iskillo.data_dir());
    let links = |snap: &[(PathBuf, String)]| {
        snap.iter()
            .filter(|(_, what)| what.starts_with("link to"))
            .cloned()
            .collect::<Vec<_>>()
    };
    assert_eq!(links(&after), links(&before));
}

#[test]
fn a_name_two_library_skills_share_is_refused_as_ambiguous() {
    let (home, iskillo) = machine();
    home.write(
        ".agents/skills/deploy-copy/SKILL.md",
        "---\nname: legacy-deploy\ndescription: A copy.\n---\n",
    );
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.plan_uninstall(LEGACY);

    match refused {
        Err(UninstallError::Ambiguous { item, ids }) => {
            assert_eq!(item, LEGACY);
            assert_eq!(ids.len(), 2, "{ids:?}");
            assert!(ids.iter().any(|id| id == LEGACY_ID), "{ids:?}");
        }
        other => panic!("{other:?}"),
    }
    assert!(
        iskillo.plan_uninstall(LEGACY_ID).is_ok(),
        "its id still names it"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

// --- Undo ------------------------------------------------------------------------

#[test]
fn undo_puts_every_file_folder_and_link_back_exactly() {
    for skill in [LEGACY_ID, "release-notes", "sql-formatter"] {
        let (home, iskillo) = machine();
        let before = snapshot(&home, iskillo.data_dir());
        uninstall(&iskillo, skill);
        assert_ne!(snapshot(&home, iskillo.data_dir()), before);

        let id = iskillo.activity().expect("reads Activity")[0].id;
        iskillo.undo(id).expect("undoes");

        let after = snapshot(&home, iskillo.data_dir());
        for (was, now) in before.iter().zip(&after) {
            // Putting a Just-me value back keeps it out of git, as every
            // Undo does (the fixture's Just-me file wasn't).
            if was.0.ends_with(".git/info/exclude") {
                let kept_out = format!("{}/.claude/settings.local.json\n", was.1);
                assert!(now.1 == was.1 || now.1 == kept_out, "{skill}: {}", now.1);
                continue;
            }
            assert_eq!(was, now, "{skill}");
        }
        assert_eq!(after.len(), before.len(), "{skill}");
        assert!(in_inventory(&iskillo, skill.rsplit('/').next().unwrap()));
        assert!(
            !walk_files(iskillo.data_dir())
                .iter()
                .any(|path| path.ends_with("SKILL.md")),
            "nothing of it is left in the data folder"
        );
    }
}

#[cfg(unix)]
#[test]
fn undo_keeps_the_folders_file_modes() {
    use std::os::unix::fs::PermissionsExt;
    let (home, iskillo) = machine();
    let script = home.write(".agents/skills/legacy-deploy/run.sh", "echo hi\n");
    fs::set_permissions(&script, fs::Permissions::from_mode(0o750)).unwrap();

    uninstall(&iskillo, LEGACY_ID);
    let id = iskillo.activity().expect("reads Activity")[0].id;
    iskillo.undo(id).expect("undoes");

    let mode = fs::metadata(&script).unwrap().permissions().mode() & 0o777;
    assert_eq!(mode, 0o750);
}

#[test]
fn undo_is_refused_while_something_else_is_where_the_folder_was() {
    let (home, iskillo) = machine();
    uninstall(&iskillo, LEGACY_ID);
    home.write(
        ".agents/skills/legacy-deploy/SKILL.md",
        "---\nname: legacy-deploy\n---\n",
    );

    let id = iskillo.activity().expect("reads Activity")[0].id;
    let undone = iskillo.undo(id);

    assert!(undone.is_err(), "{undone:?}");
    assert_eq!(
        read(&home, ".agents/skills/legacy-deploy/SKILL.md"),
        "---\nname: legacy-deploy\n---\n"
    );
}

// --- Refusals --------------------------------------------------------------------

#[test]
fn a_skill_orchestra_installed_is_uninstalled_with_orchestra() {
    let (home, iskillo) = machine();
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.plan_uninstall("chart-maker");

    match &refused {
        Err(UninstallError::InstalledBy { installer, .. }) => {
            assert_eq!(*installer, Installer::Orchestra)
        }
        other => panic!("refused as installed by Orchestra: {other:?}"),
    }
    let words = refused.unwrap_err().to_string();
    assert!(words.contains("Uninstall it with Orchestra"), "{words}");
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn a_plugins_skill_is_uninstalled_with_its_plugin() {
    let (_home, iskillo) = machine();

    let refused = iskillo.plan_uninstall("write-commit");

    match &refused {
        Err(UninstallError::ComesWithPlugin { plugin, .. }) => assert_eq!(plugin, "commit-helper"),
        other => panic!("refused as a Plugin's: {other:?}"),
    }
}

#[test]
fn a_skill_that_is_not_in_the_library_is_refused() {
    let (_home, iskillo) = machine();

    let refused = iskillo.plan_uninstall("meeting-notes");

    assert!(
        matches!(refused, Err(UninstallError::NotInLibrary { .. })),
        "{refused:?}"
    );
}

#[test]
fn an_unknown_skill_is_refused() {
    let (_home, iskillo) = machine();

    let refused = iskillo.plan_uninstall("no-such-skill");

    assert!(
        matches!(refused, Err(UninstallError::NotFound(_))),
        "{refused:?}"
    );
}

#[test]
fn a_folder_changed_since_the_preview_is_refused_and_nothing_changes() {
    let (home, iskillo) = machine();
    let plan = iskillo.plan_uninstall(LEGACY_ID).expect("plans");
    home.write(".agents/skills/legacy-deploy/extra.md", "added after\n");
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.uninstall(&plan);

    assert!(
        matches!(refused, Err(UninstallError::ChangedSincePlanned { .. })),
        "{refused:?}"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(iskillo.activity().expect("reads Activity").is_empty());
}

#[test]
fn a_settings_file_changed_since_the_preview_is_refused() {
    let (home, iskillo) = machine();
    let plan = iskillo.plan_uninstall(LEGACY_ID).expect("plans");
    home.write(".claude/settings.json", "{ \"skillOverrides\": {} }\n");

    let refused = iskillo.uninstall(&plan);

    assert!(
        matches!(refused, Err(UninstallError::ChangedSincePlanned { .. })),
        "{refused:?}"
    );
    assert!(home.join(".agents/skills/legacy-deploy").exists());
}
