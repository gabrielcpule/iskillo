//! Noticing outside edits (story 70): what the app watches so it can refresh
//! when another tool or a person changes a Harness's files, and how a change
//! is applied when its files changed after it was planned.

use iskillo_core::{Environment, Iskillo, WatchedKind};
use iskillo_testkit::FakeHome;
use std::path::MAIN_SEPARATOR as SEP;

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

/// `(shown path, kind)` for each watched path, in order.
fn watched(iskillo: &Iskillo) -> Vec<(String, WatchedKind)> {
    iskillo
        .watched_paths()
        .into_iter()
        .map(|watched| (watched.path.shown, watched.kind))
        .collect()
}

fn shown(rel: &str) -> String {
    format!("~{SEP}{}", rel.replace('/', std::path::MAIN_SEPARATOR_STR))
}

#[test]
fn every_settings_file_skills_folder_and_the_library_lock_is_watched_once() {
    let home = FakeHome::machine();

    let paths = watched(&open(&home));

    use WatchedKind::{File, Folder};
    let expected: Vec<(String, WatchedKind)> = [
        // Claude Code
        (".claude/settings.json", File),
        (".claude/plugins/installed_plugins.json", File),
        (".claude/skills", Folder),
        // Codex
        (".codex/config.toml", File),
        (".agents/skills", Folder),
        (".codex/skills", Folder),
        // OpenCode (it also reads the two Skills folders above)
        (".config/opencode/opencode.json", File),
        (".config/opencode/opencode.jsonc", File),
        (".config/opencode/skills", Folder),
        // The Library's lock, written by npx skills
        (".agents/.skill-lock.json", File),
    ]
    .into_iter()
    .map(|(rel, kind)| (shown(rel), kind))
    .collect();
    assert_eq!(paths, expected);
}

#[test]
fn watched_paths_are_in_the_home_and_never_the_home_itself() {
    let home = FakeHome::machine();

    let watched = open(&home).watched_paths();

    for path in &watched {
        assert!(path.path.path.starts_with(home.path()), "{path:?}");
        assert_ne!(
            path.path.path,
            home.path(),
            "the whole home is never watched"
        );
    }
    assert_eq!(
        watched[0].path.path,
        home.join(".claude/settings.json"),
        "real paths, not just shown ones"
    );
}

#[test]
fn paths_that_do_not_exist_yet_are_still_watched() {
    // No Harness has been set up yet: their files may appear later.
    let home = FakeHome::empty();

    let paths = watched(&open(&home));

    assert_eq!(paths.len(), 10);
    assert!(paths.contains(&(shown(".codex/config.toml"), WatchedKind::File)));
}

#[test]
fn the_lock_is_watched_under_xdg_state_home_when_that_is_set() {
    let home = FakeHome::empty();
    let state = home.join(".local/state");
    let iskillo = Iskillo::new(Environment {
        xdg_state_home: Some(state.clone()),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");

    let lock = iskillo.watched_paths().pop().expect("the lock");

    assert_eq!(
        lock.path.path,
        state.join("skills").join(".skill-lock.json")
    );
    assert_eq!(lock.kind, WatchedKind::File);
}
