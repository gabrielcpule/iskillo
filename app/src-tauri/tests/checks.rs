//! The Safety Check commands' state: a check keeps its checked copy alive
//! under an id (Install and Explain this work from it later), "View all
//! files" reads only from inside that copy, and failures reach the UI as
//! kinds it can word.

use iskillo_app_lib::checks::{CheckFailure, Checks, KEPT_CHECKS, ReadFailure};
use iskillo_core::safety::FileContents;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, Iskillo, SourceClient, SourceError};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use serde_json::json;

struct App {
    _home: FakeHome,
    iskillo: Iskillo,
    checks: Checks,
}

fn app_with(sources: impl SourceClient + 'static) -> App {
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(sources),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    App {
        _home: home,
        iskillo,
        checks: Checks::default(),
    }
}

fn app_serving(repos: &[FakeRepo]) -> App {
    app_with(
        repos
            .iter()
            .fold(CannedSources::new(), |s, r| s.answer_all(r.answers())),
    )
}

#[test]
fn a_check_returns_the_report_the_file_list_and_an_id() {
    let repo = FakeRepo::known_risky();
    let app = app_serving(std::slice::from_ref(&repo));

    let result = app.checks.run(&app.iskillo, &repo.link()).expect("checks");

    assert_eq!(result.report.source.commit, repo.sha);
    assert!(result.files.contains(&"hooks/hooks.json".to_string()));
    assert_eq!(result.files.len(), repo.files.len());
    assert!(!result.id.is_empty());
}

#[test]
fn the_checked_copy_stays_alive_under_its_id() {
    let repo = FakeRepo::known_risky();
    let app = app_serving(std::slice::from_ref(&repo));

    let result = app.checks.run(&app.iskillo, &repo.link()).expect("checks");

    let folder = app
        .checks
        .with_copy(&result.id, |copy| {
            assert_eq!(copy.commit(), repo.sha);
            copy.path().to_path_buf()
        })
        .expect("the copy is kept");
    assert!(folder.join("hooks/hooks.json").is_file());
    assert!(matches!(
        app.checks.read_file(&result.id, "hooks/hooks.json"),
        Ok(FileContents::Text { .. })
    ));
}

#[test]
fn each_check_gets_its_own_id_and_copy() {
    let (risky, clean) = (FakeRepo::known_risky(), FakeRepo::known_clean());
    let app = app_serving(&[risky.clone(), clean.clone()]);

    let first = app.checks.run(&app.iskillo, &risky.link()).unwrap();
    let second = app.checks.run(&app.iskillo, &clean.link()).unwrap();

    assert_ne!(first.id, second.id);
    assert_eq!(
        app.checks.with_copy(&first.id, |c| c.commit().to_string()),
        Some(risky.sha)
    );
    assert_eq!(
        app.checks.with_copy(&second.id, |c| c.commit().to_string()),
        Some(clean.sha)
    );
}

#[test]
fn only_the_most_recent_checks_are_kept() {
    let repo = FakeRepo::known_clean();
    let app = app_serving(std::slice::from_ref(&repo));
    let first = app.checks.run(&app.iskillo, &repo.link()).unwrap();
    let folder = app
        .checks
        .with_copy(&first.id, |c| c.path().to_path_buf())
        .unwrap();

    let mut last = String::new();
    for _ in 0..KEPT_CHECKS {
        last = app.checks.run(&app.iskillo, &repo.link()).unwrap().id;
    }

    assert!(app.checks.with_copy(&first.id, |_| ()).is_none());
    assert!(!folder.exists(), "a dropped check deletes its folder");
    assert!(app.checks.with_copy(&last, |_| ()).is_some());
    assert!(matches!(
        app.checks.read_file(&first.id, "LICENSE"),
        Err(ReadFailure::UnknownCheck)
    ));
}

#[test]
fn reading_a_file_refuses_paths_outside_the_copy() {
    let repo = FakeRepo::known_risky();
    let app = app_serving(std::slice::from_ref(&repo));
    let result = app
        .checks
        .run(&app.iskillo, &format!("{}/tree/main/hooks", repo.link()))
        .unwrap();

    for path in [
        "../.claude-plugin/plugin.json",
        "/etc/passwd",
        "C:\\Windows\\win.ini",
    ] {
        let refused = app.checks.read_file(&result.id, path);
        assert!(
            matches!(refused, Err(ReadFailure::OutsideCopy)),
            "{path}: {refused:?}"
        );
    }
    assert_eq!(
        serde_json::to_value(ReadFailure::OutsideCopy).unwrap(),
        json!({ "kind": "outside-copy" })
    );
}

#[test]
fn a_file_that_isnt_there_is_not_found() {
    let repo = FakeRepo::known_clean();
    let app = app_serving(std::slice::from_ref(&repo));
    let result = app.checks.run(&app.iskillo, &repo.link()).unwrap();

    assert!(matches!(
        app.checks.read_file(&result.id, "nope.txt"),
        Err(ReadFailure::NotFound)
    ));
}

// --- Failures, as the UI receives them --------------------------------------

struct NothingThere;

impl SourceClient for NothingThere {
    fn get(&self, url: &str) -> Result<Vec<u8>, SourceError> {
        Err(SourceError::NotFound { url: url.into() })
    }
}

/// Serves the given repositories and answers "not found" for anything else,
/// as GitHub does for a missing branch.
struct OnlyThese(CannedSources);

impl SourceClient for OnlyThese {
    fn get(&self, url: &str) -> Result<Vec<u8>, SourceError> {
        self.0
            .get(url)
            .map_err(|_| SourceError::NotFound { url: url.into() })
    }
}

fn failure_json(app: &App, link: &str) -> serde_json::Value {
    let failure: CheckFailure = app.checks.run(&app.iskillo, link).expect_err("fails");
    serde_json::to_value(failure).unwrap()
}

#[test]
fn a_link_that_isnt_github_fails_as_not_a_github_link() {
    let app = app_serving(&[]);

    assert_eq!(
        failure_json(&app, "https://gitlab.com/acme/tools"),
        json!({ "kind": "not-a-github-link", "link": "https://gitlab.com/acme/tools" })
    );
}

#[test]
fn a_missing_repository_fails_as_repository_not_found() {
    let app = app_with(NothingThere);

    assert_eq!(
        failure_json(&app, "https://github.com/acme/secret-stuff"),
        json!({ "kind": "repository-not-found", "repository": "acme/secret-stuff" })
    );
}

#[test]
fn a_missing_branch_fails_as_reference_not_found() {
    let repo = FakeRepo::known_clean();
    let app = app_with(OnlyThese(CannedSources::new().answer_all(repo.answers())));

    assert_eq!(
        failure_json(&app, &format!("{}/tree/no-such-branch", repo.link())),
        json!({
            "kind": "reference-not-found",
            "repository": "brightline-labs/agent-skills",
            "reference": "no-such-branch"
        })
    );
}

#[test]
fn an_unreachable_github_fails_as_a_network_error() {
    let app = app_serving(&[]);

    let failure = failure_json(&app, "https://github.com/acme/tools");

    assert_eq!(failure["kind"], "network");
    assert!(
        failure["message"]
            .as_str()
            .unwrap()
            .contains("api.github.com")
    );
}
