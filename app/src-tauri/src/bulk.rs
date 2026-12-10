//! Tauri commands for bulk Turn on / Turn off in My setup (#22): the
//! multi-select bar and the group switches. Each a thin wrapper over the
//! core's `Iskillo::plan_bulk_turn`. The UI side lives in
//! `app/ui/src/bridge/core.ts` (`planSkillsState`, `setSkillsState`).
//!
//! The UI first asks for the plan (how many Skills will change, which can't
//! and why, which files are shared through git) and shows it; on "Turn off
//! 12" it sends back that preview's number. The plan itself stayed in the app
//! ([`ShownPlans`], #79: it holds settings files' texts, which the webview
//! never gets). The command plans again and applies only if that's the same
//! change as the kept plan, so what's written is exactly what was shown and
//! never a plan the UI made up.

use crate::commands::{AppState, TurnFailure};
use crate::shown::{Kept, ShownPlans};
use iskillo_core::ShownEntry;
use iskillo_core::{
    ActivityEntry, BulkTurn, Harness, InstallConflict, Iskillo, Plan, Scope, Sharing, ShownPath,
};
use serde::{Deserialize, Serialize};
use std::convert::Infallible;
use std::path::PathBuf;
use tauri::State;

/// One Skill in one AI tool, as the UI asks for it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct SkillTurn {
    pub item_id: String,
    pub harness: Harness,
    /// In a Project, how to save it; absent for its AI tool's default there.
    /// The UI asks for Shared via git when a Just-me file is shared through
    /// git (`shared-through-git`), as a single switch offers.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sharing: Option<Sharing>,
}

/// A Skill in an AI tool, in a bulk change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkEntry {
    pub item_id: String,
    pub name: String,
    pub harness: Harness,
}

/// A Skill a bulk change leaves alone, with why (worded like a single
/// switch's refusal).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkSkipped {
    pub item_id: String,
    pub name: String,
    pub harness: Harness,
    pub reason: TurnFailure,
}

/// What a bulk change will do, for the UI to show before it's made.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct BulkPreview {
    /// Send back to `set_skills_state` to make exactly this change: the
    /// number the app keeps its plan under.
    pub shown: u64,
    /// What it does, as the core serializes a plan: each file by name only.
    pub plan: Plan,
    /// The Skills it changes.
    pub changes: Vec<BulkEntry>,
    /// The Skills already that way; not counted.
    pub unchanged: Vec<BulkEntry>,
    /// The Skills it can't change, with why.
    pub skipped: Vec<BulkSkipped>,
    /// The files it writes that teammates get through git.
    pub shared: Vec<ShownPath>,
    /// Skills not asked for that it changes too (an AI tool knows them by
    /// the same name as one asked for). The UI names them and always asks.
    pub also: Vec<InstallConflict>,
}

impl BulkPreview {
    fn of(bulk: BulkTurn, shown: u64) -> BulkPreview {
        let entry = |c: &iskillo_core::BulkItem| BulkEntry {
            item_id: c.item.clone(),
            name: c.name.clone(),
            harness: c.harness,
        };
        BulkPreview {
            shown,
            shared: bulk.shared_files(),
            also: bulk.also.clone(),
            changes: bulk.changes.iter().map(entry).collect(),
            unchanged: bulk.unchanged.iter().map(entry).collect(),
            skipped: bulk
                .skipped
                .into_iter()
                .map(|s| BulkSkipped {
                    item_id: s.item,
                    name: s.name,
                    harness: s.harness,
                    reason: TurnFailure::not_planned(s.reason),
                })
                .collect(),
            plan: bulk.plan,
        }
    }
}

fn scope_of(folder: Option<&str>) -> Scope {
    match folder {
        None => Scope::Global,
        Some(folder) => Scope::Project(PathBuf::from(folder)),
    }
}

fn core(state: &State<'_, AppState>) -> Result<std::sync::Arc<Iskillo>, TurnFailure> {
    state.iskillo().ok_or_else(|| TurnFailure::Other {
        message: "iskillo couldn't open your home folder".to_owned(),
    })
}

/// Plans turning each of `turns` on or off everywhere, or in the Project in
/// `project` (each saved the way its AI tool does by default there). Reads
/// only.
#[tauri::command]
pub async fn plan_skills_state(
    turns: Vec<SkillTurn>,
    on: bool,
    project: Option<String>,
    state: State<'_, AppState>,
) -> Result<BulkPreview, TurnFailure> {
    let iskillo = core(&state)?;
    let shown = state.shown();
    tauri::async_runtime::spawn_blocking(move || {
        preview_in(&iskillo, &shown, &turns, on, project.as_deref())
    })
    .await
    .map_err(|e| TurnFailure::Other {
        message: e.to_string(),
    })
}

/// The preview of a bulk change, its plan kept in `shown`.
pub fn preview_in(
    iskillo: &Iskillo,
    shown: &ShownPlans,
    turns: &[SkillTurn],
    on: bool,
    project: Option<&str>,
) -> BulkPreview {
    let bulk = plan_in(iskillo, turns, on, project);
    let number = shown.keep(Kept::Bulk {
        asked: asked(turns, on, project),
        plan: Box::new(bulk.plan.clone()),
    });
    BulkPreview::of(bulk, number)
}

/// The bulk change asked for, as one string: a newer preview of the same
/// one replaces the older (see [`ShownPlans`]).
fn asked(turns: &[SkillTurn], on: bool, project: Option<&str>) -> String {
    serde_json::to_string(&(turns, on, project)).unwrap_or_default()
}

fn plan_in(iskillo: &Iskillo, turns: &[SkillTurn], on: bool, project: Option<&str>) -> BulkTurn {
    let turns: Vec<(String, Harness, Option<Sharing>)> = turns
        .iter()
        .map(|t| (t.item_id.clone(), t.harness, t.sharing))
        .collect();
    iskillo.plan_bulk_turn_as(&turns, scope_of(project), on)
}

/// Makes the change `plan_skills_state` showed as number `shown`: plans it
/// again and applies that only if it's the same change as the plan kept for
/// it (otherwise the setup changed since it was shown, and nothing is
/// written). Returns the Activity entry, for the toast's Undo.
#[tauri::command]
pub async fn set_skills_state(
    turns: Vec<SkillTurn>,
    on: bool,
    project: Option<String>,
    shown: u64,
    state: State<'_, AppState>,
) -> Result<ShownEntry, TurnFailure> {
    let iskillo = core(&state)?;
    let kept = state.shown();
    tauri::async_runtime::spawn_blocking(move || {
        set_in(&iskillo, &kept, &turns, on, project.as_deref(), shown)
    })
    .await
    .map_err(|e| TurnFailure::Other {
        message: e.to_string(),
    })?
    .map(ShownEntry::from)
}

/// Makes the change shown as `number` (see [`set_skills_state`]).
pub fn set_in(
    iskillo: &Iskillo,
    shown: &ShownPlans,
    turns: &[SkillTurn],
    on: bool,
    project: Option<&str>,
    number: u64,
) -> Result<ActivityEntry, TurnFailure> {
    let Some(Kept::Bulk { plan: kept, .. }) = shown.get(number) else {
        return Err(TurnFailure::ChangedSinceShown);
    };
    let fresh = plan_in(iskillo, turns, on, project).plan;
    if fresh.files.is_empty() {
        return Err(TurnFailure::NothingToChange);
    }
    if !fresh.same_change_as(&kept) {
        return Err(TurnFailure::ChangedSinceShown);
    }
    let replan = |iskillo: &Iskillo| Ok::<_, Infallible>(plan_in(iskillo, turns, on, project).plan);
    let entry = iskillo
        .apply_replanning(&fresh, replan)
        .map_err(|error| TurnFailure::of(&fresh, error))?;
    shown.forget(number);
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iskillo_core::Environment;
    use iskillo_testkit::FakeHome;
    use serde_json::json;

    fn turns(items: &[&str], harness: Harness) -> Vec<SkillTurn> {
        items
            .iter()
            .map(|i| SkillTurn {
                item_id: (*i).to_owned(),
                harness,
                sharing: None,
            })
            .collect()
    }

    fn home() -> FakeHome {
        let home = FakeHome::empty();
        for folder in ["chart-maker", "csv-wrangler"] {
            home.write(
                &format!(".claude/skills/{folder}/SKILL.md"),
                &format!("---\nname: {folder}\ndescription: {folder}.\n---\n"),
            );
        }
        home.write(
            ".claude/settings.json",
            "{\n  \"skillOverrides\": {\n    \"chart-maker\": \"off\"\n  }\n}\n",
        );
        home
    }

    #[test]
    fn a_bulk_preview_reaches_the_ui_in_the_shape_bridge_core_ts_expects() {
        let home = home();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let mut asked = turns(
            &["folder/csv-wrangler", "folder/chart-maker", "folder/gone"],
            Harness::ClaudeCode,
        );
        asked.extend(turns(&["folder/csv-wrangler"], Harness::Codex));

        let preview = preview_in(&iskillo, &ShownPlans::default(), &asked, false, None);
        let sent = serde_json::to_value(&preview).expect("serializes");

        assert_eq!(
            sent["changes"],
            json!([{ "itemId": "folder/csv-wrangler", "name": "csv-wrangler", "harness": "claude" }])
        );
        assert_eq!(
            sent["unchanged"],
            json!([{ "itemId": "folder/chart-maker", "name": "chart-maker", "harness": "claude" }])
        );
        assert_eq!(
            sent["skipped"],
            json!([
                {
                    "itemId": "folder/gone",
                    "name": "folder/gone",
                    "harness": "claude",
                    "reason": { "kind": "other", "message": "there's no skill folder/gone" },
                },
                {
                    "itemId": "folder/csv-wrangler",
                    "name": "csv-wrangler",
                    "harness": "codex",
                    "reason": { "kind": "other", "message": "Codex doesn't load csv-wrangler" },
                },
            ])
        );
        assert_eq!(sent["shared"], json!([]));
        assert_eq!(
            sent["plan"]["summary"],
            "Turn off 1 skill in Claude Code everywhere."
        );
        assert_eq!(sent["plan"]["steps"].as_array().map(Vec::len), Some(1));
    }

    #[test]
    fn skills_not_asked_for_and_a_sharing_per_skill_reach_the_ui() {
        // OpenCode knows two Skills by the id `dup`.
        let home = FakeHome::empty();
        for (folder, name) in [
            (".claude/skills/dup", "dup-claude"),
            (".config/opencode/skills/dup", "dup-opencode"),
        ] {
            home.write(
                &format!("{folder}/SKILL.md"),
                &format!("---\nname: {name}\n---\n"),
            );
        }
        home.write(".config/opencode/opencode.jsonc", "{}\n");
        std::fs::create_dir_all(home.join("code/app")).unwrap();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let asked = vec![SkillTurn {
            item_id: "dup-claude".to_owned(),
            harness: Harness::OpenCode,
            sharing: None,
        }];

        let sent = serde_json::to_value(preview_in(
            &iskillo,
            &ShownPlans::default(),
            &asked,
            false,
            None,
        ))
        .unwrap();

        assert_eq!(
            sent["also"],
            json!([{ "harness": "opencode", "skills": ["dup-opencode"], "on": false, "project": null }])
        );
        // Asked as Just me, Claude Code saves in the Project's Just-me file;
        // asked as Shared via git, in its shared one.
        let shared: SkillTurn = serde_json::from_value(
            json!({ "itemId": "dup-claude", "harness": "claude", "sharing": "sharedViaGit" }),
        )
        .unwrap();
        let project = home.join("code/app").display().to_string();
        let sent = serde_json::to_value(preview_in(
            &iskillo,
            &ShownPlans::default(),
            &[shared],
            false,
            Some(&project),
        ))
        .unwrap();
        assert_eq!(sent["changes"].as_array().map(Vec::len), Some(1), "{sent}");
        assert_eq!(sent["plan"]["steps"][0]["sharing"], "sharedViaGit");
    }

    #[test]
    fn the_change_shown_is_made_with_one_activity_entry() {
        let home = home();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let asked = turns(
            &["folder/csv-wrangler", "folder/chart-maker"],
            Harness::ClaudeCode,
        );
        let kept = ShownPlans::default();
        // As the UI sends it back: only the preview's number, through JSON.
        let sent = serde_json::to_value(preview_in(&iskillo, &kept, &asked, true, None)).unwrap();
        let shown = sent["shown"].as_u64().expect("a number");

        let entry = set_in(&iskillo, &kept, &asked, true, None, shown).expect("made");

        assert_eq!(entry.steps.len(), 1, "chart-maker was the only one off");
        assert_eq!(
            std::fs::read_to_string(home.join(".claude/settings.json")).unwrap(),
            "{\n  \"skillOverrides\": {}\n}\n"
        );
        assert_eq!(iskillo.activity().unwrap().len(), 1);
    }

    #[test]
    fn a_change_that_differs_from_the_one_shown_is_refused_and_nothing_is_written() {
        let home = home();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let asked = turns(
            &["folder/csv-wrangler", "folder/chart-maker"],
            Harness::ClaudeCode,
        );
        let kept = ShownPlans::default();
        let shown = preview_in(&iskillo, &kept, &asked, false, None).shown;
        // Another tool turns chart-maker on: turning both off is now two
        // changes, not the one shown.
        home.write(".claude/settings.json", "{}\n");

        let refused = set_in(&iskillo, &kept, &asked, false, None, shown);

        assert_eq!(refused, Err(TurnFailure::ChangedSinceShown));
        assert_eq!(
            serde_json::to_value(TurnFailure::ChangedSinceShown).unwrap(),
            json!({ "kind": "changed-since-shown" })
        );
        assert_eq!(
            std::fs::read_to_string(home.join(".claude/settings.json")).unwrap(),
            "{}\n"
        );
        assert!(iskillo.activity().unwrap().is_empty());
        let nothing = set_in(
            &iskillo,
            &kept,
            &turns(&["folder/gone"], Harness::ClaudeCode),
            false,
            None,
            shown,
        );
        assert_eq!(nothing, Err(TurnFailure::NothingToChange));
    }

    #[test]
    fn a_preview_the_app_no_longer_keeps_is_refused_and_nothing_is_written() {
        let home = home();
        let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
        let asked = turns(&["folder/chart-maker"], Harness::ClaudeCode);
        let kept = ShownPlans::default();
        let shown = preview_in(&iskillo, &kept, &asked, true, None).shown;
        let before = std::fs::read_to_string(home.join(".claude/settings.json")).unwrap();

        // A number never given, and one this store never gave.
        let unknown = set_in(&iskillo, &kept, &asked, true, None, shown + 1);
        let elsewhere = set_in(&iskillo, &ShownPlans::default(), &asked, true, None, shown);

        assert_eq!(unknown, Err(TurnFailure::ChangedSinceShown));
        assert_eq!(elsewhere, Err(TurnFailure::ChangedSinceShown));
        assert_eq!(
            std::fs::read_to_string(home.join(".claude/settings.json")).unwrap(),
            before
        );
        assert!(iskillo.activity().unwrap().is_empty());
        // Made once, the same number can't make it again.
        set_in(&iskillo, &kept, &asked, true, None, shown).expect("made");
        let again = set_in(&iskillo, &kept, &asked, true, None, shown);
        assert_eq!(again, Err(TurnFailure::ChangedSinceShown));
    }
}
