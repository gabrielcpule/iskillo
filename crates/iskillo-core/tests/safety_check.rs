//! The Safety Check: given a GitHub link, fetch that exact commit into an
//! isolated folder and report what's inside, what it can do and any warning
//! signs, without running anything.

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{CheckError, Environment, Iskillo, SafetyCheck};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;

struct Checker {
    _home: FakeHome,
    iskillo: Iskillo,
}

impl Checker {
    fn serving(repos: &[FakeRepo]) -> Checker {
        let sources = repos.iter().fold(CannedSources::new(), |sources, repo| {
            sources.answer_all(repo.answers())
        });
        Checker::with_sources(sources)
    }

    fn with_sources(sources: CannedSources) -> Checker {
        let home = FakeHome::empty();
        let iskillo = Iskillo::new(Environment {
            sources: Box::new(sources),
            ..Environment::stand_in(home.path())
        })
        .expect("opens");
        Checker {
            _home: home,
            iskillo,
        }
    }

    fn check(&self, link: &str) -> SafetyCheck {
        self.iskillo
            .check_source(link)
            .unwrap_or_else(|e| panic!("checking {link}: {e}"))
    }
}

#[test]
fn checks_the_commit_the_default_branch_points_to() {
    let repo = FakeRepo::known_clean();
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let check = checker.check(&repo.link());

    assert_eq!(check.report.source.commit, repo.sha);
    assert_eq!(
        check.report.source.repository,
        "brightline-labs/agent-skills"
    );
    let skills: Vec<&str> = check
        .report
        .inventory
        .skills
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(skills, ["web-design-guidelines"]);
}

// --- Pinning to one commit (ADR 0005) ----------------------------------------

#[test]
fn downloads_by_the_resolved_sha_never_by_branch_name() {
    let repo = FakeRepo::known_clean();
    // If the branch moved after we resolved it, a download by branch name
    // would get these risky files instead.
    let moved = FakeRepo::known_risky();
    let sources = CannedSources::new()
        .answer_all(repo.answers())
        .answer(repo.tarball_url("main"), moved.tarball());
    let checker = Checker::with_sources(sources);

    let check = checker.check(&format!("{}/tree/main", repo.link()));

    assert_eq!(check.report.source.reference, "main");
    assert_eq!(check.report.source.commit, repo.sha);
    assert_eq!(check.copy.commit(), repo.sha);
    assert!(
        check
            .copy
            .path()
            .join("skills/web-design-guidelines/SKILL.md")
            .is_file()
    );
    assert!(!check.copy.path().join("scripts/install.sh").exists());
}

#[test]
fn a_commit_link_checks_that_commit() {
    let repo = FakeRepo::known_clean();
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let check = checker.check(&format!("{}/commit/{}", repo.link(), repo.sha));

    assert_eq!(check.report.source.commit, repo.sha);
}

#[test]
fn refuses_a_download_that_is_not_the_resolved_commit() {
    let repo = FakeRepo::known_clean();
    let other =
        iskillo_testkit::github::tarball(&format!("agent-skills-{}", "0".repeat(40)), &repo.files);
    let sources = CannedSources::new()
        .answer_all(repo.answers())
        .answer(repo.tarball_url(&repo.sha), other);
    let checker = Checker::with_sources(sources);

    let result = checker.iskillo.check_source(&repo.link());

    assert!(
        matches!(result, Err(CheckError::BadAnswer { .. })),
        "got {result:?}"
    );
}

#[test]
fn a_folder_link_checks_only_that_folder() {
    let repo = FakeRepo::known_clean().file("skills/other/SKILL.md", "---\nname: other\n---\n");
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let check = checker.check(&format!(
        "{}/tree/main/skills/web-design-guidelines",
        repo.link()
    ));

    assert_eq!(
        check.report.source.subfolder.as_deref(),
        Some("skills/web-design-guidelines")
    );
    assert!(check.copy.path().join("SKILL.md").is_file());
    let skills: Vec<&str> = check
        .report
        .inventory
        .skills
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(skills, ["web-design-guidelines"]);
}

#[test]
fn refuses_links_that_are_not_github_repositories() {
    let checker = Checker::serving(&[FakeRepo::known_clean()]);

    for link in [
        "https://gitlab.com/brightline-labs/agent-skills",
        "https://github.com/brightline-labs",
        "https://github.com/brightline-labs/agent-skills/blob/main/README.md",
        "https://github.com/brightline-labs/agent-skills/tree/main/../../etc",
        "not a link",
    ] {
        let result = checker.iskillo.check_source(link);
        assert!(
            matches!(result, Err(CheckError::NotAGitHubLink(_))),
            "{link}: got {result:?}"
        );
    }
}

#[test]
fn the_checked_copy_is_deleted_when_dropped() {
    let repo = FakeRepo::known_clean();
    let checker = Checker::serving(std::slice::from_ref(&repo));
    let check = checker.check(&repo.link());
    let folder = check.copy.path().to_path_buf();
    assert!(folder.is_dir());

    drop(check);

    assert!(!folder.exists());
}
