//! The file watcher behind "notice outside edits": it watches the paths the
//! core lists (`Iskillo::watched_paths`) in a temporary fake home and says
//! once per burst of changes that the setup changed. Real files, real OS
//! notifications; nothing outside the temporary folder.

use iskillo_app_lib::watch::Watching;
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::FakeHome;
use std::sync::mpsc::{self, Receiver};
use std::time::Duration;

/// How long the watcher waits for a burst of changes to settle in tests.
const QUIET: Duration = Duration::from_millis(100);
/// How long a test waits for a notification that should come.
const PATIENCE: Duration = Duration::from_secs(10);
/// How long a test waits to be sure a notification doesn't come.
const SILENCE: Duration = Duration::from_millis(700);

/// Starts watching what the core lists for `home`; each notification arrives
/// on the returned channel.
fn watch(home: &FakeHome) -> (Watching, Receiver<()>) {
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let (tx, rx) = mpsc::channel();
    let watching = Watching::start(iskillo.watched_paths(), QUIET, move || {
        let _ = tx.send(());
    })
    .expect("starts");
    // Let the OS settle, and forget anything it reports from before.
    std::thread::sleep(Duration::from_millis(300));
    while rx.try_recv().is_ok() {}
    (watching, rx)
}

fn notified(rx: &Receiver<()>) -> bool {
    rx.recv_timeout(PATIENCE).is_ok()
}

fn quiet(rx: &Receiver<()>) -> bool {
    rx.recv_timeout(SILENCE).is_err()
}

#[test]
fn a_hand_edit_to_a_settings_file_is_noticed_once_per_burst() {
    let home = FakeHome::machine();
    let (_watching, rx) = watch(&home);

    for model in ["sonnet", "haiku", "opus"] {
        home.write(
            ".claude/settings.json",
            &format!("{{ \"model\": \"{model}\" }}"),
        );
    }

    assert!(notified(&rx), "the edit is noticed");
    assert!(quiet(&rx), "one notification for the whole burst");
}

#[test]
fn a_skill_added_to_a_watched_folder_is_noticed() {
    let home = FakeHome::machine();
    let (_watching, rx) = watch(&home);

    home.write(
        ".agents/skills/new-skill/SKILL.md",
        "---\nname: new-skill\ndescription: Something new.\n---\n",
    );

    assert!(notified(&rx));
}

#[test]
fn a_settings_file_whose_folder_does_not_exist_yet_is_noticed_when_it_appears() {
    // Codex isn't set up: there's no ~/.codex at all.
    let home = FakeHome::builder().claude_code().build();
    let (_watching, rx) = watch(&home);

    home.write(".codex/config.toml", "model = \"gpt-5-codex\"\n");

    assert!(notified(&rx), "the new folder or the file in it is noticed");
    // Settle, then a later edit inside the new folder is noticed too.
    std::thread::sleep(QUIET * 3);
    while rx.try_recv().is_ok() {}
    home.write(".codex/config.toml", "model = \"o3\"\n");
    assert!(notified(&rx), "the folder that appeared is watched now");
}

#[test]
fn changes_to_files_iskillo_does_not_read_are_ignored() {
    let home = FakeHome::machine();
    let (_watching, rx) = watch(&home);

    home.write(".claude/history.jsonl", "{}\n");
    home.write(".zsh_history", "ls\n");
    home.write("code/notes.txt", "hello\n");

    assert!(quiet(&rx));
}

#[test]
fn reading_watched_files_is_not_a_change() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).unwrap();
    // The fixture's files were only just written. NTFS updates a new file's
    // size and time in its folder lazily, on the first open, and Windows
    // reports that as a change: the app's first read after an outside write
    // may cost one extra refresh. What matters is that reading never sets
    // off another, so the files have been read once already here.
    let _ = iskillo.inventory(iskillo_core::Scope::Global);
    let (_watching, rx) = watch(&home);

    // What the app does after every notification: read the inventory again.
    let _ = iskillo.inventory(iskillo_core::Scope::Global);
    let _ = iskillo.inventory(iskillo_core::Scope::Global);

    assert!(quiet(&rx), "reading must not set off another refresh");
}

#[test]
fn nothing_is_noticed_after_watching_stops() {
    let home = FakeHome::machine();
    let (watching, rx) = watch(&home);

    watching.stop();
    home.write(".claude/settings.json", "{}");

    assert!(quiet(&rx));
}
