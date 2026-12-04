//! No telemetry: iskillo talks only to the Sources it reads from (GitHub,
//! skills.sh, the MCP Registry, marketplaces on GitHub), and the real Source
//! client refuses every other host before connecting. Search adds no host:
//! skills.sh and the MCP Registry were already here, and the official plugin
//! marketplaces are files on `raw.githubusercontent.com`.

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{ALLOWED_HOSTS, Environment, HttpSources, Iskillo, SourceClient, SourceError};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;

fn host_of(url: &str) -> &str {
    let rest = url.strip_prefix("https://").expect("only https");
    rest.split(['/', '?', '#']).next().unwrap()
}

#[test]
fn the_allowed_hosts_are_exactly_the_sources_iskillo_reads() {
    let mut hosts = ALLOWED_HOSTS.to_vec();
    hosts.sort();
    assert_eq!(
        hosts,
        [
            "api.github.com",
            "codeload.github.com",
            "github.com",
            "raw.githubusercontent.com",
            "registry.modelcontextprotocol.io",
            "skills.sh",
        ]
    );
}

#[test]
fn the_real_source_client_refuses_any_other_host_without_connecting() {
    let sources = HttpSources::new();
    for url in [
        "https://telemetry.example.com/t",
        "https://skills.sh.example.com/api/search",
        "https://api.github.com.example.com/repos/a/b",
        "https://api.github.com@example.com/repos/a/b",
        "https://skills.sh:8443/tele/t",
        "http://api.github.com/repos/a/b",
        "https://evil.skills.sh/",
        "https://localhost/",
    ] {
        match sources.get(url) {
            Err(SourceError::NotAllowed { url: refused }) => assert_eq!(refused, url),
            other => panic!("{url} wasn't refused: {other:?}"),
        }
    }
}

#[test]
fn a_whole_safety_check_asks_only_allowed_hosts() {
    let home = FakeHome::empty();
    for repo in [FakeRepo::known_risky(), FakeRepo::known_clean()] {
        let sources = CannedSources::new().answer_all(repo.answers());
        let iskillo = Iskillo::new(Environment {
            sources: Box::new(sources.clone()),
            ..Environment::stand_in(home.path())
        })
        .unwrap();

        iskillo.check_source(&repo.link()).expect("checks");

        let asked = sources.requested();
        assert!(
            !asked.is_empty(),
            "the check went through the Source client"
        );
        for url in &asked {
            assert!(
                ALLOWED_HOSTS.contains(&host_of(url)),
                "{url} is not on an allowed host"
            );
        }
    }
}

#[test]
fn source_requests_carry_no_user_paths() {
    let home = FakeHome::machine();
    let repo = FakeRepo::known_risky();
    let sources = CannedSources::new().answer_all(repo.answers());
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(sources.clone()),
        ..Environment::stand_in(home.path())
    })
    .unwrap();

    iskillo.check_source(&repo.link()).expect("checks");

    let home_path = home.path().to_string_lossy().to_string();
    for url in sources.requested() {
        assert!(!url.contains(&home_path), "{url} names the home folder");
    }
}

#[test]
fn a_whole_item_update_check_asks_only_allowed_hosts() {
    let home = FakeHome::machine();
    // Offline: every Source the check would ask is recorded, none answers.
    let sources = CannedSources::new();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(sources.clone()),
        ..Environment::stand_in(home.path())
    })
    .unwrap();

    iskillo.check_item_updates().expect("checks");

    let asked = sources.requested();
    assert!(
        !asked.is_empty(),
        "the check went through the Source client"
    );
    let home_path = home.path().to_string_lossy().to_string();
    for url in &asked {
        assert!(
            ALLOWED_HOSTS.contains(&host_of(url)),
            "{url} is not on an allowed host"
        );
        assert!(!url.contains(&home_path), "{url} names the home folder");
    }
}

#[test]
fn a_whole_search_asks_only_allowed_hosts_and_never_skills_sh_telemetry() {
    let home = FakeHome::machine();
    let sources = CannedSources::new().answer_all(iskillo_testkit::catalogs::answers());
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(sources.clone()),
        ..Environment::stand_in(home.path())
    })
    .unwrap();

    iskillo.search(iskillo_testkit::catalogs::QUERY);

    let asked = sources.requested();
    assert!(
        !asked.is_empty(),
        "the search went through the Source client"
    );
    for url in &asked {
        assert!(
            ALLOWED_HOSTS.contains(&host_of(url)),
            "{url} is not on an allowed host"
        );
        // The skills CLI's telemetry (`skills.sh/tele/t`, what DO_NOT_TRACK
        // turns off there) is never called.
        assert!(!url.contains("/tele"), "{url} is telemetry");
    }
}
