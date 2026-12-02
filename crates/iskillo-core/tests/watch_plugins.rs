//! What the app watches for Plugins, so the Plugins tab refreshes when a
//! Harness (or a person) installs, removes or switches one.

use iskillo_core::{Environment, Iskillo, WatchedKind};
use iskillo_testkit::{FakeHome, names};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

#[test]
fn plugin_records_caches_and_folders_are_watched_everywhere() {
    let home = FakeHome::machine();

    let watched: Vec<_> = open(&home)
        .watched_paths()
        .into_iter()
        .map(|w| (w.path.path, w.kind))
        .collect();

    for (rel, kind) in [
        (".claude/plugins/installed_plugins.json", WatchedKind::File),
        (".claude/settings.json", WatchedKind::File),
        (".codex/config.toml", WatchedKind::File),
        (".codex/plugins/cache", WatchedKind::Folder),
        (".config/opencode/plugin", WatchedKind::Folder),
        (".config/opencode/plugins", WatchedKind::Folder),
    ] {
        assert!(
            watched.contains(&(home.join(rel), kind)),
            "{rel} in {watched:?}"
        );
    }
}

#[test]
fn a_projects_plugin_settings_and_folders_are_watched() {
    let home = FakeHome::machine();

    let watched: Vec<_> = open(&home)
        .watched_paths_in(&home.join(names::ACME_WEB))
        .into_iter()
        .map(|w| w.path.path)
        .collect();

    for rel in [
        "code/acme-web/.codex/config.toml",
        "code/acme-web/.opencode/plugin",
        "code/acme-web/.opencode/plugins",
    ] {
        assert!(watched.contains(&home.join(rel)), "{rel} in {watched:?}");
    }
}
