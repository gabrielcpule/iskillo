//! A Project is whatever someone cloned, so its files are untrusted (#58):
//! a device, a pipe or a huge file in place of a settings file, a SKILL.md or
//! a `.git` file is reported by name and never read endlessly, and a link in
//! a Project that leads outside it is neither read nor written through, at
//! apply time and at Undo. The user's own settings may still be links.

use iskillo_core::inventory::{Problem, Scope};
use iskillo_core::{Environment, Harness, Inventory, Iskillo, Plan, WriteError};
use iskillo_testkit::{FakeHome, LinkTarget, names};
use std::fs;
use std::path::{MAIN_SEPARATOR_STR, Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

const ACME: &str = names::ACME_WEB;
const NOTES: &str = names::NOTES_CLI;

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn project(home: &FakeHome, rel: &str) -> Scope {
    Scope::Project(home.join(rel))
}

/// Runs `work` on its own thread, so an endless read fails the test instead
/// of hanging it.
fn in_time<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    let (done, finished) = mpsc::channel();
    std::thread::spawn(move || {
        let _ = done.send(work());
    });
    finished
        .recv_timeout(Duration::from_secs(20))
        .expect("finishes in time")
}

/// `rel` with this OS's separator, for the end of a shown path.
fn native(rel: &str) -> String {
    rel.replace('/', MAIN_SEPARATOR_STR)
}

/// The reason given for the file whose path ends with `rel`, when it's
/// reported as unreadable.
fn reason_for(problems: &[Problem], rel: &str) -> Option<String> {
    let rel: PathBuf = rel.split('/').collect();
    problems.iter().find_map(|problem| match problem {
        Problem::UnreadableFile { file, reason } if file.path.ends_with(&rel) => {
            Some(reason.clone())
        }
        _ => None,
    })
}

fn inventory_in(home: &FakeHome, rel: &str) -> Inventory {
    let iskillo = open(home);
    let scope = project(home, rel);
    in_time(move || iskillo.inventory(scope))
}

/// What a file in place of a Project file can be.
#[derive(Debug, Clone, Copy)]
enum Odd {
    /// Larger than any settings file: runs on every OS.
    Huge,
    #[cfg(unix)]
    DevZero,
    #[cfg(unix)]
    Pipe,
}

impl Odd {
    fn every() -> Vec<Odd> {
        #[cfg(unix)]
        return vec![Odd::Huge, Odd::DevZero, Odd::Pipe];
        #[cfg(not(unix))]
        return vec![Odd::Huge];
    }

    fn reason(self) -> &'static str {
        match self {
            Odd::Huge => "it's larger than 1 MB",
            #[cfg(unix)]
            Odd::DevZero | Odd::Pipe => "it isn't a regular file",
        }
    }

    /// Puts it at `rel`, in place of what's there.
    fn put(self, home: &FakeHome, rel: &str) {
        let path = home.join(rel);
        fs::create_dir_all(path.parent().unwrap()).unwrap();
        let _ = fs::remove_file(&path);
        match self {
            Odd::Huge => fs::File::create(&path)
                .and_then(|file| file.set_len(2 * 1024 * 1024))
                .unwrap(),
            #[cfg(unix)]
            Odd::DevZero => std::os::unix::fs::symlink("/dev/zero", &path).unwrap(),
            #[cfg(unix)]
            Odd::Pipe => {
                let made = std::process::Command::new("mkfifo")
                    .arg(&path)
                    .status()
                    .expect("mkfifo runs");
                assert!(made.success());
            }
        }
    }
}

// --- Reading ------------------------------------------------------------------

#[test]
fn a_project_skill_md_that_cant_be_read_is_reported_by_name() {
    for odd in Odd::every() {
        let home = FakeHome::machine();
        odd.put(&home, &format!("{ACME}/.claude/skills/endless/SKILL.md"));

        let inventory = inventory_in(&home, ACME);

        assert_eq!(
            reason_for(&inventory.problems, ".claude/skills/endless/SKILL.md").as_deref(),
            Some(odd.reason()),
            "{odd:?}: {:?}",
            inventory.problems
        );
        assert!(
            inventory
                .all_skills()
                .any(|item| item.name == names::ACME_WEB_CLAUDE_SKILL),
            "the rest is still read"
        );
    }
}

#[test]
fn project_settings_files_that_cant_be_read_are_reported_by_name() {
    let files = [
        (ACME, ".claude/settings.json"),
        (ACME, ".claude/settings.local.json"),
        (ACME, ".mcp.json"),
        (ACME, ".codex/config.toml"),
        (NOTES, "opencode.jsonc"),
    ];
    for odd in Odd::every() {
        let home = FakeHome::machine();
        for (in_project, rel) in files {
            odd.put(&home, &format!("{in_project}/{rel}"));
        }

        for (in_project, rel) in files {
            let inventory = inventory_in(&home, in_project);
            assert_eq!(
                reason_for(&inventory.problems, rel).as_deref(),
                Some(odd.reason()),
                "{odd:?} at {rel}: {:?}",
                inventory.problems
            );
            let iskillo = open(&home);
            let scope = project(&home, in_project);
            let plugins = in_time(move || iskillo.plugins(scope));
            assert!(plugins.all().count() > 0, "{odd:?}: plugins still listed");
        }
    }
}

#[test]
fn a_project_settings_file_that_cant_be_read_is_never_written() {
    for odd in Odd::every() {
        let home = FakeHome::machine();
        let local = format!("{ACME}/.claude/settings.local.json");
        odd.put(&home, &local);
        let iskillo = open(&home);
        let scope = project(&home, ACME);

        let planned = in_time(move || {
            iskillo
                .plan_turn("csv-wrangler", Harness::ClaudeCode, scope, false)
                .map_err(|e| e.to_string())
        });

        let refused = planned.expect_err("refused");
        assert!(refused.contains(odd.reason()), "{odd:?}: {refused}");
        assert!(
            !refused.contains("acme-fixture"),
            "no contents quoted: {refused}"
        );
    }
}

// A link to a file needs a privilege on Windows; the same through a linked
// folder (a junction there) runs on every OS below.
#[cfg(unix)]
#[test]
fn a_project_skill_md_linking_outside_the_project_is_not_read() {
    let home = FakeHome::machine();
    let private = home.write(
        "private/diary.md",
        "---\nname: diary\ndescription: private\n---\n",
    );
    let skill = home.join(&format!("{ACME}/.claude/skills/diary"));
    fs::create_dir_all(&skill).unwrap();
    std::os::unix::fs::symlink(&private, skill.join("SKILL.md")).unwrap();

    let inventory = inventory_in(&home, ACME);

    assert!(!inventory.all_skills().any(|item| item.name == "diary"));
    assert_eq!(
        reason_for(&inventory.problems, ".claude/skills/diary/SKILL.md").as_deref(),
        Some("it's a link to a place outside the project")
    );
}

#[cfg(unix)]
#[test]
fn project_settings_files_linking_outside_the_project_are_not_read() {
    let files = [
        (ACME, ".claude/settings.json"),
        (ACME, ".claude/settings.local.json"),
        (ACME, ".mcp.json"),
        (ACME, ".codex/config.toml"),
        (NOTES, "opencode.jsonc"),
    ];
    let home = FakeHome::machine();
    for (n, (in_project, rel)) in files.iter().enumerate() {
        // The same text, moved out of the Project, with a link left behind.
        let file = home.join(&format!("{in_project}/{rel}"));
        let outside = home.join(&format!("elsewhere/{n}"));
        fs::create_dir_all(outside.parent().unwrap()).unwrap();
        fs::rename(&file, &outside).unwrap();
        std::os::unix::fs::symlink(&outside, &file).unwrap();
    }

    for (in_project, rel) in files {
        let inventory = inventory_in(&home, in_project);
        assert_eq!(
            reason_for(&inventory.problems, rel).as_deref(),
            Some("it's a link to a place outside the project"),
            "{rel}: {:?}",
            inventory.problems
        );
    }
}

#[test]
fn a_project_settings_folder_linking_outside_the_project_is_not_read() {
    let home = FakeHome::machine();
    // notes-cli's .claude is the user's own (a junction on Windows).
    home.link_dir(&format!("{NOTES}/.claude"), LinkTarget::InHome(".claude"));

    let inventory = inventory_in(&home, NOTES);

    assert_eq!(
        reason_for(&inventory.problems, ".claude/settings.json").as_deref(),
        Some("it's a link to a place outside the project"),
        "{:?}",
        inventory.problems
    );
}

// --- Writing --------------------------------------------------------------------

/// Every file under `rel` with its bytes.
fn snapshot(home: &FakeHome, rel: &str) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(at: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let Ok(listing) = fs::read_dir(at) else {
            return;
        };
        for entry in listing.map(Result::unwrap) {
            let path = entry.path();
            if path.is_dir() && !iskillo_testkit::is_link(&path) {
                walk(&path, out);
            } else if path.is_file() {
                out.push((path.clone(), fs::read(&path).unwrap()));
            }
        }
    }
    let mut out = Vec::new();
    walk(&home.join(rel), &mut out);
    out.sort();
    out
}

fn plan_off(iskillo: &Iskillo, home: &FakeHome, rel: &str, harness: Harness) -> Plan {
    iskillo
        .plan_turn("csv-wrangler", harness, project(home, rel), false)
        .unwrap_or_else(|e| panic!("plans in {harness}: {e}"))
}

fn assert_outside(result: Result<impl std::fmt::Debug, WriteError>, file_end: &str) {
    match result {
        Err(WriteError::OutsideProject { file }) => {
            assert!(file.ends_with(&native(file_end)), "{file}");
        }
        other => panic!("not refused as outside the project: {other:?}"),
    }
}

#[test]
fn a_project_write_through_a_folder_linked_outside_is_refused_when_planning() {
    let home = FakeHome::machine();
    home.link_dir(&format!("{NOTES}/.claude"), LinkTarget::InHome(".claude"));
    let before = snapshot(&home, ".claude");
    let iskillo = open(&home);

    let refused = iskillo
        .plan_turn(
            "csv-wrangler",
            Harness::ClaudeCode,
            project(&home, NOTES),
            false,
        )
        .expect_err("refused when planning")
        .to_string();

    assert!(refused.contains("outside the project"), "{refused}");
    assert!(
        refused.contains(&native(".claude/settings.local.json")),
        "{refused}"
    );
    assert_eq!(snapshot(&home, ".claude"), before);
}

#[test]
fn a_folder_linked_outside_between_planning_and_applying_is_refused() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, &home, NOTES, Harness::ClaudeCode);
    home.link_dir(&format!("{NOTES}/.claude"), LinkTarget::InHome(".claude"));
    let before = snapshot(&home, ".claude");

    let refused = iskillo.apply(&plan);

    assert_outside(refused, ".claude/settings.local.json");
    assert_eq!(snapshot(&home, ".claude"), before);
}

#[test]
fn an_opencode_project_folder_linked_to_the_users_own_settings_is_never_written() {
    let home = FakeHome::machine();
    fs::remove_file(home.join(&format!("{NOTES}/opencode.jsonc"))).unwrap();
    home.link_dir(
        &format!("{NOTES}/.opencode"),
        LinkTarget::InHome(".config/opencode"),
    );
    let before = snapshot(&home, ".config/opencode");
    let iskillo = open(&home);
    let plan = iskillo.plan_turn_as(
        "csv-wrangler",
        Harness::OpenCode,
        project(&home, NOTES),
        false,
        iskillo_core::Sharing::SharedViaGit,
    );

    if let Ok(plan) = plan {
        assert_outside(iskillo.apply(&plan), ".opencode/opencode.jsonc");
    }
    assert_eq!(snapshot(&home, ".config/opencode"), before);
}

#[test]
fn undo_never_writes_through_a_folder_linked_outside_the_project() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, &home, NOTES, Harness::ClaudeCode);
    let entry = iskillo.apply(&plan).expect("applies");
    // The Project's .claude moves out, and a link to it takes its place.
    fs::rename(
        home.join(&format!("{NOTES}/.claude")),
        home.join("elsewhere-claude"),
    )
    .unwrap();
    home.link_dir(
        &format!("{NOTES}/.claude"),
        LinkTarget::InHome("elsewhere-claude"),
    );
    let before = snapshot(&home, "elsewhere-claude");

    let refused = iskillo.undo(entry.id);

    assert_outside(refused, ".claude/settings.local.json");
    assert_eq!(snapshot(&home, "elsewhere-claude"), before);
}

#[cfg(unix)]
#[test]
fn a_project_settings_file_linking_to_the_users_own_is_never_written() {
    let home = FakeHome::machine();
    let user = home.join(".claude/settings.json");
    let local = home.join(&format!("{ACME}/.claude/settings.local.json"));
    fs::remove_file(&local).unwrap();
    std::os::unix::fs::symlink(&user, &local).unwrap();
    let user_before = fs::read(&user).unwrap();
    let iskillo = open(&home);

    let inventory = inventory_in(&home, ACME);
    assert_eq!(
        reason_for(&inventory.problems, ".claude/settings.local.json").as_deref(),
        Some("it's a link to a place outside the project")
    );
    match iskillo.plan_turn(
        "csv-wrangler",
        Harness::ClaudeCode,
        project(&home, ACME),
        false,
    ) {
        Ok(plan) => assert_outside(iskillo.apply(&plan), ".claude/settings.local.json"),
        Err(refused) => assert!(
            refused.to_string().contains("outside the project"),
            "{refused}"
        ),
    }
    assert_eq!(fs::read(&user).unwrap(), user_before);
}

#[cfg(unix)]
#[test]
fn undo_never_writes_through_a_file_linked_outside_the_project() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = plan_off(&iskillo, &home, ACME, Harness::ClaudeCode);
    let entry = iskillo.apply(&plan).expect("applies");
    let local = home.join(&format!("{ACME}/.claude/settings.local.json"));
    let elsewhere = home.join("elsewhere.json");
    fs::rename(&local, &elsewhere).unwrap();
    std::os::unix::fs::symlink(&elsewhere, &local).unwrap();
    let before = fs::read(&elsewhere).unwrap();

    let refused = iskillo.undo(entry.id);

    assert_outside(refused, ".claude/settings.local.json");
    assert_eq!(fs::read(&elsewhere).unwrap(), before);
}

#[cfg(unix)]
#[test]
fn a_link_that_stays_inside_the_project_is_still_written_through() {
    let home = FakeHome::machine();
    let local = home.join(&format!("{ACME}/.claude/settings.local.json"));
    let kept = home.join(&format!("{ACME}/config/claude-local.json"));
    fs::create_dir_all(kept.parent().unwrap()).unwrap();
    fs::rename(&local, &kept).unwrap();
    std::os::unix::fs::symlink(&kept, &local).unwrap();
    let iskillo = open(&home);

    let plan = plan_off(&iskillo, &home, ACME, Harness::ClaudeCode);
    iskillo.apply(&plan).expect("applies");

    assert!(
        fs::symlink_metadata(&local).unwrap().is_symlink(),
        "the link stays"
    );
    assert!(fs::read_to_string(&kept).unwrap().contains("csv-wrangler"));
}

// --- The `.git` file ------------------------------------------------------------

/// A Project folder with `.git` set up by `put`, listed as a Project.
fn git_project(home: &FakeHome, put: impl FnOnce(&Path)) -> PathBuf {
    let folder = home.join("code/odd-git");
    fs::create_dir_all(&folder).unwrap();
    fs::write(folder.join("README.md"), "# odd\n").unwrap();
    put(&folder.join(".git"));
    folder
}

#[test]
fn a_git_file_that_cant_be_read_never_hangs_listing_or_planning() {
    for odd in Odd::every() {
        let home = FakeHome::machine();
        let folder = git_project(&home, |_| {});
        odd.put(&home, "code/odd-git/.git");
        let iskillo = open(&home);
        iskillo.add_project(&folder).expect("adds");

        let (listed, planned) = in_time(move || {
            let listed = iskillo.projects().projects.len();
            let planned = iskillo
                .plan_turn(
                    "csv-wrangler",
                    Harness::ClaudeCode,
                    Scope::Project(folder),
                    false,
                )
                .map(|_| ())
                .map_err(|e| e.to_string());
            (listed, planned)
        });

        assert!(listed > 0, "{odd:?}");
        if let Err(refused) = planned {
            assert!(refused.contains(".git"), "{odd:?}: {refused}");
        }
    }
}

#[test]
fn a_git_file_naming_another_repos_git_folder_is_not_followed() {
    for rel in [".git", ".git/worktrees/fix-login"] {
        let home = FakeHome::machine();
        let named = home.join(&format!("{ACME}/{rel}"));
        let folder = git_project(&home, |dot_git| {
            fs::write(dot_git, format!("gitdir: {}\n", named.display())).unwrap();
        });
        let exclude = home.join(&format!("{ACME}/.git/info/exclude"));
        let exclude_before = fs::read(&exclude).unwrap();
        let iskillo = open(&home);
        iskillo.add_project(&folder).expect("adds");

        let projects = iskillo.projects();
        let planned = iskillo.plan_turn(
            "csv-wrangler",
            Harness::ClaudeCode,
            Scope::Project(folder.clone()),
            false,
        );

        let acme = projects
            .projects
            .iter()
            .find(|p| p.folder.path.ends_with("acme-web"))
            .expect("acme-web listed");
        assert!(
            !acme
                .worktrees
                .iter()
                .any(|w| w.folder.path.ends_with("odd-git")),
            "{named:?}: not a worktree of acme-web"
        );
        match planned {
            Ok(plan) => {
                let _ = iskillo.apply(&plan);
            }
            Err(refused) => assert!(
                refused.to_string().contains("outside the project"),
                "{refused}"
            ),
        }
        assert_eq!(fs::read(&exclude).unwrap(), exclude_before, "{named:?}");
        // Nothing of the Project's lands in acme-web.
        assert!(
            !fs::read_to_string(home.join(&format!("{ACME}/.claude/settings.local.json")))
                .unwrap()
                .contains("csv-wrangler")
        );
    }
}

// --- Review: git folders someone else made, and plain files ----------------------

/// How a Project's `.git` file is forged to name a git folder next to it.
#[derive(Debug, Clone, Copy)]
enum Forged {
    /// A submodule's: `core.worktree` leads back.
    Submodule,
    /// A linked worktree's: its `gitdir` file leads back.
    Worktree,
}

/// `code/super/sub`, whose `.git` names a git folder that passes for one git
/// made; `exclude_at(common)` puts that repo's exclude list in place.
fn forged(home: &FakeHome, how: Forged, exclude_at: impl FnOnce(&Path)) -> PathBuf {
    let sup = home.join("code/super");
    let sub = sup.join("sub");
    fs::create_dir_all(&sub).unwrap();
    let common = match how {
        Forged::Submodule => sup.join("evilgit"),
        Forged::Worktree => sup.join(".git"),
    };
    fs::create_dir_all(common.join("objects")).unwrap();
    fs::create_dir_all(common.join("refs/heads")).unwrap();
    fs::write(common.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    match how {
        Forged::Submodule => {
            fs::write(common.join("config"), "[core]\n\tworktree = ../sub\n").unwrap();
            fs::write(sub.join(".git"), "gitdir: ../evilgit\n").unwrap();
        }
        Forged::Worktree => {
            let git_dir = common.join("worktrees").join("sub");
            fs::create_dir_all(&git_dir).unwrap();
            fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
            fs::write(git_dir.join("commondir"), "../..\n").unwrap();
            fs::write(
                git_dir.join("gitdir"),
                format!("{}\n", sub.join(".git").display()),
            )
            .unwrap();
            fs::write(sub.join(".git"), format!("gitdir: {}\n", git_dir.display())).unwrap();
        }
    }
    exclude_at(&common);
    sub
}

/// Turns csv-wrangler off just for me in `sub`, applying it if it plans.
fn try_just_me(home: &FakeHome, sub: &Path) {
    let iskillo = open(home);
    iskillo.add_project(sub).expect("adds");
    if let Ok(plan) = iskillo.plan_turn(
        "csv-wrangler",
        Harness::ClaudeCode,
        Scope::Project(sub.to_path_buf()),
        false,
    ) {
        let _ = iskillo.apply(&plan);
    }
}

#[test]
fn a_forged_git_folder_never_gets_its_exclude_line_through_a_linked_folder() {
    for how in [Forged::Submodule, Forged::Worktree] {
        let home = FakeHome::machine();
        let victim = home.write("private/info/exclude", "keep\n");
        let sub = forged(&home, how, |common| {
            let rel = common.strip_prefix(home.path()).unwrap().join("info");
            let rel = rel.to_string_lossy().replace('\\', "/");
            home.link_dir(&rel, LinkTarget::InHome("private/info"));
        });

        try_just_me(&home, &sub);

        assert_eq!(fs::read_to_string(&victim).unwrap(), "keep\n", "{how:?}");
    }
}

#[cfg(unix)]
#[test]
fn a_forged_git_folder_never_gets_its_exclude_line_through_a_linked_file() {
    for how in [Forged::Submodule, Forged::Worktree] {
        let home = FakeHome::machine();
        let victim = home.write("private/victim.txt", "keep\n");
        let sub = forged(&home, how, |common| {
            fs::create_dir_all(common.join("info")).unwrap();
            std::os::unix::fs::symlink(&victim, common.join("info/exclude")).unwrap();
        });

        try_just_me(&home, &sub);

        assert_eq!(fs::read_to_string(&victim).unwrap(), "keep\n", "{how:?}");
    }
}

#[test]
fn a_plain_file_in_a_skills_folder_is_passed_over() {
    let home = FakeHome::machine();
    home.write(".claude/skills/README.md", "# my skills\n");
    home.write(
        &format!("{ACME}/.claude/skills/README.md"),
        "# team skills\n",
    );

    for scope in [Scope::Global, project(&home, ACME)] {
        let iskillo = open(&home);
        let inventory = in_time(move || iskillo.inventory(scope));
        assert!(
            !inventory.problems.iter().any(|p| matches!(
                p,
                Problem::UnreadableFile { file, .. }
                    if file.path.to_string_lossy().contains("README.md")
            )),
            "{:?}",
            inventory.problems
        );
    }
}

/// What acme-web holds that a forged git folder could reach: its exclude
/// list and its Just-me settings.
fn acme_files(home: &FakeHome) -> Vec<(PathBuf, Vec<u8>)> {
    [".git/info/exclude", ".claude/settings.local.json"]
        .iter()
        .map(|rel| {
            let path = home.join(&format!("{ACME}/{rel}"));
            let bytes = fs::read(&path).unwrap();
            (path, bytes)
        })
        .collect()
}

#[test]
fn a_forged_submodule_whose_commondir_names_another_repo_never_reaches_it() {
    let home = FakeHome::machine();
    let sub = forged(&home, Forged::Submodule, |common| {
        let acme_git = home.join(&format!("{ACME}/.git"));
        fs::write(
            common.join("commondir"),
            format!("{}\n", acme_git.display()),
        )
        .unwrap();
    });
    let before = acme_files(&home);

    try_just_me(&home, &sub);

    assert_eq!(acme_files(&home), before);
    let projects = open(&home).projects();
    assert!(
        !projects
            .projects
            .iter()
            .flat_map(|p| &p.worktrees)
            .any(|w| w.folder.path.ends_with("sub")),
        "not a worktree of anything"
    );
}

#[test]
fn a_forged_worktree_whose_commondir_names_another_repo_never_reaches_it() {
    let home = FakeHome::machine();
    let sub = home.join("code/super/sub");
    let git_dir = home.join("code/super/evil/worktrees/sub");
    fs::create_dir_all(&sub).unwrap();
    fs::create_dir_all(&git_dir).unwrap();
    fs::write(git_dir.join("HEAD"), "ref: refs/heads/main\n").unwrap();
    fs::write(
        git_dir.join("commondir"),
        format!("{}\n", home.join(&format!("{ACME}/.git")).display()),
    )
    .unwrap();
    fs::write(
        git_dir.join("gitdir"),
        format!("{}\n", sub.join(".git").display()),
    )
    .unwrap();
    fs::write(sub.join(".git"), format!("gitdir: {}\n", git_dir.display())).unwrap();
    let before = acme_files(&home);

    try_just_me(&home, &sub);

    assert_eq!(acme_files(&home), before);
}
