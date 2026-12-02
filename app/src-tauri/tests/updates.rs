//! The launch-time update check: skipped when switched off in Settings,
//! quiet when there's no release feed yet (or no network), and only ever a
//! version number when there's something newer. No real feed is asked: a
//! fake answers in its place.

use iskillo_app_lib::updates::{UpdateFeed, UpdateStatus, Updates};
use iskillo_core::{Environment, Iskillo, Settings};
use iskillo_testkit::FakeHome;
use serde_json::json;
use std::sync::atomic::{AtomicUsize, Ordering};

/// A release feed that answers `answer` and counts how often it was asked.
struct FakeFeed {
    answer: Result<Option<String>, String>,
    asked: AtomicUsize,
}

impl FakeFeed {
    fn answering(answer: Result<Option<&str>, &str>) -> FakeFeed {
        FakeFeed {
            answer: answer.map(|v| v.map(str::to_owned)).map_err(str::to_owned),
            asked: AtomicUsize::new(0),
        }
    }

    fn times_asked(&self) -> usize {
        self.asked.load(Ordering::SeqCst)
    }
}

impl UpdateFeed for FakeFeed {
    fn newer_version(&self) -> Result<Option<String>, String> {
        self.asked.fetch_add(1, Ordering::SeqCst);
        self.answer.clone()
    }
}

fn iskillo_with(home: &FakeHome, check_for_updates: bool) -> Iskillo {
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).unwrap();
    iskillo
        .save_settings(&Settings {
            check_for_updates,
            ..Settings::default()
        })
        .unwrap();
    iskillo
}

#[test]
fn before_the_check_finishes_the_status_is_checking() {
    assert_eq!(Updates::default().status(), UpdateStatus::Checking);
}

#[test]
fn when_switched_off_the_feed_is_never_asked() {
    let home = FakeHome::empty();
    let iskillo = iskillo_with(&home, false);
    let feed = FakeFeed::answering(Ok(Some("9.9.9")));
    let updates = Updates::default();

    updates.check_on_launch(Some(&iskillo), &feed);

    assert_eq!(feed.times_asked(), 0);
    assert_eq!(updates.status(), UpdateStatus::Off);
}

#[test]
fn a_newer_release_is_reported_with_its_version_only() {
    let home = FakeHome::empty();
    let iskillo = iskillo_with(&home, true);
    let feed = FakeFeed::answering(Ok(Some("0.2.0")));
    let updates = Updates::default();

    updates.check_on_launch(Some(&iskillo), &feed);

    assert_eq!(feed.times_asked(), 1);
    assert_eq!(
        serde_json::to_value(updates.status()).unwrap(),
        json!({ "state": "available", "version": "0.2.0" })
    );
}

#[test]
fn no_newer_release_reads_as_up_to_date() {
    let home = FakeHome::empty();
    let iskillo = iskillo_with(&home, true);
    let updates = Updates::default();

    updates.check_on_launch(Some(&iskillo), &FakeFeed::answering(Ok(None)));

    assert_eq!(
        serde_json::to_value(updates.status()).unwrap(),
        json!({ "state": "up-to-date" })
    );
}

#[test]
fn with_no_release_feed_yet_the_check_fails_quietly() {
    let home = FakeHome::empty();
    let iskillo = iskillo_with(&home, true);
    let feed = FakeFeed::answering(Err(
        "update endpoint did not respond with a successful status code",
    ));
    let updates = Updates::default();

    updates.check_on_launch(Some(&iskillo), &feed);

    assert_eq!(
        serde_json::to_value(updates.status()).unwrap(),
        json!({ "state": "unknown" }),
        "no error reaches the UI, only that it's not known"
    );
}

#[test]
fn with_no_settings_saved_the_check_runs_by_default() {
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).unwrap();
    let feed = FakeFeed::answering(Ok(None));

    Updates::default().check_on_launch(Some(&iskillo), &feed);

    assert_eq!(feed.times_asked(), 1);
}
