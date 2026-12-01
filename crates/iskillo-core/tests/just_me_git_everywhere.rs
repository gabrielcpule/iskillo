//! Every way iskillo writes a Just-me setting goes through the git check
//! (ADR 0006, see `just_me_git.rs` for the check itself): an install in a
//! Project (#30) and a Plugin's switch there (#24) add the same exclude line
//! in the same Plan, refuse a file git tracks, and undo as one.

use iskillo_core::inventory::Scope;
use iskillo_core::plugins::PluginTurnError;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    ActivityEntry, Environment, Harness, HarnessChoice, InstallChoices, InstallError, Iskillo,
    Plan, SafetyCheck, Sharing, WriteError,
};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, is_link};
use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

const PROJECT: &str = "code/team-app";
const LOCAL: &str = ".claude/settings.local.json";
const SHARED: &str = ".claude/settings.json";
const LINE: &str = "/.claude/settings.local.json";
const SKILL: &str = "web-design-guidelines";
const PLUGIN: &str = "commit-helper@acme-tools";

/// Runs `git` in `dir` with only the fake home's config.
fn git(home: &FakeHome, dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
        .args(["-c", "user.name=Sam", "-c", "user.email=sam@example.com"])
        .args(["-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
        .args(args)
        .current_dir(dir)
        .env("HOME", home.path())
        .env("USERPROFILE", home.path())
        .env("XDG_CONFIG_HOME", home.join(".config"))
        .env("GIT_CONFIG_NOSYSTEM", "1")
        // `git status` leaves the index alone, so a snapshot compares bytes.
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env_remove("GIT_CONFIG_GLOBAL")
        .env_remove("GIT_DIR")
        .env_remove("GIT_WORK_TREE")
        .output()
        .expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A fresh repo in the fake home, with one commit.
fn repo(home: &FakeHome) -> PathBuf {
    let dir = home.join(PROJECT);
    fs::create_dir_all(&dir).unwrap();
    git(home, &dir, &["init", "-q"]);
    fs::write(dir.join("README.md"), "# team-app\n").unwrap();
    git(home, &dir, &["add", "README.md"]);
    git(home, &dir, &["commit", "-q", "-m", "first"]);
    dir
}

/// Commits the Project's `settings.local.json`, so it's shared with the team.
fn track_local(home: &FakeHome, dir: &Path) {
    fs::create_dir_all(dir.join(".claude")).unwrap();
    fs::write(dir.join(LOCAL), "{}\n").unwrap();
    git(home, dir, &["add", LOCAL]);
    git(home, dir, &["commit", "-q", "-m", "share settings"]);
}

fn status(home: &FakeHome, dir: &Path) -> String {
    git(
        home,
        dir,
        &["status", "--porcelain", "--untracked-files=all"],
    )
}

fn exclude_of(dir: &Path) -> PathBuf {
    dir.join(".git").join("info").join("exclude")
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

/// Every file and link under the home, with file bytes, leaving out
/// iskillo's own data folder.
fn snapshot(home: &FakeHome, data_dir: &Path) -> Vec<(PathBuf, String)> {
    fn walk(at: &Path, data_dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        let mut paths: Vec<PathBuf> = fs::read_dir(at)
            .unwrap()
            .map(|e| e.unwrap().path())
            .collect();
        paths.sort();
        for path in paths {
            if path == data_dir {
                continue;
            }
            if data_dir.starts_with(&path) {
                walk(&path, data_dir, out);
            } else if is_link(&path) {
                out.push((path, "link".to_owned()));
            } else if path.is_dir() {
                walk(&path, data_dir, out);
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

/// The machine with a checked Skill ready to install.
fn ready_to_install() -> (FakeHome, Iskillo, SafetyCheck) {
    let home = FakeHome::machine();
    let source = FakeRepo::known_clean();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(source.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let check = iskillo.check_source(&source.link()).expect("checks");
    (home, iskillo, check)
}

/// In the Project, turned on, for Claude Code as `sharing`.
fn choices(dir: &Path, sharing: Option<Sharing>) -> InstallChoices {
    InstallChoices {
        project: Some(dir.to_path_buf()),
        harnesses: sharing.map(|sharing| {
            vec![HarnessChoice {
                harness: Harness::ClaudeCode,
                sharing: Some(sharing),
            }]
        }),
        turn_on: true,
        ..InstallChoices::default()
    }
}

fn install(iskillo: &Iskillo, check: &SafetyCheck, choices: &InstallChoices) -> ActivityEntry {
    let plan = iskillo.plan_install(&check.copy, choices).expect("plans");
    iskillo.install(&check.copy, &plan).expect("installs")
}

// --- Install in a Project --------------------------------------------------

#[test]
fn installing_just_for_you_keeps_the_project_setting_out_of_git() {
    let (home, iskillo, check) = ready_to_install();
    let dir = repo(&home);

    let plan = iskillo
        .plan_install(&check.copy, &choices(&dir, None))
        .expect("plans");

    let exclude = plan
        .plan
        .files
        .iter()
        .find(|f| f.file.path == exclude_of(&dir))
        .expect("the plan edits info/exclude");
    assert!(
        exclude
            .after
            .as_deref()
            .is_some_and(|text| text.lines().any(|line| line == LINE)),
        "{exclude:?}"
    );
    // Written before the file it keeps out, and not a step of its own.
    let at = |path: PathBuf| plan.plan.files.iter().position(|f| f.file.path == path);
    assert!(at(exclude_of(&dir)) < at(dir.join(LOCAL)));
    assert!(
        plan.plan
            .steps
            .iter()
            .all(|step| step.file.path != exclude_of(&dir))
    );
    assert_eq!(plan.outcome.shared_settings, 0);

    iskillo.install(&check.copy, &plan).expect("installs");

    assert!(read(&dir.join(LOCAL)).unwrap().contains(SKILL));
    assert_eq!(status(&home, &dir), "", "nothing to commit");
}

#[test]
fn installing_just_for_you_where_git_already_ignores_the_file_adds_no_line() {
    let (home, iskillo, check) = ready_to_install();
    let dir = repo(&home);
    fs::write(exclude_of(&dir), "settings.local.json\n").unwrap();

    install(&iskillo, &check, &choices(&dir, None));

    assert_eq!(
        read(&exclude_of(&dir)).as_deref(),
        Some("settings.local.json\n")
    );
}

#[test]
fn installing_just_for_you_into_a_tracked_file_is_refused_and_shared_via_git_works() {
    let (home, iskillo, check) = ready_to_install();
    let dir = repo(&home);
    track_local(&home, &dir);
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo
        .plan_install(&check.copy, &choices(&dir, None))
        .expect_err("refused");

    assert!(
        matches!(&refused, InstallError::SharedThroughGit { file } if file.ends_with("settings.local.json")),
        "{refused:?}"
    );
    assert_eq!(
        refused.to_string(),
        "This project's settings.local.json is shared through git, so it can't hold a Just-me setting"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);

    // The way out: Shared via git, which leaves the tracked file alone.
    let shared = iskillo
        .plan_install(&check.copy, &choices(&dir, Some(Sharing::SharedViaGit)))
        .expect("Shared via git plans");
    assert_eq!(shared.outcome.shared_settings, 1);
    iskillo.install(&check.copy, &shared).expect("installs");
    assert!(read(&dir.join(SHARED)).unwrap().contains(SKILL));
    assert_eq!(status(&home, &dir), "?? .claude/settings.json\n");
}

#[test]
fn installing_off_in_a_project_with_a_tracked_file_writes_nothing_there_and_isnt_refused() {
    let (home, iskillo, check) = ready_to_install();
    let dir = repo(&home);
    track_local(&home, &dir);
    let off = InstallChoices {
        turn_on: false,
        ..choices(&dir, None)
    };

    install(&iskillo, &check, &off);

    assert_eq!(status(&home, &dir), "");
}

#[test]
fn a_file_committed_after_the_install_was_planned_refuses_it_and_writes_nothing() {
    let (home, iskillo, check) = ready_to_install();
    let dir = repo(&home);
    let plan = iskillo
        .plan_install(&check.copy, &choices(&dir, None))
        .expect("plans");
    track_local(&home, &dir);
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.install(&check.copy, &plan);

    assert!(
        matches!(refused, Err(InstallError::SharedThroughGit { .. })),
        "{refused:?}"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn a_file_tracked_right_before_the_install_is_applied_refuses_it_and_leaves_no_trace() {
    let (home, iskillo, check) = ready_to_install();
    let dir = repo(&home);
    home.write(&format!("{PROJECT}/{LOCAL}"), "{}\n");
    let plan = iskillo
        .plan_install(&check.copy, &choices(&dir, None))
        .expect("plans");
    git(&home, &dir, &["add", "-f", LOCAL]);
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.apply(&plan.plan);

    assert!(
        matches!(refused, Err(WriteError::SharedThroughGit { .. })),
        "{refused:?}"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(iskillo.activity().unwrap().is_empty(), "nothing unfinished");
}

#[test]
fn undoing_a_just_me_install_takes_out_the_exclude_line_and_everything_else_byte_for_byte() {
    let (home, iskillo, check) = ready_to_install();
    let dir = repo(&home);
    // An unfinished last line, to check the bytes come back exactly.
    fs::write(exclude_of(&dir), "# mine\n*.swp").unwrap();
    let before = snapshot(&home, iskillo.data_dir());

    let entry = install(&iskillo, &check, &choices(&dir, None));
    assert!(entry.files.iter().any(|f| f.file.path == exclude_of(&dir)));
    assert_eq!(entry.folders.len(), 2, "the Library folder and the link");

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(!home.join(&format!(".agents/skills/{SKILL}")).exists());
}

#[test]
fn undoing_the_install_keeps_the_exclude_line_while_a_later_just_me_setting_stays() {
    let (home, iskillo, check) = ready_to_install();
    let dir = repo(&home);
    let entry = install(&iskillo, &check, &choices(&dir, None));
    let later = plugin_off(&iskillo, &dir, None).expect("plans");
    assert_eq!(later.files.len(), 1, "the one line covers both");
    iskillo.apply(&later).expect("applies");

    iskillo.undo(entry.id).expect("undoes");

    let local = read(&dir.join(LOCAL)).expect("the plugin's setting stays");
    assert!(local.contains(PLUGIN) && !local.contains(SKILL), "{local}");
    assert_eq!(status(&home, &dir), "", "git still ignores it");
    assert!(!home.join(&format!(".agents/skills/{SKILL}")).exists());
}

// --- A Plugin's switch in a Project ----------------------------------------

fn plugin_off(
    iskillo: &Iskillo,
    dir: &Path,
    sharing: Option<Sharing>,
) -> Result<Plan, PluginTurnError> {
    let scope = Scope::Project(dir.to_path_buf());
    match sharing {
        Some(sharing) => {
            iskillo.plan_turn_plugin_as(PLUGIN, Harness::ClaudeCode, scope, false, sharing)
        }
        None => iskillo.plan_turn_plugin(PLUGIN, Harness::ClaudeCode, scope, false),
    }
}

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

#[test]
fn a_just_me_plugin_switch_adds_the_local_file_to_info_exclude_and_undo_reverts_both() {
    let home = FakeHome::machine();
    let dir = repo(&home);
    let iskillo = open(&home);
    let before = snapshot(&home, iskillo.data_dir());

    let plan = plugin_off(&iskillo, &dir, None).expect("plans");

    assert_eq!(plan.steps.len(), 1, "the exclude edit is quiet");
    assert_eq!(plan.steps[0].sharing, Some(Sharing::JustMe));
    let files: Vec<&Path> = plan.files.iter().map(|f| f.file.path.as_path()).collect();
    assert_eq!(
        files,
        [exclude_of(&dir).as_path(), dir.join(LOCAL).as_path()]
    );
    let entry = iskillo.apply(&plan).expect("applies");
    assert!(read(&dir.join(LOCAL)).unwrap().contains(PLUGIN));
    assert_eq!(status(&home, &dir), "", "nothing to commit");

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn a_just_me_plugin_switch_in_a_tracked_file_is_refused_and_shared_via_git_works() {
    let home = FakeHome::machine();
    let dir = repo(&home);
    track_local(&home, &dir);
    let iskillo = open(&home);

    let refused = plugin_off(&iskillo, &dir, None).expect_err("refused");

    assert!(
        matches!(&refused, PluginTurnError::SharedThroughGit { file } if file.ends_with("settings.local.json")),
        "{refused:?}"
    );
    assert_eq!(
        refused.to_string(),
        "This project's settings.local.json is shared through git, so it can't hold a Just-me setting"
    );
    let shared = plugin_off(&iskillo, &dir, Some(Sharing::SharedViaGit)).expect("plans");
    iskillo.apply(&shared).expect("applies");
    assert_eq!(status(&home, &dir), "?? .claude/settings.json\n");
}

#[test]
fn a_file_tracked_right_before_a_plugin_switch_is_applied_refuses_it() {
    let home = FakeHome::machine();
    let dir = repo(&home);
    home.write(&format!("{PROJECT}/{LOCAL}"), "{}\n");
    let iskillo = open(&home);
    let plan = plugin_off(&iskillo, &dir, None).expect("plans");
    git(&home, &dir, &["add", "-f", LOCAL]);
    let before = snapshot(&home, iskillo.data_dir());

    let refused =
        iskillo.apply_replanning(&plan, |iskillo: &Iskillo| plugin_off(iskillo, &dir, None));

    assert!(
        matches!(refused, Err(WriteError::SharedThroughGit { .. })),
        "{refused:?}"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn undo_never_puts_a_just_me_plugin_setting_back_into_a_file_tracked_since() {
    let home = FakeHome::machine();
    let dir = repo(&home);
    let iskillo = open(&home);
    iskillo
        .apply(&plugin_off(&iskillo, &dir, None).expect("plans"))
        .expect("applies");
    let on = iskillo
        .plan_turn_plugin(
            PLUGIN,
            Harness::ClaudeCode,
            Scope::Project(dir.clone()),
            true,
        )
        .expect("plans");
    let on = iskillo.apply(&on).expect("applies");
    git(&home, &dir, &["add", "-f", LOCAL]);

    let refused = iskillo.undo(on.id);

    assert!(
        matches!(refused, Err(WriteError::SharedThroughGit { .. })),
        "{refused:?}"
    );
    assert!(!read(&dir.join(LOCAL)).unwrap().contains(PLUGIN));
}

#[test]
fn a_setup_fix_is_never_about_a_projects_just_me_file() {
    let home = FakeHome::machine();
    // The home is itself a repo that shares its settings, as dotfiles can be.
    home.write(".claude/settings.local.json", "{}\n");
    git(&home, home.path(), &["init", "-q"]);
    git(
        &home,
        home.path(),
        &["add", "-f", ".claude/settings.local.json"],
    );
    let iskillo = open(&home);
    let check = iskillo.check_my_setup();
    let fixable = check
        .findings
        .iter()
        .find(|f| f.fix.is_some())
        .expect("the machine has something to fix");

    let plan = iskillo.plan_setup_fix(&fixable.id).expect("plans");

    assert!(plan.steps.iter().all(|step| step.sharing.is_none()));
    let entry = iskillo.apply(&plan).expect("applies");
    iskillo.undo(entry.id).expect("undoes");
}

#[test]
fn dropping_a_just_me_plugin_setting_from_a_tracked_file_is_refused_too() {
    let home = FakeHome::machine();
    let dir = repo(&home);
    home.write(
        &format!("{PROJECT}/{LOCAL}"),
        &format!("{{ \"enabledPlugins\": {{ \"{PLUGIN}\": false }} }}\n"),
    );
    git(&home, &dir, &["add", LOCAL]);
    git(&home, &dir, &["commit", "-q", "-m", "share settings"]);

    let refused = open(&home)
        .plan_turn_plugin(
            PLUGIN,
            Harness::ClaudeCode,
            Scope::Project(dir.clone()),
            true,
        )
        .expect_err("refused");

    assert!(
        matches!(refused, PluginTurnError::SharedThroughGit { .. }),
        "{refused:?}"
    );
}
