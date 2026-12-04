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

/// Saves `check_for_updates` off, then spoils the settings file so it can't
/// be read: what the user chose is no longer known.
fn spoil_settings(home: &FakeHome, iskillo: &Iskillo) {
    let file = iskillo_core::Environment::stand_in(home.path())
        .data_dir
        .join("settings.json");
    let mut text = std::fs::read_to_string(&file).unwrap();
    text.push_str("}junk");
    std::fs::write(&file, text).unwrap();
    assert!(iskillo.settings().problem.is_some());
}

#[test]
fn with_unreadable_settings_the_feed_is_never_asked() {
    let home = FakeHome::empty();
    let iskillo = iskillo_with(&home, false);
    spoil_settings(&home, &iskillo);
    let feed = FakeFeed::answering(Ok(Some("9.9.9")));
    let updates = Updates::default();

    updates.check_on_launch(Some(&iskillo), &feed);

    assert_eq!(feed.times_asked(), 0, "fails closed");
    assert_eq!(updates.status(), UpdateStatus::Unknown);
}

// Item Updates (#49): checked at launch only when the same setting is on.

mod item_updates {
    use super::*;
    use iskillo_app_lib::updates::check_items_on_launch;
    use iskillo_core::stand_in::CannedSources;

    fn iskillo_over(home: &FakeHome, sources: &CannedSources, check_for_updates: bool) -> Iskillo {
        let iskillo = Iskillo::new(Environment {
            sources: Box::new(sources.clone()),
            ..Environment::stand_in(home.path())
        })
        .unwrap();
        iskillo
            .save_settings(&Settings {
                check_for_updates,
                ..Settings::default()
            })
            .unwrap();
        iskillo
    }

    #[test]
    fn switched_off_nothing_is_asked_at_launch() {
        let home = FakeHome::machine();
        let sources = CannedSources::new();
        let iskillo = iskillo_over(&home, &sources, false);

        assert_eq!(check_items_on_launch(&iskillo), None);

        assert_eq!(sources.requested(), Vec::<String>::new());
        assert_eq!(iskillo.item_updates(), None);
    }

    #[test]
    fn with_unreadable_settings_nothing_is_asked_at_launch() {
        let home = FakeHome::machine();
        let sources = CannedSources::new();
        let iskillo = iskillo_over(&home, &sources, false);
        spoil_settings(&home, &iskillo);

        assert_eq!(check_items_on_launch(&iskillo), None);

        assert_eq!(sources.requested(), Vec::<String>::new(), "fails closed");
    }

    #[test]
    fn a_recent_check_is_not_repeated_at_launch() {
        let home = FakeHome::machine();
        let sources = CannedSources::new();
        let iskillo = iskillo_over(&home, &sources, true);
        iskillo.check_item_updates().unwrap();
        let asked = sources.requested().len();

        assert_eq!(check_items_on_launch(&iskillo), None);

        assert_eq!(
            sources.requested().len(),
            asked,
            "GitHub's hourly limit is shared"
        );
    }

    #[test]
    fn switched_on_the_items_are_checked_and_kept_at_launch() {
        let home = FakeHome::machine();
        let sources = CannedSources::new();
        let iskillo = iskillo_over(&home, &sources, true);

        let checked = check_items_on_launch(&iskillo).expect("checked");

        assert!(!sources.requested().is_empty());
        assert_eq!(
            iskillo.item_updates().map(|kept| kept.checked_at),
            Some(checked.checked_at)
        );
    }
}
