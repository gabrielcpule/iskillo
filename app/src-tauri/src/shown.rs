//! The plans the app has shown, kept here (#79).
//!
//! A plan holds the whole text of every settings file it edits, and settings
//! hold secrets (an MCP Server's `env` and `headers`). So the webview never
//! gets one: it gets the plan as the core serializes it (each file by name
//! only, see `iskillo_core::plan`) with a number, [`Shown::shown`], and the
//! plan itself stays here under that number. To make the change, the UI
//! sends back only the number; the command takes the kept plan and hands it
//! to the core, which plans again and applies only if that's the same change
//! (`Plan::same_change_as`, `Iskillo::install`, `Iskillo::uninstall`),
//! exactly as when the UI sent the whole plan back.
//!
//! A number the app doesn't know (an old one, after [`MOST_KEPT`] later
//! plans, or after the app restarted) refuses the change as
//! `changed-since-shown`, so the UI shows the plan as it is now.

use iskillo_core::{InstallPlan, Plan, UninstallPlan};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Mutex;

/// How many shown plans are kept; the oldest goes first. A dialog shows one
/// at a time, and each new choice in it plans again.
pub const MOST_KEPT: usize = 32;

/// A plan as the webview gets it: its number, and the plan as the core
/// serializes it (no file's text, no value).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Shown<T> {
    /// Send this back to make exactly this change.
    pub shown: u64,
    #[serde(flatten)]
    pub plan: T,
}

/// A plan the app showed, with what it was for.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Kept {
    /// An Install, from the copy of check `check`.
    Install {
        check: String,
        plan: Box<InstallPlan>,
    },
    /// An Uninstall.
    Uninstall(Box<UninstallPlan>),
    /// A bulk Turn on / Turn off.
    Bulk(Plan),
}

/// The plans shown so far, by number.
#[derive(Debug, Default)]
pub struct ShownPlans {
    kept: Mutex<Inner>,
}

#[derive(Debug, Default)]
struct Inner {
    /// The last number given; numbers count up from 1 and are never reused.
    last: u64,
    kept: VecDeque<(u64, Kept)>,
}

impl ShownPlans {
    /// Keeps `plan` and returns its number.
    pub fn keep(&self, plan: Kept) -> u64 {
        let mut inner = self.lock();
        inner.last += 1;
        let number = inner.last;
        inner.kept.push_back((number, plan));
        while inner.kept.len() > MOST_KEPT {
            inner.kept.pop_front();
        }
        number
    }

    /// The plan shown as `number`, if it's still kept.
    pub fn get(&self, number: u64) -> Option<Kept> {
        self.lock()
            .kept
            .iter()
            .find(|(n, _)| *n == number)
            .map(|(_, plan)| plan.clone())
    }

    /// Forgets the plan shown as `number`, once its change is made.
    pub fn forget(&self, number: u64) {
        self.lock().kept.retain(|(n, _)| *n != number);
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Inner> {
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_plan_comes_back_by_its_number_until_it_is_forgotten() {
        let shown = ShownPlans::default();
        let first = shown.keep(Kept::Bulk(Plan::default()));
        let second = shown.keep(Kept::Bulk(Plan {
            summary: "second".to_owned(),
            ..Plan::default()
        }));

        assert_ne!(first, second);
        assert_eq!(shown.get(first), Some(Kept::Bulk(Plan::default())));
        shown.forget(first);
        assert_eq!(shown.get(first), None);
        assert!(shown.get(second).is_some());
        assert_eq!(shown.get(second + 1), None, "a number never given");
    }

    #[test]
    fn only_the_latest_plans_are_kept_and_numbers_are_never_reused() {
        let shown = ShownPlans::default();
        let numbers: Vec<u64> = (0..MOST_KEPT + 1)
            .map(|_| shown.keep(Kept::Bulk(Plan::default())))
            .collect();

        assert_eq!(shown.get(numbers[0]), None, "the oldest went");
        assert!(numbers[1..].iter().all(|&n| shown.get(n).is_some()));
        shown.forget(numbers[MOST_KEPT]);
        let next = shown.keep(Kept::Bulk(Plan::default()));
        assert!(!numbers.contains(&next));
    }

    #[test]
    fn the_webview_gets_the_number_beside_the_plans_own_fields() {
        let sent = serde_json::to_value(Shown {
            shown: 7,
            plan: Plan {
                summary: "Turn off x.".to_owned(),
                ..Plan::default()
            },
        })
        .unwrap();

        assert_eq!(sent["shown"], 7);
        assert_eq!(sent["summary"], "Turn off x.");
    }
}
