//! A file iskillo writes is only as readable as it was: settings hold
//! secrets, so a file iskillo creates (an Activity backup, a new settings
//! file, iskillo's own data) is readable by its owner only, and a file it
//! replaces keeps its permissions.
#![cfg(unix)]

use iskillo_core::inventory::Scope;
use iskillo_core::{DATA_LOCK_FILE, Environment, Harness, Iskillo};
use iskillo_testkit::FakeHome;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::Path;

fn mode(path: &Path) -> u32 {
    fs::metadata(path)
        .unwrap_or_else(|e| panic!("{}: {e}", path.display()))
        .permissions()
        .mode()
        & 0o777
}

fn set_mode(path: &Path, mode: u32) {
    fs::set_permissions(path, fs::Permissions::from_mode(mode)).unwrap();
}

#[test]
fn a_change_keeps_each_files_permissions_and_creates_files_for_the_owner_only() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let secret = home.join(".claude/settings.json");
    let shared = home.join(".codex/config.toml");
    set_mode(&secret, 0o600);
    set_mode(&shared, 0o644);

    let mut entries = Vec::new();
    for (skill, harness) in [
        ("csv-wrangler", Harness::ClaudeCode),
        ("release-notes", Harness::Codex),
    ] {
        let plan = iskillo
            .plan_turn(skill, harness, Scope::Global, false)
            .expect("plans");
        entries.push(iskillo.apply(&plan).expect("applies"));
    }
    iskillo
        .close_walkthrough()
        .expect("remembers the walkthrough");

    assert_eq!(mode(&secret), 0o600, "an owner-only file stays owner-only");
    assert_eq!(mode(&shared), 0o644, "a readable file stays readable");
    for entry in &entries {
        for file in &entry.files {
            for backup in [&file.backup, &file.written].into_iter().flatten() {
                assert_eq!(mode(&iskillo.data_dir().join(backup)), 0o600, "{backup}");
            }
        }
    }
    let created: Vec<_> = fs::read_dir(iskillo.data_dir())
        .unwrap()
        .map(|entry| entry.unwrap().path())
        // The lock file holds nothing.
        .filter(|path| path.is_file() && !path.ends_with(DATA_LOCK_FILE))
        .collect();
    assert!(!created.is_empty());
    for path in created {
        assert_eq!(mode(&path), 0o600, "{}", path.display());
    }
}
