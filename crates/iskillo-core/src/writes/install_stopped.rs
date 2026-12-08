//! Installing a Plugin or an MCP Server (#31) under the roll-back protocol:
//! every write the install makes (folders made, the checked folder copied,
//! the marketplace catalogue, each Harness's settings) is stopped dead
//! before each write and before the change is marked finished, and the Undo
//! of the entry left behind puts every file and folder back exactly. An Undo
//! that stops can be finished by undoing again.

use super::apply_watched;
use crate::stand_in::CannedSources;
use crate::{Environment, Harness, HarnessChoice, InstallChoices, Iskillo, Plan, SafetyCheck};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use std::fs;
use std::panic::{AssertUnwindSafe, catch_unwind};
use std::path::{Path, PathBuf};

fn claude_and_codex_plugin() -> FakeRepo {
    FakeRepo::new("acme", "meeting-notes")
        .file(
            ".claude-plugin/plugin.json",
            r#"{ "name": "meeting-notes", "version": "2.1.0" }"#,
        )
        .file("commands/summarize.md", "Summarize the meeting.\n")
}

fn opencode_plugin() -> FakeRepo {
    FakeRepo::new("acme", "tidy-tabs").file(
        "index.ts",
        "export default {\n  id: \"acme.tidy-tabs\",\n  server: async () => ({}),\n}\n",
    )
}

fn mcp_server() -> FakeRepo {
    FakeRepo::new("acme", "forecast-mcp")
        .file(
            "package.json",
            r#"{ "name": "@acme/forecast", "version": "1.0.0" }"#,
        )
        .file(
        "server.json",
        r#"{ "name": "io.github.acme/forecast", "packages": [ { "registryType": "npm", "identifier": "@acme/forecast", "version": "1.0.0", "environmentVariables": [ { "name": "FORECAST_KEY", "isSecret": true } ] } ] }"#,
    )
}

type MakeRepo = fn() -> FakeRepo;

/// Each install's shape: its repository, and whether it starts on.
const INSTALLS: [(&str, MakeRepo, bool); 3] = [
    (
        "a Plugin for Claude Code and Codex",
        claude_and_codex_plugin,
        true,
    ),
    ("an OpenCode Plugin kept off", opencode_plugin, false),
    ("an MCP Server kept off", mcp_server, false),
];

fn checked(repo: &FakeRepo) -> (FakeHome, Iskillo, SafetyCheck) {
    let home = FakeHome::builder().claude_code().codex().opencode().build();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let check = iskillo.check_source(&repo.link()).expect("checks");
    (home, iskillo, check)
}

fn plan(iskillo: &Iskillo, check: &SafetyCheck, turn_on: bool) -> Plan {
    let harnesses = Some(
        [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode]
            .into_iter()
            .filter(|&harness| turn_on || harness != Harness::ClaudeCode)
            .map(|harness| HarnessChoice {
                harness,
                sharing: None,
            })
            .collect(),
    );
    let mut choices = InstallChoices {
        turn_on,
        harnesses,
        ..InstallChoices::default()
    };
    // Only the Harnesses that can load it.
    let planned = iskillo.plan_install(&check.copy, &choices).or_else(|_| {
        choices.harnesses = None;
        iskillo.plan_install(&check.copy, &choices)
    });
    planned.expect("plans the install").plan
}

/// Everything under the home except iskillo's data folder: each file's
/// bytes, each empty folder.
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
            if skip.starts_with(&path) {
                walk(&path, skip, out);
                continue;
            }
            if iskillo_testkit::is_link(&path) {
                out.push((path, "<link>".to_owned()));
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

/// `now` is `before`, naming each path that differs.
fn same_as(now: Vec<(PathBuf, String)>, before: &[(PathBuf, String)], what: &str) {
    let differ: Vec<_> = now
        .iter()
        .filter(|entry| !before.contains(entry))
        .chain(before.iter().filter(|entry| !now.contains(entry)))
        .map(|(path, _)| path.display().to_string())
        .collect();
    assert!(differ.is_empty(), "{what}: these differ: {differ:#?}");
}

/// Applies `plan`, stopping dead right before write `stop` (from 0). Whether
/// it got that far.
fn stop_at(iskillo: &Iskillo, plan: &Plan, stop: usize) -> bool {
    let mut writes = 0;
    let mut before_write = || {
        if writes == stop {
            std::panic::resume_unwind(Box::new("crash"));
        }
        writes += 1;
    };
    catch_unwind(AssertUnwindSafe(|| {
        apply_watched(
            iskillo.data_dir(),
            iskillo.home(),
            "now".to_owned(),
            plan,
            &mut before_write,
        )
        .expect("applies")
    }))
    .is_err()
}

#[test]
fn an_install_that_stops_at_any_write_leaves_an_entry_whose_undo_puts_everything_back() {
    for (what, repo, turn_on) in INSTALLS {
        let repo = repo();
        let mut stopped = 0;
        for stop in 0..30 {
            let (home, iskillo, check) = checked(&repo);
            let before = snapshot(&home, iskillo.data_dir());
            let plan = plan(&iskillo, &check, turn_on);
            if !stop_at(&iskillo, &plan, stop) {
                break;
            }
            stopped += 1;

            let activity = iskillo.activity().expect("reads Activity");
            assert_eq!(activity.len(), 1, "{what}: stopped before write {stop}");
            assert!(activity[0].unfinished, "{what}: stopped before {stop}");
            let undone = iskillo.undo(activity[0].id);

            assert!(undone.is_ok(), "{what}: stopped before {stop}: {undone:?}");
            same_as(
                snapshot(&home, iskillo.data_dir()),
                &before,
                &format!("{what}: stopped before write {stop}"),
            );
        }
        assert!(stopped >= 2, "{what}: stopped at each write ({stopped})");
    }
}

#[test]
fn an_undo_of_an_install_that_stops_at_any_write_is_finished_by_undoing_again() {
    for (what, repo, turn_on) in INSTALLS {
        let repo = repo();
        let mut stopped = 0;
        for stop in 0..30 {
            let (home, iskillo, check) = checked(&repo);
            let before = snapshot(&home, iskillo.data_dir());
            let entry = iskillo
                .apply(&plan(&iskillo, &check, turn_on))
                .expect("applies");
            let undo = iskillo.plan_undo(entry.id).expect("plans the undo");
            if !stop_at(&iskillo, &undo, stop) {
                break;
            }
            stopped += 1;

            let undone = iskillo.undo(entry.id);

            assert!(
                undone.is_ok(),
                "{what}: Undo stopped before {stop}: {undone:?}"
            );
            same_as(
                snapshot(&home, iskillo.data_dir()),
                &before,
                &format!("{what}: Undo stopped before write {stop}"),
            );
        }
        assert!(stopped >= 2, "{what}: stopped at each write ({stopped})");
    }
}
