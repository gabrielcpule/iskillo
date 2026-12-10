//! Where batch 6's tickets meet in the app: Settings' Clear history (#45)
//! and the plans the app keeps for what it showed (#79). Between a preview
//! and its answer the user may clear the history: the kept plan, sent back
//! by number, still applies (nothing it needs is in `backups/`), and the
//! Activity the webview reads afterwards says which entries were cleared,
//! without any keys' values.

use iskillo_app_lib::bulk::{self, SkillTurn};
use iskillo_app_lib::history;
use iskillo_app_lib::shown::ShownPlans;
use iskillo_app_lib::uninstall;
use iskillo_core::{Environment, Harness, Iskillo, Scope, ShownEntry};
use iskillo_testkit::FakeHome;

#[test]
fn shown_plans_kept_across_a_clear_history_still_apply_by_number() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let shown = ShownPlans::default();
    let earlier = iskillo
        .apply(
            &iskillo
                .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
                .unwrap(),
        )
        .unwrap();

    // Two dialogs open, not yet answered.
    let uninstall_shown = uninstall::plan_uninstall(&iskillo, &shown, "legacy-deploy")
        .expect("previews the uninstall")
        .shown;
    let turns = vec![SkillTurn {
        item_id: "release-notes".to_owned(),
        harness: Harness::ClaudeCode,
        sharing: None,
    }];
    let bulk_shown = bulk::preview_in(&iskillo, &shown, &turns, false, None).shown;

    // Settings: Clear history, its preview sent to the webview and back.
    let preview = history::preview(&iskillo).expect("previews");
    let back = serde_json::from_value(serde_json::to_value(&preview).unwrap()).unwrap();
    let cleared = history::clear(&iskillo, &back).expect("clears");
    assert_eq!(cleared.entries, vec![earlier.id]);

    let uninstalled = uninstall::uninstall(&iskillo, &shown, uninstall_shown)
        .expect("the kept Uninstall still applies");
    let turned = bulk::set_in(&iskillo, &shown, &turns, false, None, bulk_shown)
        .expect("the kept bulk change still applies");

    // Activity as `list_activity` sends it.
    let sent: Vec<serde_json::Value> = iskillo
        .activity()
        .unwrap()
        .into_iter()
        .map(|entry| serde_json::to_value(ShownEntry::from(entry)).unwrap())
        .collect();
    assert_eq!(sent.len(), 3);
    for entry in &sent {
        for file in entry["files"].as_array().unwrap() {
            assert_eq!(file.get("edits"), None, "{file}");
        }
        let cleared = entry.get("historyClearedAt").is_some();
        assert_eq!(cleared, entry["id"] == earlier.id, "{entry}");
    }

    // The new entries are undoable; their Undo reaches the webview as a
    // ShownEntry too.
    for entry in [&turned, &uninstalled] {
        let undone = iskillo.undo(entry.id).expect("undoes");
        let sent = serde_json::to_value(ShownEntry::from(undone)).unwrap();
        assert!(sent["undoneAt"].is_string(), "{sent}");
    }
    assert!(home.join(".agents/skills/legacy-deploy").is_dir());
}
