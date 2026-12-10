//! Where batch 6's tickets meet in the app: Settings' Clear history (#45)
//! and the plans the app keeps for what it showed (#79). Between a preview
//! and its answer the user may clear the history: the kept plan, sent back
//! by number, still applies (nothing it needs is in `backups/`), and the
//! Activity the webview reads afterwards says which entries were cleared,
//! without any keys' values. And Clear history writes only in iskillo's data
//! folder, so the file watcher (with #98's digest comparison) stays quiet.

use iskillo_app_lib::bulk::{self, SkillTurn};
use iskillo_app_lib::history;
use iskillo_app_lib::shown::ShownPlans;
use iskillo_app_lib::uninstall;
use iskillo_app_lib::watch::Watching;
use iskillo_core::{Environment, Harness, Iskillo, Scope, ShownEntry};
use iskillo_testkit::FakeHome;
use std::sync::mpsc;
use std::time::Duration;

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

/// The watcher as the app starts it (#98): every watched path, a write to
/// `~/.claude.json` counting only when the core's digest changed. Clearing
/// the history (Activity, backups) in the data folder, beside the Pin and
/// made-available records it watches, is not a change to the setup.
#[test]
fn clearing_the_history_is_not_a_change_the_watcher_reports() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let plan = iskillo
        .plan_pin("release-notes", Harness::ClaudeCode)
        .or_else(|_| iskillo.plan_pin("release-notes", Harness::Codex))
        .expect("plans a pin, so pins.json is there");
    iskillo.apply(&plan).expect("pins");
    let plan = iskillo.plan_uninstall("legacy-deploy").expect("plans");
    iskillo
        .uninstall(&plan)
        .expect("uninstalls, keeping a folder");
    assert!(
        iskillo
            .watched_paths()
            .iter()
            .any(|watched| watched.path.path.starts_with(iskillo.data_dir())),
        "the data folder's records are watched"
    );

    let reader = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let (tx, rx) = mpsc::channel();
    let _watching = Watching::start_comparing(
        iskillo.watched_paths(),
        Duration::from_millis(100),
        move |path| reader.watched_digest(path),
        move || {
            let _ = tx.send(());
        },
    )
    .expect("starts");
    std::thread::sleep(Duration::from_millis(300));
    while rx.try_recv().is_ok() {}

    let preview = history::preview(&iskillo).expect("previews");
    assert_eq!(preview.entries.len(), 2);
    history::clear(&iskillo, &preview).expect("clears");

    assert!(
        rx.recv_timeout(Duration::from_millis(700)).is_err(),
        "Clear history was reported as a setup change"
    );
    // Still watching: an edit to a settings file is noticed.
    home.write(".claude/settings.json", "{ \"model\": \"opus\" }");
    assert!(rx.recv_timeout(Duration::from_secs(10)).is_ok());
}
