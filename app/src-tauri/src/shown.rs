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
//! Plans hold whole settings files (`~/.claude.json` can be large), so few
//! are kept: a new plan for the same dialog (Install from the same check,
//! Uninstall of the same Item, the same bulk change) replaces the ones
//! before it, keeping only the last [`PER_DIALOG`] so a plan asked for just
//! before still applies if its answer comes last; at most [`MOST_KEPT`] are
//! kept in all, the oldest going first; and a plan is forgotten once its
//! change is made. A number the app doesn't know (one replaced, one already
//! applied, or after the app restarted) refuses the change as
//! `changed-since-shown`, so the UI shows the plan as it is now.

use iskillo_core::{InstallPlan, Plan, UninstallPlan};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::Mutex;

/// How many shown plans are kept in all; the oldest goes first.
pub const MOST_KEPT: usize = 8;

/// How many plans are kept for one dialog: each new choice in the Install
/// dialog plans again, and two plans asked for one after the other can
/// answer in either order, so the one the dialog shows (the last asked for)
/// is still kept.
pub const PER_DIALOG: usize = 2;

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
    /// A bulk Turn on / Turn off, for the change asked for as `asked`
    /// (the Skills, on or off, and the Project, as one string).
    Bulk { asked: String, plan: Box<Plan> },
}

impl Kept {
    /// The dialog it's for: a newer plan for the same one replaces it.
    fn dialog(&self) -> (&'static str, &str) {
        match self {
            Kept::Install { check, .. } => ("install", check),
            Kept::Uninstall(plan) => ("uninstall", &plan.item_id),
            Kept::Bulk { asked, .. } => ("bulk", asked),
        }
    }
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
        let dialog = plan.dialog();
        let same: Vec<u64> = inner
            .kept
            .iter()
            .filter(|(_, kept)| kept.dialog() == dialog)
            .map(|(n, _)| *n)
            .collect();
        let replaced = (same.len() + 1).saturating_sub(PER_DIALOG);
        inner.kept.retain(|(n, _)| !same[..replaced].contains(n));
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

    fn bulk(asked: &str) -> Kept {
        Kept::Bulk {
            asked: asked.to_owned(),
            plan: Box::default(),
        }
    }

    #[test]
    fn a_kept_plan_comes_back_by_its_number_until_it_is_forgotten() {
        let shown = ShownPlans::default();
        let first = shown.keep(bulk("a"));
        let second = shown.keep(bulk("b"));

        assert_ne!(first, second);
        assert_eq!(shown.get(first), Some(bulk("a")));
        shown.forget(first);
        assert_eq!(shown.get(first), None);
        assert!(shown.get(second).is_some());
        assert_eq!(shown.get(second + 1), None, "a number never given");
    }

    #[test]
    fn a_newer_plan_for_the_same_dialog_replaces_all_but_the_one_before_it() {
        let shown = ShownPlans::default();
        let other = shown.keep(bulk("other"));
        let plans: Vec<u64> = (0..4).map(|_| shown.keep(bulk("same"))).collect();

        assert_eq!(shown.get(plans[0]), None);
        assert_eq!(shown.get(plans[1]), None);
        assert!(shown.get(plans[2]).is_some(), "asked just before");
        assert!(shown.get(plans[3]).is_some());
        assert!(shown.get(other).is_some(), "another dialog's stays");
    }

    #[test]
    fn only_the_latest_plans_are_kept_and_numbers_are_never_reused() {
        let shown = ShownPlans::default();
        let numbers: Vec<u64> = (0..MOST_KEPT + 1)
            .map(|n| shown.keep(bulk(&n.to_string())))
            .collect();

        assert_eq!(shown.get(numbers[0]), None, "the oldest went");
        assert!(numbers[1..].iter().all(|&n| shown.get(n).is_some()));
        shown.forget(numbers[MOST_KEPT]);
        let next = shown.keep(bulk("next"));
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
