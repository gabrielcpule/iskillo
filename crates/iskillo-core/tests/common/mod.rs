//! Shared helpers for the Safety Check tests.
#![allow(dead_code)]

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, Iskillo, SafetyCheck, SafetyReport};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;

/// The core over an empty home, with Sources that serve only the given
/// fake repositories.
pub struct Checker {
    _home: FakeHome,
    pub iskillo: Iskillo,
}

impl Checker {
    pub fn serving(repos: &[FakeRepo]) -> Checker {
        let sources = repos.iter().fold(CannedSources::new(), |sources, repo| {
            sources.answer_all(repo.answers())
        });
        Checker::with_sources(sources)
    }

    pub fn with_sources(sources: CannedSources) -> Checker {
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

    pub fn check(&self, link: &str) -> SafetyCheck {
        self.iskillo
            .check_source(link)
            .unwrap_or_else(|e| panic!("checking {link}: {e}"))
    }
}

/// Checks one fake repository by its link.
pub fn report_for(repo: &FakeRepo) -> SafetyReport {
    Checker::serving(std::slice::from_ref(repo))
        .check(&repo.link())
        .report
}
