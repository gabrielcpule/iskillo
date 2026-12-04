//! However a change stops, a Just-me value is never where git would offer it:
//! the line in git's exclude list is there before the value lands, and goes
//! only after it. Each change (and each Undo) is stopped dead before every
//! write it makes, and `git` itself is asked.

use super::{apply_watched, plan_undo};
use crate::stand_in::CannedSources;
use crate::{Environment, Harness, InstallChoices, Iskillo, Plan, SafetyCheck, Scope};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

const PROJECT: &str = "code/team-app";
pub(super) const LOCAL: &str = ".claude/settings.local.json";
const MCP_JSON: &str = r#"{ "mcpServers": { "team-search": { "type": "http", "url": "https://search.example/mcp" } } }
"#;

pub(super) struct Setup {
    pub(super) home: FakeHome,
    pub(super) iskillo: Iskillo,
    check: SafetyCheck,
    pub(super) dir: PathBuf,
}

/// The machine with a fresh repo as a Project, and a checked Skill.
pub(super) fn setup() -> Setup {
    let home = FakeHome::machine();
    let source = FakeRepo::known_clean();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(source.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let check = iskillo.check_source(&source.link()).expect("checks");
    let dir = home.join(PROJECT);
    home.write(&format!("{PROJECT}/.mcp.json"), MCP_JSON);
    for args in [
        &["init", "-q"][..],
        &["add", "."],
        &["commit", "-q", "-m", "first"],
    ] {
        let status = home.git(&dir, args).status().expect("git runs");
        assert!(status.success(), "git {args:?}");
    }
    Setup {
        home,
        iskillo,
        check,
        dir,
    }
}

/// What git would offer to commit in the Project.
pub(super) fn offered(setup: &Setup) -> String {
    let output = setup
        .home
        .git(
            &setup.dir,
            &["status", "--porcelain", "--untracked-files=all"],
        )
        .env("GIT_OPTIONAL_LOCKS", "0")
        .output()
        .expect("git runs");
    assert!(output.status.success());
    String::from_utf8_lossy(&output.stdout).into_owned()
}

/// Every file and link under the home with its bytes, leaving out iskillo's
/// own data.
pub(super) fn files(setup: &Setup) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(at: &Path, skip: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        for entry in fs::read_dir(at).unwrap().map(Result::unwrap) {
            let path = entry.path();
            if path == skip {
                continue;
            }
            if path.is_dir() && !iskillo_testkit::is_link(&path) {
                walk(&path, skip, out);
            } else {
                let bytes = fs::read(&path).unwrap_or_default();
                out.push((path, bytes));
            }
        }
    }
    let mut out = Vec::new();
    walk(setup.home.path(), setup.iskillo.data_dir(), &mut out);
    out.sort();
    out
}

/// Applies `plan`, stopping dead right before write `stop` (from 0). Whether
/// it got that far.
pub(super) fn stop_at(setup: &Setup, plan: &Plan, stop: usize) -> bool {
    let mut writes = 0;
    let mut before_write = || {
        if writes == stop {
            // Unwinds without the panic message a failing test prints.
            std::panic::resume_unwind(Box::new("crash"));
        }
        writes += 1;
    };
    let applied = catch_unwind(AssertUnwindSafe(|| {
        apply_watched(
            setup.iskillo.data_dir(),
            setup.iskillo.home(),
            "now".to_owned(),
            plan,
            &mut before_write,
        )
        .expect("applies")
    }));
    applied.is_err()
}

pub(super) type MakePlan = fn(&Setup) -> Plan;

fn project(setup: &Setup) -> Scope {
    Scope::Project(setup.dir.clone())
}

fn install(setup: &Setup) -> Plan {
    setup
        .iskillo
        .plan_install(
            &setup.check.copy,
            &InstallChoices {
                project: Some(setup.dir.clone()),
                turn_on: true,
                ..InstallChoices::default()
            },
        )
        .expect("plans")
        .plan
}

fn skill_off(setup: &Setup) -> Plan {
    setup
        .iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, project(setup), false)
        .expect("plans")
}

fn plugin_off(setup: &Setup) -> Plan {
    setup
        .iskillo
        .plan_turn_plugin(
            "commit-helper@acme-tools",
            Harness::ClaudeCode,
            project(setup),
            false,
        )
        .expect("plans")
}

fn mcp_off(setup: &Setup) -> Plan {
    setup
        .iskillo
        .plan_mcp_turn("team-search", Harness::ClaudeCode, project(setup), false)
        .expect("plans")
}

pub(super) const CHANGES: [(&str, MakePlan); 4] = [
    ("an install", install),
    ("a Skill turned off", skill_off),
    ("a Plugin turned off", plugin_off),
    ("an MCP Server turned off", mcp_off),
];

#[test]
fn a_change_that_stops_never_leaves_a_just_me_value_git_would_offer() {
    for (what, make) in CHANGES {
        let mut stopped = 0;
        for stop in 0..20 {
            let setup = setup();
            if !stop_at(&setup, &make(&setup), stop) {
                assert!(setup.dir.join(LOCAL).is_file(), "{what} writes it");
                break;
            }
            stopped += 1;
            assert_eq!(offered(&setup), "", "{what}, stopped before write {stop}");
        }
        assert!(stopped >= 3, "{what}: stopped at each write ({stopped})");
    }
}

#[test]
fn an_undo_that_stops_never_leaves_a_just_me_value_git_would_offer() {
    for (what, make) in CHANGES {
        let mut stopped = 0;
        for stop in 0..20 {
            let setup = setup();
            let entry = setup.iskillo.apply(&make(&setup)).expect("applies");
            let undo = setup.iskillo.plan_undo(entry.id).expect("plans the undo");
            if !stop_at(&setup, &undo, stop) {
                assert!(!setup.dir.join(LOCAL).exists(), "{what} is undone");
                break;
            }
            stopped += 1;
            assert_eq!(
                offered(&setup),
                "",
                "Undo of {what}, stopped before write {stop}"
            );
        }
        assert!(stopped >= 3, "{what}: stopped at each write ({stopped})");
    }
}

#[test]
fn undoing_an_install_that_stopped_puts_everything_back_and_never_leaks_on_the_way() {
    for stop in 0..20 {
        let before = setup();
        if !stop_at(&before, &install(&before), stop) {
            assert!(stop >= 8, "stopped at each write ({stop})");
            return;
        }
        // Its Undo, stopped before each of its own writes.
        for undo_stop in 0..20 {
            let setup = setup();
            let original = files(&setup);
            assert!(stop_at(&setup, &install(&setup), stop));
            let activity = setup.iskillo.activity().expect("reads Activity");
            assert!(activity[0].unfinished);
            let undo = setup
                .iskillo
                .plan_undo(activity[0].id)
                .expect("plans the undo");
            if !stop_at(&setup, &undo, undo_stop) {
                assert_eq!(files(&setup), original, "install stopped at {stop}");
                break;
            }
            assert_eq!(
                offered(&setup),
                "",
                "install stopped at {stop}, its Undo at {undo_stop}"
            );
        }
    }
}

#[test]
fn an_unfinished_installs_undo_takes_the_value_out_before_the_line() {
    let setup = setup();
    let plan = install(&setup);
    let local = setup.dir.join(LOCAL);
    let exclude = setup.dir.join(".git").join("info").join("exclude");
    // Stopped after its last file, before it was recorded as finished.
    let writes = plan.files.len() + plan.folders.len();
    assert!(stop_at(&setup, &plan, writes));
    assert!(local.is_file());
    let id = setup.iskillo.activity().expect("reads Activity")[0].id;

    let undo =
        plan_undo(setup.iskillo.data_dir(), setup.iskillo.home(), id).expect("plans the undo");

    let at = |path: &Path| undo.files.iter().position(|f| f.file.path == path);
    assert!(at(&local).expect("takes it out") < at(&exclude).expect("and the line"));
}
