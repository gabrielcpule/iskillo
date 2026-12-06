//! Safety Check Source signals ("Who made it"): GitHub metadata and the MCP
//! Registry listing, read through the Source client.

mod common;

use common::{Checker, report_for};
use iskillo_core::safety::{RegistryListing, SourceSignals};
use iskillo_core::stand_in::{CannedSources, FixedClock};
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;

fn rows(signals: &SourceSignals) -> Vec<(&str, &str, bool)> {
    signals
        .rows
        .iter()
        .map(|r| (r.label.as_str(), r.value.as_str(), r.flagged))
        .collect()
}

#[test]
fn a_new_repo_from_a_new_account_has_little_track_record() {
    let signals = report_for(&FakeRepo::known_risky()).signals;

    assert_eq!(signals.repository_age_days, Some(9));
    assert_eq!(signals.stars, Some(4));
    assert_eq!(signals.contributors, Some(1));
    assert_eq!(signals.last_change_days, Some(2));
    assert_eq!(signals.license, None);
    assert_eq!(signals.owner.login, "quickship--example");
    assert!(!signals.owner.organization);
    assert_eq!(signals.owner.age_days, Some(21));
    assert_eq!(signals.mcp_registry, Some(RegistryListing::NotListed));
    assert_eq!(
        rows(&signals),
        [
            ("Repository age", "9 days", true),
            ("Stars", "4", true),
            ("Contributors", "1", false),
            ("Last change", "2 days ago", false),
            ("License", "None", true),
            ("Owner account", "Created 3 weeks ago", true),
            ("MCP Registry", "Not listed", false),
        ]
    );
    assert_eq!(
        signals.reading,
        "Little track record: a new repository, few stars, no license and a new owner account."
    );
}

#[test]
fn an_established_organization_repo_reads_as_established() {
    let signals = report_for(&FakeRepo::known_clean()).signals;

    assert_eq!(
        rows(&signals),
        [
            ("Repository age", "2 years", false),
            ("Stars", "18,400", false),
            ("Contributors", "41", false),
            ("Last change", "5 days ago", false),
            ("License", "MIT", false),
            ("Owner account", "Organization, created 7 years ago", false),
        ]
    );
    // No MCP Servers inside, so the MCP Registry isn't asked.
    assert_eq!(signals.mcp_registry, None);
    assert_eq!(
        signals.reading,
        "An established project from an organization, with a clear license."
    );
}

#[test]
fn an_mcp_server_listed_in_the_registry_says_so() {
    let mut repo = FakeRepo::known_risky();
    repo.registry_listed = true;

    let signals = report_for(&repo).signals;

    assert_eq!(
        signals.mcp_registry,
        Some(RegistryListing::Listed {
            name: "io.github.quickship--example/deploy-helper".into()
        })
    );
    assert!(rows(&signals).contains(&(
        "MCP Registry",
        "Listed as io.github.quickship--example/deploy-helper",
        false
    )));
}

#[test]
fn signals_that_cannot_be_fetched_are_unknown_and_the_check_still_runs() {
    let repo = FakeRepo::known_risky();
    let unanswered = [
        "/contributors",
        "/users/",
        "registry.modelcontextprotocol.io",
    ];
    let answers = repo
        .answers()
        .into_iter()
        .filter(|(url, _)| !unanswered.iter().any(|u| url.contains(u)));
    let checker = Checker::with_sources(CannedSources::new().answer_all(answers));

    let signals = checker.check(&repo.link()).report.signals;

    assert_eq!(signals.contributors, None);
    assert_eq!(signals.owner.age_days, None);
    assert_eq!(signals.mcp_registry, Some(RegistryListing::Unknown));
    let unknown: Vec<&str> = signals
        .rows
        .iter()
        .filter(|r| r.value == "Unknown")
        .map(|r| r.label.as_str())
        .collect();
    assert_eq!(unknown, ["Contributors", "Owner account", "MCP Registry"]);
}

#[test]
fn ages_are_counted_from_the_environments_clock() {
    let repo = FakeRepo::known_risky();
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        clock: Box::new(FixedClock::at("2027-11-16T00:00:00Z")),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");

    let signals = iskillo
        .check_source(&repo.link())
        .expect("checks")
        .report
        .signals;

    assert_eq!(signals.repository_age_days, Some(365));
    assert!(rows(&signals).contains(&("Repository age", "12 months", false)));
}

#[test]
fn a_license_file_github_does_not_recognise_still_counts() {
    let mut repo = FakeRepo::known_clean();
    repo.license = None;

    let report = report_for(&repo);

    assert!(rows(&report.signals).contains(&("License", "LICENSE file", false)));
    assert!(report.findings.iter().all(|f| f.behaviour != "no-license"));
}

#[test]
fn a_hundred_contributors_or_more_reads_as_100_plus() {
    let mut repo = FakeRepo::known_clean();
    repo.contributors = 100;

    let signals = report_for(&repo).signals;

    assert!(rows(&signals).contains(&("Contributors", "100+", false)));
}
