//! A Just-me setting must never be committed (ADR 0006): before writing
//! Claude Code's `.claude/settings.local.json` in a git repo, iskillo makes
//! sure git ignores it, adding it to the repo's own `info/exclude` (never a
//! tracked `.gitignore`) in the same change, so one Undo reverts both. A file
//! git already tracks is shared with the team, so a Just-me write there is
//! refused, with Shared via git offered instead.
//!
//! These tests make real repos with `git` inside the fake home and run it with
//! that home, so the user's own git config never leaks in.

use iskillo_core::inventory::Scope;
use iskillo_core::mcp::McpTurnError;
use iskillo_core::{Environment, Harness, Iskillo, Plan, Platform, Sharing, TurnError, WriteError};
use iskillo_testkit::{FakeHome, GIT_SYSTEM_CONFIG, LinkTarget};
use std::fs;
use std::path::{Path, PathBuf};

const PROJECT: &str = "code/team-app";
const LOCAL: &str = ".claude/settings.local.json";
const SKILL: &str = "csv-wrangler";
const LINE: &str = "/.claude/settings.local.json";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn git(home: &FakeHome, dir: &Path, args: &[&str]) -> String {
    let output = home.git(dir, args).output().expect("git runs");
    assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// A fresh repo at `rel` in the fake home, with one commit.
fn repo(home: &FakeHome, rel: &str) -> PathBuf {
    let dir = home.join(rel);
    fs::create_dir_all(&dir).unwrap();
    git(home, &dir, &["init", "-q"]);
    fs::write(dir.join("README.md"), "# team-app\n").unwrap();
    git(home, &dir, &["add", "README.md"]);
    git(home, &dir, &["commit", "-q", "-m", "first"]);
    dir
}

/// What `git status` would offer to commit in `dir`, one path per line.
fn untracked(home: &FakeHome, dir: &Path) -> String {
    git(
        home,
        dir,
        &["status", "--porcelain", "--untracked-files=all"],
    )
}

fn turn_off(iskillo: &Iskillo, folder: &Path) -> Result<Plan, TurnError> {
    iskillo.plan_turn(
        SKILL,
        Harness::ClaudeCode,
        Scope::Project(folder.to_path_buf()),
        false,
    )
}

fn read(path: &Path) -> Option<String> {
    fs::read_to_string(path).ok()
}

fn exclude_of(dir: &Path) -> PathBuf {
    dir.join(".git").join("info").join("exclude")
}

#[test]
fn a_just_me_change_in_a_repo_that_doesnt_ignore_the_file_adds_it_to_info_exclude() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let exclude = exclude_of(&dir);
    let exclude_before = read(&exclude);
    let iskillo = open(&home);

    let plan = turn_off(&iskillo, &dir).expect("plans");

    // The UI shows the same one step as before: the exclude edit is quiet.
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].sharing, Some(Sharing::JustMe));
    let write = plan
        .files
        .iter()
        .find(|f| f.file.path == exclude)
        .expect("the plan edits info/exclude");
    let after = write.after.clone().expect("info/exclude is written");
    assert!(
        after.lines().any(|line| line == LINE),
        "exclude gets {LINE}: {after:?}"
    );

    iskillo.apply(&plan).expect("applies");

    assert!(dir.join(LOCAL).is_file(), "the Just-me file was written");
    let status = untracked(&home, &dir);
    assert!(
        !status.contains("settings.local.json"),
        "git status doesn't offer it: {status:?}"
    );
    let now = read(&exclude).unwrap();
    assert!(now.starts_with(exclude_before.as_deref().unwrap_or("")));
}

/// Plans a Just-me change and checks it writes only the Just-me file.
fn assert_no_exclude_edit(home: &FakeHome, iskillo: &Iskillo, dir: &Path) {
    let plan = turn_off(iskillo, dir).expect("plans");
    let files: Vec<&Path> = plan.files.iter().map(|f| f.file.path.as_path()).collect();
    assert_eq!(files, [dir.join(LOCAL).as_path()], "only the Just-me file");
    iskillo.apply(&plan).expect("applies");
    assert!(!untracked(home, dir).contains("settings.local.json"));
}

#[test]
fn a_file_the_repos_gitignore_already_ignores_gets_no_exclude_edit() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    fs::write(
        dir.join(".gitignore"),
        "target/\n.claude/settings.local.json\n",
    )
    .unwrap();
    assert_no_exclude_edit(&home, &open(&home), &dir);
}

#[test]
fn a_file_in_an_ignored_folder_gets_no_exclude_edit() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    fs::write(dir.join(".gitignore"), ".claude/\n").unwrap();
    assert_no_exclude_edit(&home, &open(&home), &dir);
}

#[test]
fn a_nested_gitignore_counts() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    fs::create_dir_all(dir.join(".claude")).unwrap();
    fs::write(dir.join(".claude/.gitignore"), "settings.local.json\n").unwrap();
    assert_no_exclude_edit(&home, &open(&home), &dir);
}

#[test]
fn a_file_info_exclude_already_ignores_gets_no_second_line() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let exclude = exclude_of(&dir);
    fs::write(&exclude, "settings.local.json\n").unwrap();
    assert_no_exclude_edit(&home, &open(&home), &dir);
    assert_eq!(read(&exclude).as_deref(), Some("settings.local.json\n"));
}

/// Plans a Just-me change and checks it adds `line` to `exclude`, and that
/// git then doesn't offer the file in `dir`.
fn assert_exclude_edit(home: &FakeHome, folder: &Path, dir: &Path, line: &str) {
    let iskillo = open(home);
    let plan = turn_off(&iskillo, folder).expect("plans");
    let write = plan
        .files
        .iter()
        .find(|f| f.file.path == exclude_of(dir))
        .unwrap_or_else(|| panic!("no exclude edit in {:?}", plan.files));
    assert!(write.after.as_ref().unwrap().lines().any(|l| l == line));
    iskillo.apply(&plan).expect("applies");
    let status = untracked(home, dir);
    assert!(!status.contains("settings.local.json"), "{status}");
}

// Global and system excludes files don't count as ignoring it: which one git
// uses depends on config iskillo doesn't all read, a spare line in the repo's
// own exclude list is harmless, and a leak isn't.
#[test]
fn a_file_only_the_users_default_excludes_file_ignores_still_gets_the_line() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write(".config/git/ignore", "**/.claude/settings.local.json\n");
    assert_exclude_edit(&home, &dir, &dir, LINE);
}

#[test]
fn a_file_only_core_excludes_file_ignores_still_gets_the_line() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write(
        ".gitconfig",
        "[core]\n\texcludesFile = ~/.gitignore_global\n",
    );
    home.write(".gitignore_global", "settings.local.json\n");
    assert_exclude_edit(&home, &dir, &dir, LINE);
}

#[test]
fn an_excludes_file_replaced_in_the_worktrees_own_config_leaks_nothing() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write(".config/git/ignore", "settings.local.json\n");
    git(
        &home,
        &dir,
        &["config", "extensions.worktreeConfig", "true"],
    );
    git(
        &home,
        &dir,
        &["config", "--worktree", "core.excludesFile", "~/.none"],
    );
    assert_exclude_edit(&home, &dir, &dir, LINE);
}

#[test]
fn an_excludes_file_replaced_in_the_system_config_leaks_nothing() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write(".config/git/ignore", "settings.local.json\n");
    // Stands in for /etc/gitconfig: `git` below is pointed at this file.
    home.write(GIT_SYSTEM_CONFIG, "[core]\n\texcludesFile = ~/.none\n");
    assert_exclude_edit(&home, &dir, &dir, LINE);
}

// A link to a file, which needs a privilege on Windows.
#[cfg(unix)]
#[test]
fn a_gitignore_thats_a_link_doesnt_count_since_git_doesnt_follow_it() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write("shared.gitignore", "settings.local.json\n");
    std::os::unix::fs::symlink(home.join("shared.gitignore"), dir.join(".gitignore")).unwrap();
    assert_exclude_edit(&home, &dir, &dir, LINE);
}

#[test]
fn an_empty_git_folder_inside_a_repo_isnt_a_repo_of_its_own() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let inner = dir.join("inner");
    fs::create_dir_all(inner.join(".git")).unwrap();
    home.write(&format!("{PROJECT}/inner/README.md"), "# inner\n");
    assert_exclude_edit(&home, &inner, &dir, "/inner/.claude/settings.local.json");
}

#[test]
fn a_git_folder_with_a_broken_head_isnt_a_repo_of_its_own() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let inner = dir.join("inner");
    for folder in ["objects", "refs"] {
        fs::create_dir_all(inner.join(".git").join(folder)).unwrap();
    }
    home.write(&format!("{PROJECT}/inner/.git/HEAD"), "nonsense\n");
    assert_exclude_edit(&home, &inner, &dir, "/inner/.claude/settings.local.json");
}

#[test]
fn a_file_tracked_in_a_folder_the_sparse_index_collapses_is_refused() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write(&format!("{PROJECT}/{LOCAL}"), "{}\n");
    home.write(&format!("{PROJECT}/src/main.txt"), "x\n");
    git(&home, &dir, &["add", "."]);
    git(&home, &dir, &["commit", "-q", "-m", "share settings"]);
    git(
        &home,
        &dir,
        &["sparse-checkout", "set", "--cone", "--sparse-index", "src"],
    );
    assert!(!dir.join(LOCAL).exists(), "outside the checkout");
    let iskillo = open(&home);

    let refused = turn_off(&iskillo, &dir).expect_err("refused");

    assert!(
        matches!(refused, TurnError::SharedThroughGit { .. }),
        "{refused:?}"
    );
}

#[test]
fn a_file_in_a_merge_conflict_is_tracked() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    for (branch, text) in [("theirs", "{ \"a\": 1 }\n"), ("ours", "{ \"a\": 2 }\n")] {
        git(&home, &dir, &["checkout", "-q", "-b", branch, "main"]);
        home.write(&format!("{PROJECT}/{LOCAL}"), text);
        git(&home, &dir, &["add", LOCAL]);
        git(&home, &dir, &["commit", "-q", "-m", branch]);
    }
    let merged = home.git(&dir, &["merge", "-q", "theirs"]).output().unwrap();
    assert!(!merged.status.success(), "the merge conflicts");
    home.write(&format!("{PROJECT}/{LOCAL}"), "{}\n");
    let iskillo = open(&home);

    let refused = turn_off(&iskillo, &dir).expect_err("refused");

    assert!(
        matches!(refused, TurnError::SharedThroughGit { .. }),
        "{refused:?}"
    );
}

// --- Where the bytes land: links lead into another repo. --------------------

const OTHER: &str = "code/dotfiles";
/// A repo of its own inside the Project (not a submodule).
const NESTED: &str = "code/team-app/vendor/dotfiles";

#[test]
fn a_claude_folder_linked_into_a_repo_inside_the_project_is_kept_out_of_that_repo() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let nested = repo(&home, NESTED);
    fs::create_dir_all(nested.join("claude")).unwrap();
    home.link_dir(
        &format!("{PROJECT}/.claude"),
        LinkTarget::InHome(&format!("{NESTED}/claude")),
    );
    let iskillo = open(&home);
    let before = read(&exclude_of(&nested));

    let plan = turn_off(&iskillo, &dir).expect("plans");
    let entry = iskillo.apply(&plan).expect("applies");

    assert!(nested.join("claude/settings.local.json").is_file());
    let status = untracked(&home, &nested);
    assert!(!status.contains("settings.local.json"), "{status}");
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&exclude_of(&nested)), before);
    assert!(!nested.join("claude/settings.local.json").exists());
}

// A Project's files must stay in the Project (#58): a link out of it is
// never written through, whatever git would do there.
#[test]
fn a_claude_folder_linked_into_a_repo_outside_the_project_is_refused() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let other = repo(&home, OTHER);
    fs::create_dir_all(other.join("claude")).unwrap();
    home.link_dir(
        &format!("{PROJECT}/.claude"),
        LinkTarget::InHome("code/dotfiles/claude"),
    );
    let iskillo = open(&home);
    let before = read(&exclude_of(&other));

    let refused = turn_off(&iskillo, &dir).expect_err("refused when planning");

    assert!(
        matches!(&refused, TurnError::SettingsUnreadable { file, reason }
            if file.ends_with("settings.local.json") && reason.contains("outside the project")),
        "{refused:?}"
    );
    assert!(!other.join("claude/settings.local.json").exists());
    assert_eq!(read(&exclude_of(&other)), before);
}

#[test]
fn a_claude_folder_linked_to_where_another_repo_tracks_the_file_is_refused() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let other = repo(&home, OTHER);
    home.write("code/dotfiles/claude/settings.local.json", "{}\n");
    git(&home, &other, &["add", "."]);
    home.link_dir(
        &format!("{PROJECT}/.claude"),
        LinkTarget::InHome("code/dotfiles/claude"),
    );
    let iskillo = open(&home);

    let refused = turn_off(&iskillo, &dir).expect_err("refused");

    assert!(
        matches!(refused, TurnError::SharedThroughGit { .. }),
        "{refused:?}"
    );
}

// A link to a file, which needs a privilege on Windows. The same through a
// linked folder, above, runs on every OS.
#[cfg(unix)]
#[test]
fn a_local_file_linked_into_a_repo_inside_the_project_is_kept_out_of_that_repo() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let nested = repo(&home, NESTED);
    let target = home.write(&format!("{NESTED}/local.json"), "{}\n");
    fs::create_dir_all(dir.join(".claude")).unwrap();
    std::os::unix::fs::symlink(&target, dir.join(LOCAL)).unwrap();
    let iskillo = open(&home);

    let plan = turn_off(&iskillo, &dir).expect("plans");
    iskillo.apply(&plan).expect("applies");

    assert!(read(&target).unwrap().contains(SKILL));
    let status = untracked(&home, &nested);
    assert!(!status.contains("local.json"), "{status}");
}

#[cfg(unix)]
#[test]
fn a_local_file_linked_into_a_repo_outside_the_project_is_refused() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    repo(&home, OTHER);
    let target = home.write("code/dotfiles/local.json", "{}\n");
    fs::create_dir_all(dir.join(".claude")).unwrap();
    std::os::unix::fs::symlink(&target, dir.join(LOCAL)).unwrap();
    let iskillo = open(&home);

    let refused = match turn_off(&iskillo, &dir) {
        Ok(plan) => iskillo.apply(&plan).map(|_| ()).map_err(|e| e.to_string()),
        Err(e) => Err(e.to_string()),
    };

    assert!(
        refused.as_ref().is_err_and(|e| e.contains("outside")),
        "{refused:?}"
    );
    assert_eq!(read(&target).as_deref(), Some("{}\n"));
}

// --- Between planning and writing, and at Undo. -----------------------------

/// Makes git track the Just-me file, whatever ignores it.
fn track(home: &FakeHome, dir: &Path) {
    home.write(&format!("{PROJECT}/{LOCAL}"), "{}\n");
    git(home, dir, &["add", "-f", LOCAL]);
}

#[test]
fn a_file_tracked_between_planning_and_applying_is_refused() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write(&format!("{PROJECT}/{LOCAL}"), "{}\n");
    let exclude_before = read(&exclude_of(&dir));
    let iskillo = open(&home);
    let plan = turn_off(&iskillo, &dir).expect("plans");
    track(&home, &dir);

    let refused = iskillo.apply(&plan).expect_err("refused");

    assert!(
        matches!(&refused, WriteError::SharedThroughGit { file } if file.ends_with("settings.local.json")),
        "{refused:?}"
    );
    assert_eq!(read(&dir.join(LOCAL)).as_deref(), Some("{}\n"));
    assert_eq!(read(&exclude_of(&dir)), exclude_before);
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn a_file_no_longer_ignored_when_applying_is_refused() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    fs::write(dir.join(".gitignore"), ".claude/\n").unwrap();
    let iskillo = open(&home);
    let plan = turn_off(&iskillo, &dir).expect("plans");
    fs::write(dir.join(".gitignore"), "").unwrap();

    let refused = iskillo.apply(&plan).expect_err("refused");

    assert!(
        matches!(refused, WriteError::ChangedSincePlanned { .. }),
        "{refused:?}"
    );
    assert!(!dir.join(LOCAL).exists());
}

#[test]
fn undo_removes_the_just_me_setting_before_the_line_that_hides_it() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let iskillo = open(&home);
    let plan = turn_off(&iskillo, &dir).expect("plans");
    let order =
        |plan: &Plan| -> Vec<PathBuf> { plan.files.iter().map(|f| f.file.path.clone()).collect() };
    assert_eq!(order(&plan), [exclude_of(&dir), dir.join(LOCAL)]);
    let entry = iskillo.apply(&plan).expect("applies");

    let undo = iskillo.plan_undo(entry.id).expect("plans");

    assert_eq!(order(&undo), [dir.join(LOCAL), exclude_of(&dir)]);
}

fn turn_on(iskillo: &Iskillo, dir: &Path) -> Plan {
    iskillo
        .plan_turn(
            SKILL,
            Harness::ClaudeCode,
            Scope::Project(dir.to_path_buf()),
            true,
        )
        .expect("plans")
}

#[test]
fn undo_never_puts_a_just_me_setting_back_into_a_file_tracked_since() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let iskillo = open(&home);
    let off = turn_off(&iskillo, &dir).expect("plans");
    iskillo.apply(&off).expect("applies");
    let on = iskillo.apply(&turn_on(&iskillo, &dir)).expect("applies");
    let local = read(&dir.join(LOCAL));
    git(&home, &dir, &["add", "-f", LOCAL]);

    let refused = iskillo.undo(on.id).expect_err("refused");

    assert!(
        matches!(refused, WriteError::SharedThroughGit { .. }),
        "{refused:?}"
    );
    assert_eq!(read(&dir.join(LOCAL)), local);
    assert_eq!(iskillo.activity().unwrap()[0].undone_at, None);
}

#[test]
fn undo_still_takes_a_just_me_setting_out_of_a_file_tracked_since() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let iskillo = open(&home);
    let off = iskillo
        .apply(&turn_off(&iskillo, &dir).expect("plans"))
        .expect("applies");
    git(&home, &dir, &["add", "-f", LOCAL]);

    iskillo.undo(off.id).expect("undoes");

    assert!(!read(&dir.join(LOCAL)).unwrap_or_default().contains(SKILL));
}

#[test]
fn undoing_use_everywhere_is_refused_once_the_file_is_tracked() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let iskillo = open(&home);
    let off = turn_off(&iskillo, &dir).expect("plans");
    iskillo.apply(&off).expect("applies");
    let everywhere = iskillo
        .plan_use_everywhere(SKILL, Harness::ClaudeCode, Scope::Project(dir.clone()))
        .expect("plans");
    let entry = iskillo.apply(&everywhere).expect("applies");
    git(&home, &dir, &["add", "-f", LOCAL]);

    let refused = iskillo.undo(entry.id).expect_err("refused");

    assert!(
        matches!(refused, WriteError::SharedThroughGit { .. }),
        "{refused:?}"
    );
}

#[test]
fn undo_that_puts_a_just_me_setting_back_adds_the_line_if_git_would_offer_it_by_now() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    fs::write(dir.join(".gitignore"), ".claude/\n").unwrap();
    let iskillo = open(&home);
    let off = turn_off(&iskillo, &dir).expect("plans");
    iskillo.apply(&off).expect("applies");
    let on = iskillo.apply(&turn_on(&iskillo, &dir)).expect("applies");
    fs::write(dir.join(".gitignore"), "").unwrap();

    iskillo.undo(on.id).expect("undoes");

    assert!(read(&dir.join(LOCAL)).unwrap().contains(SKILL));
    let status = untracked(&home, &dir);
    assert!(!status.contains("settings.local.json"), "{status}");
}

#[test]
fn undo_that_puts_a_just_me_setting_back_keeps_the_line_its_change_added() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let before = "{ \"skillOverrides\": { \"csv-wrangler\": \"off\" } }\n";
    home.write(&format!("{PROJECT}/{LOCAL}"), before);
    let iskillo = open(&home);
    let on = iskillo.apply(&turn_on(&iskillo, &dir)).expect("applies");

    iskillo.undo(on.id).expect("undoes");

    assert_eq!(read(&dir.join(LOCAL)).as_deref(), Some(before));
    let status = untracked(&home, &dir);
    assert!(!status.contains("settings.local.json"), "{status}");
}

#[test]
fn use_everywhere_still_works_in_a_tracked_file() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write(
        &format!("{PROJECT}/{LOCAL}"),
        "{ \"skillOverrides\": { \"csv-wrangler\": \"off\" } }\n",
    );
    git(&home, &dir, &["add", LOCAL]);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_use_everywhere(SKILL, Harness::ClaudeCode, Scope::Project(dir.clone()))
        .expect("plans");

    iskillo.apply(&plan).expect("applies");
    assert!(!read(&dir.join(LOCAL)).unwrap().contains(SKILL));
}

#[test]
fn shared_via_git_still_clears_the_local_value_in_a_tracked_file() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    home.write(
        &format!("{PROJECT}/{LOCAL}"),
        "{ \"skillOverrides\": { \"csv-wrangler\": \"off\" } }\n",
    );
    git(&home, &dir, &["add", LOCAL]);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_as(
            SKILL,
            Harness::ClaudeCode,
            Scope::Project(dir.clone()),
            true,
            Sharing::SharedViaGit,
        )
        .expect("plans");

    iskillo.apply(&plan).expect("applies");
    assert!(!read(&dir.join(LOCAL)).unwrap().contains(SKILL));
}

#[test]
fn a_gitignore_that_brings_the_file_back_refuses_since_info_exclude_cant_win() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    fs::write(dir.join(".gitignore"), "*.json\n!settings.local.json\n").unwrap();
    let iskillo = open(&home);

    let refused = turn_off(&iskillo, &dir).expect_err("refused");

    assert!(
        matches!(refused, TurnError::SharedThroughGit { .. }),
        "{refused:?}"
    );
    // Git agrees: even with the line in info/exclude, it offers the file.
    fs::write(exclude_of(&dir), format!("{LINE}\n")).unwrap();
    home.write(&format!("{PROJECT}/{LOCAL}"), "{}\n");
    assert!(untracked(&home, &dir).contains("settings.local.json"));
}

#[test]
fn an_excludes_file_git_config_might_replace_isnt_relied_on() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    // Git's default excludes file would ignore it, but an included config
    // points git at another one.
    home.write(".config/git/ignore", "settings.local.json\n");
    home.write(".gitconfig", "[include]\n\tpath = ~/.gitconfig-work\n");
    home.write(".gitconfig-work", "[core]\n\texcludesFile = ~/.none\n");
    let iskillo = open(&home);

    let plan = turn_off(&iskillo, &dir).expect("plans");
    iskillo.apply(&plan).expect("applies");

    assert!(!untracked(&home, &dir).contains("settings.local.json"));
}

#[test]
fn an_index_that_cant_be_read_refuses_rather_than_guess() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    fs::write(dir.join(".git").join("index"), "not an index").unwrap();
    let iskillo = open(&home);

    let refused = turn_off(&iskillo, &dir).expect_err("refused");

    assert!(
        matches!(&refused, TurnError::SettingsUnreadable { file, .. } if file.ends_with("index")),
        "{refused:?}"
    );
}

#[test]
fn a_tracked_local_file_refuses_a_just_me_change_and_shared_via_git_still_works() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    fs::create_dir_all(dir.join(".claude")).unwrap();
    fs::write(dir.join(LOCAL), "{}\n").unwrap();
    git(&home, &dir, &["add", LOCAL]);
    git(&home, &dir, &["commit", "-q", "-m", "share settings"]);
    let exclude_before = read(&exclude_of(&dir));
    let iskillo = open(&home);

    let refused = turn_off(&iskillo, &dir).expect_err("refused");

    assert!(
        matches!(&refused, TurnError::SharedThroughGit { file } if file.ends_with("settings.local.json")),
        "{refused:?}"
    );
    assert_eq!(
        refused.to_string(),
        "This project's settings.local.json is shared through git, so it can't hold a Just-me setting"
    );
    // The alternative offered: save it Shared via git.
    let shared = iskillo
        .plan_turn_as(
            SKILL,
            Harness::ClaudeCode,
            Scope::Project(dir.clone()),
            false,
            Sharing::SharedViaGit,
        )
        .expect("Shared via git plans");
    assert_eq!(shared.steps[0].sharing, Some(Sharing::SharedViaGit));
    assert!(shared.files.iter().all(|f| f.file.path != exclude_of(&dir)));
    iskillo.apply(&shared).expect("applies");
    assert_eq!(read(&exclude_of(&dir)), exclude_before, "no exclude edit");
}

#[test]
fn a_tracked_gitignore_is_never_touched() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let gitignore = "target/\nnode_modules/\n";
    fs::write(dir.join(".gitignore"), gitignore).unwrap();
    git(&home, &dir, &["add", ".gitignore"]);
    git(&home, &dir, &["commit", "-q", "-m", "ignore"]);
    let iskillo = open(&home);

    let entry = iskillo
        .apply(&turn_off(&iskillo, &dir).expect("plans"))
        .expect("applies");

    assert_eq!(read(&dir.join(".gitignore")).as_deref(), Some(gitignore));
    assert!(
        entry
            .files
            .iter()
            .all(|f| !f.file.path.ends_with(".gitignore"))
    );
    assert_eq!(untracked(&home, &dir), "", "nothing new to commit");
}

#[test]
fn in_a_worktree_the_line_goes_in_the_repos_shared_info_exclude() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    git(
        &home,
        &dir,
        &["worktree", "add", "-q", "../team-app-fix", "-b", "fix"],
    );
    let worktree = home.join("code/team-app-fix");
    let iskillo = open(&home);

    let plan = turn_off(&iskillo, &worktree).expect("plans");

    // Claude Code keeps a worktree's Just-me file at the main checkout's
    // root, except on Windows, where it's in the worktree itself.
    let local = &plan.steps[0].file.path;
    let checkout = if cfg!(windows) { &worktree } else { &dir };
    assert_eq!(*local, checkout.join(LOCAL));
    // Either way the repo's common git folder holds the exclude list, which
    // every worktree reads; a worktree has no info/exclude of its own.
    let exclude = plan
        .files
        .iter()
        .find(|f| f.file.path.ends_with("exclude"))
        .expect("an exclude edit");
    assert_eq!(exclude.file.path, exclude_of(&dir));
    iskillo.apply(&plan).expect("applies");
    assert!(!untracked(&home, checkout).contains("settings.local.json"));
    assert!(!untracked(&home, &worktree).contains("settings.local.json"));
}

#[test]
fn a_folder_that_isnt_a_git_repo_gets_no_exclude_edit() {
    let home = FakeHome::machine();
    let dir = home.join("code/sketches");
    fs::create_dir_all(&dir).unwrap();
    let iskillo = open(&home);

    let plan = turn_off(&iskillo, &dir).expect("plans");

    let files: Vec<&Path> = plan.files.iter().map(|f| f.file.path.as_path()).collect();
    assert_eq!(files, [dir.join(LOCAL).as_path()]);
    iskillo.apply(&plan).expect("applies");
    assert!(!dir.join(".git").exists());
}

#[test]
fn undo_takes_out_the_exclude_line_too_byte_for_byte() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    // An unfinished last line, to check the bytes come back exactly.
    let exclude = exclude_of(&dir);
    fs::write(&exclude, "# mine\n*.swp").unwrap();
    let iskillo = open(&home);

    let entry = iskillo
        .apply(&turn_off(&iskillo, &dir).expect("plans"))
        .expect("applies");
    assert_eq!(entry.files.len(), 2, "one Activity entry for both files");
    assert_eq!(
        read(&exclude).as_deref(),
        Some("# mine\n*.swp\n/.claude/settings.local.json\n")
    );

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(read(&exclude).as_deref(), Some("# mine\n*.swp"));
    assert!(!dir.join(LOCAL).exists(), "the Just-me file is gone again");
}

#[test]
fn undo_removes_an_exclude_file_the_change_created() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let exclude = exclude_of(&dir);
    let _ = fs::remove_file(&exclude);
    let iskillo = open(&home);

    let entry = iskillo
        .apply(&turn_off(&iskillo, &dir).expect("plans"))
        .expect("applies");
    assert_eq!(read(&exclude), Some(format!("{LINE}\n")));
    assert!(!untracked(&home, &dir).contains("settings.local.json"));

    iskillo.undo(entry.id).expect("undoes");

    assert!(!exclude.exists());
}

#[test]
fn undo_after_a_later_edit_to_info_exclude_takes_out_only_its_line() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let exclude = exclude_of(&dir);
    fs::write(&exclude, "*.swp\n").unwrap();
    let iskillo = open(&home);
    let entry = iskillo
        .apply(&turn_off(&iskillo, &dir).expect("plans"))
        .expect("applies");

    // The user adds a line of their own afterwards.
    let mut now = read(&exclude).unwrap();
    now.push_str("build/\n");
    fs::write(&exclude, &now).unwrap();

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(read(&exclude).as_deref(), Some("*.swp\nbuild/\n"));
}

#[test]
fn undoing_the_change_that_added_the_line_keeps_it_while_a_later_just_me_setting_stays() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let iskillo = open(&home);
    let first = iskillo
        .apply(&turn_off(&iskillo, &dir).expect("plans"))
        .expect("applies");
    let second = iskillo
        .plan_turn(
            "release-notes",
            Harness::ClaudeCode,
            Scope::Project(dir.clone()),
            false,
        )
        .expect("plans");
    iskillo.apply(&second).expect("applies");

    iskillo.undo(first.id).expect("undoes");

    let local = read(&dir.join(LOCAL)).expect("the later setting stays");
    assert!(local.contains("release-notes"), "{local}");
    assert!(!local.contains(SKILL), "{local}");
    assert!(
        !untracked(&home, &dir).contains("settings.local.json"),
        "git still ignores it"
    );
}

#[test]
fn undo_works_when_the_user_already_took_the_line_out() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let exclude = exclude_of(&dir);
    let iskillo = open(&home);
    let entry = iskillo
        .apply(&turn_off(&iskillo, &dir).expect("plans"))
        .expect("applies");
    fs::write(&exclude, "# cleaned up\n*.swp").unwrap();

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(read(&exclude).as_deref(), Some("# cleaned up\n*.swp"));
    assert!(!dir.join(LOCAL).exists());
}

#[test]
fn undo_after_a_later_edit_keeps_the_other_lines_bytes() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let exclude = exclude_of(&dir);
    fs::write(&exclude, "*.swp\r\n").unwrap();
    let iskillo = open(&home);
    let entry = iskillo
        .apply(&turn_off(&iskillo, &dir).expect("plans"))
        .expect("applies");
    let now = read(&exclude).unwrap() + "build/";
    fs::write(&exclude, &now).unwrap();

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(read(&exclude).as_deref(), Some("*.swp\r\nbuild/"));
}

// Windows keeps the Just-me file in the worktree itself. Asking for Windows'
// path rules checks that on any OS (not Windows' own paths and git, though).
#[test]
fn where_worktrees_have_their_own_local_file_one_line_covers_them_until_the_last_undo() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    git(
        &home,
        &dir,
        &["worktree", "add", "-q", "../team-app-fix", "-b", "fix"],
    );
    let worktree = home.join("code/team-app-fix");
    let iskillo = Iskillo::new(Environment {
        platform: Platform::Windows,
        ..Environment::stand_in(home.path())
    })
    .expect("opens");

    let in_worktree = turn_off(&iskillo, &worktree).expect("plans");
    assert_eq!(in_worktree.steps[0].file.path, worktree.join(LOCAL));
    assert!(
        in_worktree
            .files
            .iter()
            .any(|f| f.file.path == exclude_of(&dir))
    );
    let first = iskillo.apply(&in_worktree).expect("applies");
    assert!(!untracked(&home, &worktree).contains("settings.local.json"));
    let in_main = turn_off(&iskillo, &dir).expect("plans");
    assert_eq!(in_main.files.len(), 1, "the one line covers both");
    let second = iskillo.apply(&in_main).expect("applies");

    iskillo.undo(first.id).expect("undoes");
    assert!(!worktree.join(LOCAL).exists());
    assert!(!untracked(&home, &dir).contains("settings.local.json"));

    iskillo.undo(second.id).expect("undoes");
    assert!(!dir.join(LOCAL).exists());
}

// --- MCP servers: Claude Code's Just-me switch for a server from `.mcp.json`
// is `disabledMcpjsonServers` in the same settings.local.json. -------------

const MCP_JSON: &str = r#"{ "mcpServers": { "team-search": { "type": "http", "url": "https://search.example/mcp" } } }
"#;

fn mcp_repo(home: &FakeHome) -> PathBuf {
    let dir = repo(home, PROJECT);
    fs::write(dir.join(".mcp.json"), MCP_JSON).unwrap();
    git(home, &dir, &["add", ".mcp.json"]);
    git(home, &dir, &["commit", "-q", "-m", "servers"]);
    dir
}

fn turn_mcp_off(iskillo: &Iskillo, dir: &Path) -> Result<Plan, McpTurnError> {
    iskillo.plan_mcp_turn(
        "team-search",
        Harness::ClaudeCode,
        Scope::Project(dir.to_path_buf()),
        false,
    )
}

#[test]
fn a_just_me_mcp_switch_adds_the_local_file_to_info_exclude_and_undo_reverts_both() {
    let home = FakeHome::machine();
    let dir = mcp_repo(&home);
    let exclude = exclude_of(&dir);
    let exclude_before = read(&exclude);
    let iskillo = open(&home);

    let plan = turn_mcp_off(&iskillo, &dir).expect("plans");

    assert_eq!(plan.steps.len(), 1, "the exclude edit is quiet");
    assert!(plan.files.iter().any(|f| f.file.path == exclude));
    let entry = iskillo.apply(&plan).expect("applies");
    assert!(read(&dir.join(LOCAL)).unwrap().contains("team-search"));
    assert!(!untracked(&home, &dir).contains("settings.local.json"));

    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&exclude), exclude_before);
    assert!(!dir.join(LOCAL).exists());
}

#[test]
fn turning_an_mcp_server_back_on_just_for_me_in_a_tracked_local_file_is_refused_too() {
    let home = FakeHome::machine();
    let dir = mcp_repo(&home);
    home.write(
        &format!("{PROJECT}/{LOCAL}"),
        "{ \"disabledMcpjsonServers\": [\"team-search\"] }\n",
    );
    git(&home, &dir, &["add", LOCAL]);
    git(&home, &dir, &["commit", "-q", "-m", "share settings"]);
    let iskillo = open(&home);

    let refused = iskillo
        .plan_mcp_turn(
            "team-search",
            Harness::ClaudeCode,
            Scope::Project(dir.clone()),
            true,
        )
        .expect_err("refused");

    assert!(
        matches!(refused, McpTurnError::SharedThroughGit { .. }),
        "{refused:?}"
    );
}

#[test]
fn a_just_me_mcp_switch_in_a_tracked_local_file_is_refused() {
    let home = FakeHome::machine();
    let dir = mcp_repo(&home);
    fs::create_dir_all(dir.join(".claude")).unwrap();
    fs::write(dir.join(LOCAL), "{}\n").unwrap();
    git(&home, &dir, &["add", LOCAL]);
    git(&home, &dir, &["commit", "-q", "-m", "share settings"]);
    let iskillo = open(&home);

    let refused = turn_mcp_off(&iskillo, &dir).expect_err("refused");

    assert!(
        matches!(&refused, McpTurnError::SharedThroughGit { .. }),
        "{refused:?}"
    );
    assert_eq!(
        refused.to_string(),
        "This project's settings.local.json is shared through git, so it can't hold a Just-me setting"
    );
    let shared = iskillo
        .plan_mcp_turn_as(
            "team-search",
            Harness::ClaudeCode,
            Scope::Project(dir.clone()),
            false,
            Sharing::SharedViaGit,
        )
        .expect("Shared via git plans");
    iskillo.apply(&shared).expect("applies");
}

// --- Git folders git made elsewhere: a submodule's, a worktree's (#58) -----------

#[test]
fn a_real_submodule_keeps_its_just_me_file_out_of_its_own_git() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let lib = repo(&home, "code/lib-src");
    let lib = lib.to_string_lossy().into_owned();
    git(
        &home,
        &dir,
        &[
            "-c",
            "protocol.file.allow=always",
            "submodule",
            "add",
            "-q",
            &lib,
            "vendor/lib",
        ],
    );
    let sub = dir.join("vendor").join("lib");
    let iskillo = open(&home);

    let plan = turn_off(&iskillo, &sub).expect("plans");
    iskillo.apply(&plan).expect("applies");

    assert!(sub.join(LOCAL).is_file());
    let status = untracked(&home, &sub);
    assert!(!status.contains("settings.local.json"), "{status}");
}

#[test]
fn a_real_worktree_keeps_its_just_me_file_out_of_git() {
    let home = FakeHome::machine();
    let dir = repo(&home, PROJECT);
    let worktree = home.join("code/team-app-fix");
    let at = worktree.to_string_lossy().into_owned();
    git(&home, &dir, &["worktree", "add", "-q", "-b", "fix", &at]);
    let iskillo = open(&home);

    let plan = turn_off(&iskillo, &worktree).expect("plans");
    iskillo.apply(&plan).expect("applies");

    let status = untracked(&home, &worktree);
    assert!(!status.contains("settings.local.json"), "{status}");
    let status = untracked(&home, &dir);
    assert!(!status.contains("settings.local.json"), "{status}");
}
