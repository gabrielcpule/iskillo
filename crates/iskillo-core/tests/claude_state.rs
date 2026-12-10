//! Claude Code rewrites `~/.claude.json` about once a minute while a session
//! is open (history, counters), so the app must not read the setup again, or
//! run Check my setup again, for every write (#98). `Iskillo::watched_digest`
//! changes exactly when what iskillo reads there does.

use iskillo_core::inventory::Scope;
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::{FakeHome, names};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn state_path(home: &FakeHome) -> PathBuf {
    home.path().join(".claude.json")
}

fn digest(home: &FakeHome) -> u64 {
    open(home)
        .watched_digest(&state_path(home))
        .expect("~/.claude.json has a digest")
}

fn state(home: &FakeHome) -> Value {
    serde_json::from_str(&std::fs::read_to_string(state_path(home)).unwrap()).unwrap()
}

fn edit(home: &FakeHome, change: impl FnOnce(&mut Value)) {
    let mut state = state(home);
    change(&mut state);
    std::fs::write(
        state_path(home),
        serde_json::to_string_pretty(&state).unwrap(),
    )
    .unwrap();
}

/// The acme-web Project's key in `~/.claude.json`, written the way the
/// fixture writes it (`FakeHome::join`, native separators: on Windows,
/// `Path::join("code/acme-web")` would keep the `/` and name another key).
fn acme(home: &FakeHome) -> String {
    home.join(names::ACME_WEB).to_string_lossy().into_owned()
}

/// `projects.<key>` in `state`, which must be there: indexing a missing key
/// with `[]` would add a Project, and the digest would change for that.
fn project<'a>(state: &'a mut Value, key: &str) -> &'a mut Value {
    state["projects"]
        .as_object_mut()
        .expect("a projects object")
        .get_mut(key)
        .unwrap_or_else(|| panic!("no Project {key:?} in ~/.claude.json"))
}

/// Everything iskillo shows that reads `~/.claude.json`: the inventory (MCP
/// Servers included) everywhere and in each Project, the Projects list, and
/// Check my setup.
fn everything_shown(home: &FakeHome) -> Value {
    let iskillo = open(home);
    let projects = iskillo.projects();
    let mut inventories = vec![serde_json::to_value(iskillo.inventory(Scope::Global)).unwrap()];
    for project in &projects.projects {
        let scope = Scope::Project(project.folder.path.clone());
        inventories.push(serde_json::to_value(iskillo.inventory(scope)).unwrap());
    }
    json!({
        "projects": serde_json::to_value(&projects).unwrap(),
        "inventories": inventories,
        "check": serde_json::to_value(iskillo.check_my_setup()).unwrap(),
    })
}

#[test]
fn history_and_counters_leave_the_digest_and_everything_shown_the_same() {
    let home = FakeHome::machine();
    let (before, shown) = (digest(&home), everything_shown(&home));
    let acme = acme(&home);

    edit(&home, |state| {
        state["numStartups"] = json!(43);
        state["tipsHistory"] = json!({ "memory": 12 });
        state["cachedStatsigGates"] = json!({ "gate": true });
        let project = project(state, &acme);
        project["lastCost"] = json!(1.25);
        project["lastSessionId"] = json!("0b5c2f1e-1111-4a2b-9c3d-000000000002");
        project["history"] = json!([{ "display": "fix the login" }]);
        project["hasTrustDialogAccepted"] = json!(false);
    });

    assert_eq!(digest(&home), before);
    assert_eq!(everything_shown(&home), shown);
}

#[test]
fn the_same_keys_in_another_order_have_the_same_digest() {
    let home = FakeHome::machine();
    let before = digest(&home);
    let text = std::fs::read_to_string(state_path(&home)).unwrap();
    // Top-level keys turned around, by hand: serde_json keeps their order.
    let Value::Object(map) = serde_json::from_str::<Value>(&text).unwrap() else {
        panic!("an object");
    };
    let reversed: Vec<String> = map
        .iter()
        .rev()
        .map(|(k, v)| format!("{}: {v}", Value::String(k.clone())))
        .collect();
    std::fs::write(state_path(&home), format!("{{{}}}", reversed.join(","))).unwrap();

    assert_eq!(digest(&home), before);
}

/// A change to `~/.claude.json`, given the acme-web Project's key there.
type Change = dyn Fn(&mut Value, &str);

#[test]
fn a_change_to_anything_iskillo_reads_there_changes_the_digest() {
    let changes: Vec<(&str, Box<Change>)> = vec![
        (
            "a user MCP server",
            Box::new(|s, _| {
                s["mcpServers"]["weather"]["args"] = json!(["-y", "weather-mcp@1.5.0"])
            }),
        ),
        (
            "a new user MCP server",
            Box::new(|s, _| s["mcpServers"]["new"] = json!({ "command": "uvx" })),
        ),
        (
            "a Project's local MCP server",
            Box::new(|s, acme| project(s, acme)["mcpServers"]["acme-db"]["command"] = json!("bun")),
        ),
        (
            "a Project's off switches",
            Box::new(|s, acme| project(s, acme)["disabledMcpServers"] = json!([])),
        ),
        (
            "claude.ai connectors",
            Box::new(|s, _| {
                s["claudeAiMcpEverConnected"] = json!(["claude.ai Calendar", "claude.ai Gmail"])
            }),
        ),
        (
            "a new Project",
            Box::new(|s, _| s["projects"]["/somewhere/new"] = json!({ "allowedTools": [] })),
        ),
        (
            "when a Project was last used",
            Box::new(|s, acme| project(s, acme)["lastStartTime"] = json!(1790000000000u64)),
        ),
    ];
    for (what, change) in changes {
        let home = FakeHome::machine();
        let before = digest(&home);
        let acme = acme(&home);
        edit(&home, |state| change(state, &acme));
        assert_ne!(digest(&home), before, "{what} changes the digest");
    }
}

#[test]
fn the_file_going_or_breaking_changes_the_digest() {
    let home = FakeHome::machine();
    let before = digest(&home);

    std::fs::write(state_path(&home), "{ \"mcpServers\": oops }").unwrap();
    let broken = digest(&home);
    assert_ne!(broken, before);

    std::fs::remove_file(state_path(&home)).unwrap();
    let gone = digest(&home);
    assert_ne!(gone, before);
    assert_ne!(gone, broken);
}

#[test]
fn every_other_watched_path_has_no_digest_so_any_change_to_it_counts() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let mut paths = iskillo.watched_paths();
    paths.extend(iskillo.watched_paths_in(&home.join(names::ACME_WEB)));
    let with_digest: Vec<&Path> = paths
        .iter()
        .map(|watched| watched.path.path.as_path())
        .filter(|path| iskillo.watched_digest(path).is_some())
        .collect();

    assert_eq!(with_digest, vec![state_path(&home).as_path()]);
}

/// Every module of the core that names `~/.claude.json` (by its name or one of
/// the constants for it), and why it may. A new reader must read through
/// `claude_state::read`, so the digest covers what it reads; add it here
/// only if it doesn't read the file for what iskillo shows.
const NAMES_THE_FILE: [(&str, &str); 10] = [
    ("claude_state.rs", "reads it: the only reader"),
    ("lib.rs", "watched_digest compares the path"),
    (
        "mcp/claude_code.rs",
        "the constant, and where its problems point",
    ),
    ("mcp/mod.rs", "the constant"),
    (
        "mcp/turn.rs",
        "an MCP switch writes it, reading it whole to edit it",
    ),
    (
        "install_mcp.rs",
        "an install writes it, reading it whole to edit it",
    ),
    ("setup_scan.rs", "names it as where a server is defined"),
    ("watch.rs", "lists it to watch"),
    ("read.rs", "its size limit"),
    ("detect.rs", "shows it as Claude Code's settings"),
];

#[test]
fn only_known_modules_name_the_file_so_every_reader_goes_through_the_digest() {
    let src = Path::new(env!("CARGO_MANIFEST_DIR")).join("src");
    let mut naming: Vec<String> = Vec::new();
    let mut stack = vec![src.clone()];
    while let Some(dir) = stack.pop() {
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                stack.push(path);
                continue;
            }
            if path.extension().is_none_or(|e| e != "rs") {
                continue;
            }
            let text = std::fs::read_to_string(&path).unwrap();
            let names = text.lines().any(|line| {
                let code = line.split("//").next().unwrap_or("");
                code.contains("\".claude.json\"")
                    || code.contains("STATE_FILE")
                    || code.contains("claude_state::FILE")
            });
            if names {
                let rel = path.strip_prefix(&src).unwrap();
                let rel: Vec<_> = rel.iter().map(|p| p.to_string_lossy()).collect();
                naming.push(rel.join("/"));
            }
        }
    }
    naming.sort();
    let mut known: Vec<String> = NAMES_THE_FILE.iter().map(|(m, _)| m.to_string()).collect();
    known.sort();
    assert_eq!(
        naming, known,
        "a module that reads ~/.claude.json for what iskillo shows must read it through claude_state::read"
    );
}
