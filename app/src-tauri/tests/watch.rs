//! The file watcher behind "notice outside edits": it watches the paths the
//! core lists (`Iskillo::watched_paths`) in a temporary fake home and says
//! once per burst of changes that the setup changed. Real files, real OS
//! notifications; nothing outside the temporary folder.

use iskillo_app_lib::watch::Watching;
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::{FakeHome, LinkTarget, names};
use std::sync::mpsc::{self, Receiver};
use std::sync::{Arc, Mutex};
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

/// [`watch`], but each notification then waits for `hold` before the
/// watcher goes on, so a test can keep the watcher's thread still.
fn watch_holding(home: &FakeHome, hold: Arc<Mutex<()>>) -> (Watching, Receiver<()>) {
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let (tx, rx) = mpsc::channel();
    let watching = Watching::start(iskillo.watched_paths(), QUIET, move || {
        let _ = tx.send(());
        drop(hold.lock());
    })
    .expect("starts");
    std::thread::sleep(Duration::from_millis(300));
    while rx.try_recv().is_ok() {}
    (watching, rx)
}

#[test]
fn a_hand_edit_to_a_settings_file_is_noticed_once_per_burst() {
    // A burst is changes less than `QUIET` apart. Three edits written one
    // after the other can still be further apart on a busy machine (this
    // thread waiting for a CPU, or for the disk mid-write), which split the
    // burst and failed this test with nothing wrong in the watcher (#76). So
    // the watcher's thread is kept still, in its notification for a first
    // edit, while the burst is written: however long that takes, all of the
    // burst is waiting when the watcher goes on, and makes one notification.
    let home = FakeHome::machine();
    let hold = Arc::new(Mutex::new(()));
    let (_watching, rx) = watch_holding(&home, Arc::clone(&hold));
    let held = hold.lock().expect("held");
    home.write(".claude/settings.json", "{ \"model\": \"default\" }");
    assert!(notified(&rx), "the edit is noticed");

    for model in ["sonnet", "haiku", "opus"] {
        home.write(
            ".claude/settings.json",
            &format!("{{ \"model\": \"{model}\" }}"),
        );
    }
    // Time for the OS to pass the changes on to the watcher (FSEvents and
    // ReadDirectoryChangesW can take a while on a busy machine).
    std::thread::sleep(Duration::from_secs(1));
    drop(held);

    assert!(notified(&rx), "the burst is noticed");
    assert!(quiet(&rx), "one notification for the whole burst");
}

/// A quiet time long enough that only a stall of this test's thread of
/// nearly all of it could split two edits written 200 ms apart.
const LONG_QUIET: Duration = Duration::from_secs(2);

#[test]
fn edits_less_than_the_quiet_time_apart_make_one_notification() {
    // The test above keeps the watcher still, so its burst is all waiting
    // when the watcher looks, whatever the quiet time. This one checks the
    // quiet time itself: a second edit 200 ms after the first, as an
    // installer writing one file after another, is part of the same burst.
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let (tx, rx) = mpsc::channel();
    let _watching = Watching::start(iskillo.watched_paths(), LONG_QUIET, move || {
        let _ = tx.send(());
    })
    .expect("starts");
    std::thread::sleep(Duration::from_millis(300));
    while rx.try_recv().is_ok() {}

    home.write(".claude/settings.json", "{ \"model\": \"sonnet\" }");
    std::thread::sleep(Duration::from_millis(200));
    home.write(".codex/config.toml", "model = \"o3\"\n");

    assert!(notified(&rx), "the edits are noticed");
    assert!(
        rx.recv_timeout(LONG_QUIET + SILENCE).is_err(),
        "one notification for both edits"
    );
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

    // Settle, then a later edit inside the new folder is noticed too.
    settled(&rx);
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

// --- CODEX_HOME and XDG_CONFIG_HOME (#84, #46) -------------------------------------

/// Starts watching what the core lists for `home` with Codex's folder in
/// `codex` and the config folders in `config` (both relative to the home).
fn watch_moved(home: &FakeHome, codex: &str, config: &str) -> (Watching, Receiver<()>) {
    let iskillo = Iskillo::new(Environment {
        codex_home: Some(home.join(codex)),
        xdg_config_home: Some(home.join(config)),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let (tx, rx) = mpsc::channel();
    let watching = Watching::start(iskillo.watched_paths(), QUIET, move || {
        let _ = tx.send(());
    })
    .expect("starts");
    std::thread::sleep(Duration::from_millis(300));
    while rx.try_recv().is_ok() {}
    (watching, rx)
}

#[test]
fn edits_where_codex_home_and_xdg_config_home_point_are_noticed_and_the_default_folders_are_not_watched()
 {
    let home = FakeHome::builder().claude_code().build();
    home.write("moved/codex/config.toml", "model = \"o3\"\n");
    home.write("moved/config/opencode/opencode.jsonc", "{}\n");
    let (_watching, rx) = watch_moved(&home, "moved/codex", "moved/config");

    home.write(".codex/config.toml", "model = \"o3\"\n");
    home.write(".config/opencode/opencode.jsonc", "{}\n");
    assert!(
        quiet(&rx),
        "the default folders aren't Codex's or OpenCode's"
    );

    home.write("moved/codex/config.toml", "model = \"gpt-5-codex\"\n");
    // An edit in $CODEX_HOME is noticed; then wait for the watcher to go
    // quiet rather than for a fixed time (#76).
    settled(&rx);
    home.write(
        "moved/config/opencode/opencode.jsonc",
        "{ \"model\": \"x\" }\n",
    );
    assert!(
        notified(&rx),
        "an edit in $XDG_CONFIG_HOME/opencode is noticed"
    );
}

// --- A Project's links (#58) -----------------------------------------------------

/// Starts watching what the core lists for `home` and the Project in `rel`,
/// as the app does for every Project it knows.
fn watch_with_project(home: &FakeHome, rel: &str) -> (Watching, Receiver<()>) {
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let mut paths = iskillo.watched_paths();
    paths.extend(iskillo.watched_paths_in(&home.join(rel)));
    let (tx, rx) = mpsc::channel();
    let watching = Watching::start(paths, QUIET, move || {
        let _ = tx.send(());
    })
    .expect("starts");
    std::thread::sleep(Duration::from_millis(300));
    while rx.try_recv().is_ok() {}
    (watching, rx)
}

#[test]
fn a_folder_a_project_skill_links_to_is_not_walked() {
    let home = FakeHome::machine();
    home.write("outside/deep/a/b/old.txt", "x\n");
    home.link_dir(
        "code/acme-web/.claude/skills/far",
        LinkTarget::InHome("outside"),
    );
    let (_watching, rx) = watch_with_project(&home, names::ACME_WEB);

    home.write("outside/deep/a/b/new.txt", "x\n");

    assert!(
        quiet(&rx),
        "a link isn't followed into everything behind it"
    );
}

#[test]
fn a_project_skills_folder_linking_outside_the_project_is_not_walked() {
    let home = FakeHome::machine();
    home.write("outside/deep/a/old.txt", "x\n");
    home.link_dir(
        "code/notes-cli/.claude/skills",
        LinkTarget::InHome("outside"),
    );
    let (_watching, rx) = watch_with_project(&home, names::NOTES_CLI);

    home.write("outside/deep/a/new.txt", "x\n");

    assert!(quiet(&rx));
}

#[test]
fn an_edit_to_a_linked_skill_is_still_noticed() {
    // Orchestra links its Skills into ~/.claude/skills from its own store.
    let home = FakeHome::machine();
    let (_watching, rx) = watch(&home);

    home.write(
        ".orchestra/skills/01-data-tools/csv-wrangler/SKILL.md",
        "---\nname: csv-wrangler\ndescription: Changed.\n---\n",
    );

    assert!(notified(&rx));
}

#[test]
fn only_a_skill_md_counts_in_a_folder_a_link_leads_to() {
    let home = FakeHome::machine();
    // A Project Skill linked to the home itself.
    home.link_dir("code/acme-web/.claude/skills/far", LinkTarget::InHome(""));
    let (_watching, rx) = watch_with_project(&home, names::ACME_WEB);

    home.write("notes.txt", "hello\n");

    assert!(quiet(&rx));
}

#[test]
fn a_project_skills_folder_linked_inside_the_project_is_not_walked() {
    let home = FakeHome::machine();
    home.write("code/notes-cli/src/deep/old.txt", "x\n");
    home.link_dir(
        "code/notes-cli/.agents/skills",
        LinkTarget::Relative("../.."),
    );
    let (_watching, rx) = watch_with_project(&home, names::NOTES_CLI);

    home.write("code/notes-cli/src/deep/new.txt", "x\n");

    assert!(quiet(&rx));
}

/// Waits for the notification a change causes, then for the watcher to go
/// quiet (it has moved its watches by then), forgetting anything else it
/// reported: a change of several steps may make more than one burst on a
/// busy machine, and a fixed wait could end before the last (#76).
fn settled(rx: &Receiver<()>) {
    assert!(notified(rx), "the change is noticed");
    for _ in 0..20 {
        if quiet(rx) {
            return;
        }
    }
    panic!("the watcher never went quiet");
}

#[test]
fn a_skills_folder_that_becomes_a_link_mid_session_is_not_walked() {
    // notes-cli has no .claude/skills when the app opens; a pull brings in a
    // committed link to somewhere outside the Project.
    let home = FakeHome::machine();
    home.write("outside/deep/a/old.txt", "x\n");
    let (_watching, rx) = watch_with_project(&home, names::NOTES_CLI);

    home.link_dir(
        "code/notes-cli/.claude/skills",
        LinkTarget::InHome("outside"),
    );
    settled(&rx);
    home.write("outside/deep/a/new.txt", "x\n");

    assert!(
        quiet(&rx),
        "a folder that turned into a link isn't followed into everything behind it"
    );
}

#[test]
fn a_skills_folder_that_comes_back_as_a_link_is_not_walked() {
    // acme-web's .claude/skills is a real folder when the app opens; a branch
    // switch removes it, and a later one brings it back as a link.
    let home = FakeHome::machine();
    home.write("outside/deep/a/old.txt", "x\n");
    let (_watching, rx) = watch_with_project(&home, names::ACME_WEB);

    std::fs::remove_dir_all(home.join("code/acme-web/.claude/skills")).expect("removes");
    settled(&rx);
    home.link_dir(
        "code/acme-web/.claude/skills",
        LinkTarget::InHome("outside"),
    );
    settled(&rx);
    home.write("outside/deep/a/new.txt", "x\n");

    assert!(
        quiet(&rx),
        "a folder that came back as a link isn't followed into everything behind it"
    );
}

#[test]
fn a_project_settings_folder_that_comes_back_as_a_link_is_not_walked() {
    // acme-web's .claude itself (a folder on the way to its Skills folder) is
    // removed, then comes back as a link to somewhere outside the Project.
    let home = FakeHome::machine();
    home.write("outside/skills/deep/a/old.txt", "x\n");
    let (_watching, rx) = watch_with_project(&home, names::ACME_WEB);

    std::fs::remove_dir_all(home.join("code/acme-web/.claude")).expect("removes");
    settled(&rx);
    home.link_dir("code/acme-web/.claude", LinkTarget::InHome("outside"));
    settled(&rx);
    home.write("outside/skills/deep/a/new.txt", "x\n");

    assert!(
        quiet(&rx),
        "a folder behind a link on the way isn't walked either"
    );
}

#[test]
fn a_global_skills_folder_that_is_a_link_still_refreshes() {
    // A dotfiles setup: ~/.agents/skills links to the user's dotfiles. Links
    // among the user's own settings keep working (#58).
    let home = FakeHome::machine();
    std::fs::create_dir_all(home.join("dotfiles")).expect("creates");
    std::fs::rename(
        home.join(".agents/skills"),
        home.join("dotfiles/agents-skills"),
    )
    .expect("moves");
    home.link_dir(
        ".agents/skills",
        LinkTarget::InHome("dotfiles/agents-skills"),
    );
    let (_watching, rx) = watch(&home);

    home.write(
        "dotfiles/agents-skills/new-skill/SKILL.md",
        "---\nname: new-skill\ndescription: Something new.\n---\n",
    );

    assert!(
        notified(&rx),
        "a Skill added behind the user's own link is noticed"
    );
}

#[test]
fn a_skills_folder_created_mid_session_is_watched_with_everything_in_it() {
    let home = FakeHome::machine();
    let (_watching, rx) = watch_with_project(&home, names::NOTES_CLI);

    home.write(
        "code/notes-cli/.claude/skills/first/SKILL.md",
        "---\nname: first\ndescription: The first.\n---\n",
    );
    settled(&rx);
    home.write(
        "code/notes-cli/.claude/skills/first/references/deep/notes.md",
        "x\n",
    );

    assert!(notified(&rx), "a write deep in the new folder is noticed");
}

// --- ~/.claude.json, which Claude Code rewrites for itself (#98) ---------------

/// Starts watching what the core lists for `home`, as the app does: a write
/// to `~/.claude.json` counts only when the core's digest of what iskillo
/// reads there changed.
fn watch_comparing(home: &FakeHome) -> (Watching, Receiver<()>) {
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let paths = iskillo.watched_paths();
    let (tx, rx) = mpsc::channel();
    let watching = Watching::start_comparing(
        paths,
        QUIET,
        move |path| iskillo.watched_digest(path),
        move || {
            let _ = tx.send(());
        },
    )
    .expect("starts");
    std::thread::sleep(Duration::from_millis(300));
    while rx.try_recv().is_ok() {}
    (watching, rx)
}

/// Rewrites `~/.claude.json` with `change` made to it, as Claude Code does:
/// the whole file written beside it, then renamed over it, so a reader never
/// sees it half written (its CHANGELOG.md: "Fixed config file corruption
/// issue by enforcing atomic writes", and "startup no longer stalls on
/// repeated rename retries when `~/.claude.json` is read-only";
/// anthropics/claude-code 60c5be4). Written in place, a busy machine could
/// pause between emptying the file and filling it for longer than `QUIET`:
/// the watcher then read it empty, a change, and failed these tests (#76).
fn rewrite_claude_json(home: &FakeHome, change: impl FnOnce(&mut serde_json::Value)) {
    let path = home.join(".claude.json");
    let mut state: serde_json::Value =
        serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
    change(&mut state);
    let beside = home.join(".claude.json.tmp");
    std::fs::write(&beside, serde_json::to_string_pretty(&state).unwrap()).unwrap();
    std::fs::rename(&beside, &path).unwrap();
}

#[test]
fn claude_code_writing_its_history_and_counters_is_not_a_change() {
    let home = FakeHome::machine();
    let (_watching, rx) = watch_comparing(&home);

    for n in 43..46 {
        rewrite_claude_json(&home, |state| {
            state["numStartups"] = serde_json::json!(n);
            state["tipsHistory"] = serde_json::json!({ "memory": n });
        });
    }

    assert!(quiet(&rx), "nothing iskillo reads there changed");
}

#[test]
fn a_change_to_an_mcp_server_in_claude_json_is_noticed() {
    let home = FakeHome::machine();
    let (_watching, rx) = watch_comparing(&home);

    rewrite_claude_json(&home, |state| {
        state["mcpServers"]["fetch"] =
            serde_json::json!({ "command": "uvx", "args": ["mcp-server-fetch"] });
    });

    assert!(notified(&rx));
}

#[test]
fn after_writes_that_change_nothing_a_real_change_is_still_noticed_once() {
    let home = FakeHome::machine();
    let (_watching, rx) = watch_comparing(&home);
    rewrite_claude_json(&home, |state| state["numStartups"] = serde_json::json!(50));
    assert!(quiet(&rx));

    rewrite_claude_json(&home, |state| {
        state["mcpServers"]
            .as_object_mut()
            .unwrap()
            .remove("weather");
    });
    assert!(notified(&rx), "the server going is noticed");

    // Counters again, after the change: still nothing.
    rewrite_claude_json(&home, |state| state["numStartups"] = serde_json::json!(51));
    assert!(quiet(&rx));
}

#[test]
fn a_burst_with_counters_and_another_settings_file_still_counts() {
    let home = FakeHome::machine();
    let (_watching, rx) = watch_comparing(&home);

    rewrite_claude_json(&home, |state| state["numStartups"] = serde_json::json!(60));
    home.write(".claude/settings.json", "{ \"model\": \"opus\" }");

    assert!(notified(&rx));
}
