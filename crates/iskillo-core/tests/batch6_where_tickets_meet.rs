//! Where batch 6's tickets meet: Clear history (#45) marks Activity entries
//! `historyClearedAt` and removes their backups; plans without texts (#79)
//! sends every Activity entry to the webview as a `ShownEntry` (all but each
//! file's `edits`) and keeps the plans it showed in the app, to apply later.
//! Setup check progress (#98) gives the app's watcher a digest of
//! `~/.claude.json`; Clear history must not move it or any watched file.

use iskillo_core::{ActivityEntry, Environment, Harness, Iskillo, Scope, ShownEntry, WriteError};
use iskillo_testkit::FakeHome;
use std::fs;
use std::path::Path;

const CLAUDE: &str = ".claude/settings.json";

fn machine() -> (FakeHome, Iskillo) {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    (home, iskillo)
}

fn turn(iskillo: &Iskillo, skill: &str, on: bool) -> ActivityEntry {
    let plan = iskillo
        .plan_turn(skill, Harness::ClaudeCode, Scope::Global, on)
        .unwrap_or_else(|e| panic!("planning {skill}: {e}"));
    iskillo
        .apply(&plan)
        .unwrap_or_else(|e| panic!("applying {skill}: {e}"))
}

fn clear(iskillo: &Iskillo) -> Vec<u64> {
    let shown = iskillo.plan_clear_history().expect("previews");
    iskillo.clear_history(&shown).expect("clears").entries
}

/// Every file under `folder`, however deep.
fn files_under(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.map(Result::unwrap) {
        let path = entry.path();
        if path.is_dir() && !iskillo_testkit::is_link(&path) {
            out.extend(files_under(&path));
        } else {
            out.push(path.display().to_string());
        }
    }
    out
}

#[test]
fn a_cleared_entry_as_the_webview_gets_it_says_when_it_was_cleared_and_holds_no_values() {
    let (_home, iskillo) = machine();
    let entry = turn(&iskillo, "csv-wrangler", false);
    assert!(
        entry.files.iter().any(|file| !file.edits.is_empty()),
        "the log keeps the keys' values, for Undo"
    );

    assert_eq!(clear(&iskillo), vec![entry.id]);

    let cleared = iskillo.activity().expect("reads")[0].clone();
    let at = cleared
        .history_cleared_at
        .clone()
        .expect("marked cleared in the log");
    let sent = serde_json::to_value(ShownEntry::from(cleared.clone())).unwrap();
    assert_eq!(sent["historyClearedAt"], at.as_str(), "{sent}");
    assert_eq!(sent["id"], entry.id);
    let files = sent["files"].as_array().expect("files");
    assert_eq!(
        files.len(),
        cleared.files.len(),
        "every file is still named"
    );
    for file in files {
        assert_eq!(file.get("edits"), None, "no keys' values: {file}");
        assert!(file.get("file").is_some(), "{file}");
    }
    // The log on disk keeps the edits; Undo is refused for the clear.
    assert!(cleared.files.iter().any(|file| !file.edits.is_empty()));
    assert_eq!(
        iskillo.undo(entry.id).unwrap_err(),
        WriteError::HistoryCleared(entry.id)
    );
    // An entry not cleared is sent without the field at all, as before.
    let fresh = turn(&iskillo, "csv-wrangler", true);
    let sent = serde_json::to_value(ShownEntry::from(fresh)).unwrap();
    assert_eq!(sent.get("historyClearedAt"), None, "{sent}");
}

#[test]
fn the_clear_history_preview_and_result_carry_only_numbers() {
    let (_home, iskillo) = machine();
    turn(&iskillo, "csv-wrangler", false);
    let uninstall = iskillo.plan_uninstall("legacy-deploy").expect("plans");
    iskillo.uninstall(&uninstall).expect("uninstalls");

    let shown = iskillo.plan_clear_history().expect("previews");
    let preview = serde_json::to_value(&shown).unwrap();
    let cleared = serde_json::to_value(iskillo.clear_history(&shown).expect("clears")).unwrap();

    let keys = |value: &serde_json::Value| -> Vec<String> {
        let mut keys: Vec<String> = value.as_object().unwrap().keys().cloned().collect();
        keys.sort();
        keys
    };
    assert_eq!(keys(&preview), ["bytes", "entries", "left"], "{preview}");
    assert_eq!(
        keys(&cleared),
        ["bytes", "entries", "left", "notRemoved"],
        "{cleared}"
    );
    assert_eq!(preview["entries"], serde_json::json!([1, 2]));
    assert_eq!(cleared["notRemoved"], serde_json::json!([]));
}

/// The app keeps the plans it showed (#79) until the user answers. Clear
/// history may run in between: nothing a plan needs is in `backups/` until
/// it's applied, so a kept plan still applies, and the entry it makes has
/// backups of its own, so its Undo works (until the next Clear history).
/// Each kind of kept plan (bulk, a single switch, Uninstall) is answered
/// after its own clear, as two edit the same settings file.
#[test]
fn plans_kept_while_the_history_is_cleared_still_apply_and_undo() {
    let (home, iskillo) = machine();
    let earlier = turn(&iskillo, "csv-wrangler", false);
    let library_folder = home.join(".agents/skills/legacy-deploy");
    assert!(library_folder.is_dir());
    let backups = iskillo.data_dir().join("backups");

    // A bulk change shown, then the history cleared, then the answer.
    let bulk = iskillo.plan_bulk_turn(
        &[
            ("flaky-test-hunter".to_owned(), Harness::ClaudeCode),
            ("release-notes".to_owned(), Harness::ClaudeCode),
        ],
        Scope::Global,
        false,
    );
    assert_eq!(bulk.changes.len(), 2, "{bulk:?}");
    assert_eq!(clear(&iskillo), vec![earlier.id]);
    assert_eq!(files_under(&backups), Vec::<String>::new(), "all gone");
    let turned = iskillo.apply(&bulk.plan).expect("the bulk change applies");

    // A single switch, the same way.
    let single = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, true)
        .expect("plans");
    assert_eq!(clear(&iskillo), vec![turned.id]);
    assert_eq!(files_under(&backups), Vec::<String>::new(), "all gone");
    let switched = iskillo.apply(&single).expect("the switch applies");

    // An Uninstall, the same way; it keeps the folder in `backups/`.
    let uninstall = iskillo.plan_uninstall("legacy-deploy").expect("plans");
    assert_eq!(clear(&iskillo), vec![switched.id]);
    assert_eq!(files_under(&backups), Vec::<String>::new(), "all gone");
    let claude_before = fs::read(home.join(CLAUDE)).unwrap();
    let uninstalled = iskillo.uninstall(&uninstall).expect("still uninstalls");
    assert!(!library_folder.exists());

    for entry in [&turned, &switched, &uninstalled] {
        assert!(entry.id > earlier.id, "ids keep counting up");
        assert_eq!(entry.history_cleared_at, None);
    }
    iskillo.undo(uninstalled.id).expect("the Uninstall undoes");
    assert!(library_folder.is_dir(), "Uninstall's Undo moved it back");
    assert_eq!(fs::read(home.join(CLAUDE)).unwrap(), claude_before);
    for cleared in [&earlier, &turned, &switched] {
        assert_eq!(
            iskillo.undo(cleared.id).unwrap_err(),
            WriteError::HistoryCleared(cleared.id)
        );
    }
}

/// A plan kept from before the history was cleared, whose files changed
/// since (here: the cleared entry's Undo is refused, so the user turned the
/// Skill back on with a new switch), is refused cleanly, as any stale plan
/// is.
#[test]
fn a_kept_plan_whose_files_changed_since_is_refused_after_a_clear() {
    let (home, iskillo) = machine();
    turn(&iskillo, "csv-wrangler", false);
    let kept = iskillo
        .plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, true)
        .expect("plans");
    clear(&iskillo);
    turn(&iskillo, "csv-wrangler", true);
    let after = fs::read(home.join(CLAUDE)).unwrap();

    let refused = iskillo.apply(&kept);

    assert!(refused.is_err(), "{refused:?}");
    assert_eq!(
        fs::read(home.join(CLAUDE)).unwrap(),
        after,
        "nothing written"
    );
    assert_eq!(iskillo.activity().unwrap().len(), 2, "no entry for it");
}

/// The app's watcher (#98) reports a change when a watched file changes, or,
/// for `~/.claude.json`, when the core's digest of it does. Clear history
/// writes only Activity and `backups/` in the data folder, so every watched
/// file keeps its bytes and the digest stays the same.
#[test]
fn clearing_the_history_changes_no_watched_file_and_no_digest() {
    let (home, iskillo) = machine();
    turn(&iskillo, "csv-wrangler", false);
    let pin = iskillo
        .plan_pin("release-notes", Harness::ClaudeCode)
        .or_else(|_| iskillo.plan_pin("release-notes", Harness::Codex))
        .expect("plans a pin");
    iskillo.apply(&pin).expect("pins");
    let uninstall = iskillo.plan_uninstall("legacy-deploy").expect("plans");
    iskillo.uninstall(&uninstall).expect("uninstalls");

    let watched: Vec<_> = iskillo
        .watched_paths()
        .into_iter()
        .map(|watched| watched.path.path)
        .collect();
    let snapshot = |paths: &[std::path::PathBuf]| -> Vec<(String, Option<Vec<u8>>)> {
        paths
            .iter()
            .flat_map(|path| {
                if path.is_dir() {
                    files_under(path)
                } else {
                    vec![path.display().to_string()]
                }
            })
            .map(|file| {
                let bytes = fs::read(&file).ok();
                (file, bytes)
            })
            .collect()
    };
    let claude_json = home.join(".claude.json");
    let before = snapshot(&watched);
    let digest = iskillo.watched_digest(&claude_json);
    assert!(digest.is_some(), "~/.claude.json has a digest");
    assert!(
        watched
            .iter()
            .any(|path| path.starts_with(iskillo.data_dir()) && path.exists()),
        "a record in the data folder is watched"
    );

    assert_eq!(clear(&iskillo).len(), 3);

    assert_eq!(snapshot(&watched), before);
    assert_eq!(iskillo.watched_digest(&claude_json), digest);
    assert!(
        watched
            .iter()
            .all(|path| !path.starts_with(iskillo.data_dir().join("backups"))
                && !path.ends_with("activity.json")),
        "Activity and backups aren't watched"
    );
}
