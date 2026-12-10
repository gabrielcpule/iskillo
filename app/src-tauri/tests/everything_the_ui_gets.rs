//! Every value the app sends the webview (and the CLI's `--json`) is a core
//! type serialized (#79). This drives every read and every change the app
//! offers on the machine fixture, whose settings hold fixture secrets: Check
//! my setup with its progress (#98), each MCP Server, Plugin and Skill
//! switch, Use Everywhere, Pin, setup fix and Uninstall, then Activity, every
//! Undo and Clear history (#45), and searches what each returns for them.
//! Activity entries are checked whole (as `iskillo activity --json` prints
//! them) and as the webview gets them (`ShownEntry`, without the keys'
//! values). A regression guard from the #79 review.

use iskillo_app_lib::history;
use iskillo_core::inventory::{Scope, State};
use iskillo_core::{ActivityEntry, Environment, Harness, Iskillo, Sharing, ShownEntry};
use iskillo_testkit::{FakeHome, names};
use serde::Serialize;

const SECRETS: [&str; 3] = [
    "wx-fixture-secret-0001",
    "docs-fixture-secret-0002",
    "acme-fixture-secret-0003",
];

fn clean(what: &str, sent: &impl Serialize) {
    let text = serde_json::to_string(sent).expect("serializes");
    for (n, planted) in SECRETS.iter().enumerate() {
        assert!(
            !text.contains(planted),
            "{what} sends planted value #{n} of SECRETS"
        );
    }
}

/// An Activity entry, whole and as the webview gets it, which has no
/// `edits`.
fn clean_entry(what: &str, entry: &ActivityEntry) {
    clean(what, entry);
    let shown = serde_json::to_value(ShownEntry::from(entry.clone())).unwrap();
    clean(what, &shown);
    for file in shown["files"].as_array().expect("files") {
        assert_eq!(file.get("edits"), None, "{what} sends the keys' values");
    }
}

fn clean_err(what: &str, err: &impl std::fmt::Display) {
    let text = err.to_string();
    for (n, planted) in SECRETS.iter().enumerate() {
        assert!(
            !text.contains(planted),
            "{what} error says planted value #{n} of SECRETS"
        );
    }
}

#[test]
fn nothing_any_read_or_switch_returns_holds_a_secret() {
    let home = FakeHome::machine();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let scopes = [
        Scope::Global,
        Scope::Project(home.join(names::ACME_WEB)),
        Scope::Project(home.join(names::NOTES_CLI)),
    ];
    let mut applied = 0;

    clean("projects", &iskillo.projects());
    clean("check_my_setup", &iskillo.check_my_setup());
    // What `check_setup` sends through its progress Channel (#98), and its
    // result: no secret, and no path in what it says it's reading.
    let mut progress = Vec::new();
    let check = iskillo.check_my_setup_with(&mut |p| progress.push(p.clone()));
    clean("check_setup", &check);
    assert!(progress.len() > 2, "{progress:?}");
    let home_text = home.path().display().to_string();
    for sent in &progress {
        clean("check_setup progress", sent);
        let text = serde_json::to_string(sent).unwrap();
        assert!(!text.contains(&home_text), "progress names a path: {text}");
        if let Some(reading) = &sent.reading {
            assert!(
                !reading.starts_with(['/', '~', '\\']),
                "progress names a path: {reading}"
            );
        }
    }
    for scope in &scopes {
        let inventory = iskillo.inventory(scope.clone());
        clean("inventory", &inventory);
        clean("plugins", &iskillo.plugins(scope.clone()));
        clean("bundles", &iskillo.bundles(scope.clone()));
        for item in inventory.all_skills() {
            clean("item_detail", &iskillo.item_detail(&item.id, scope.clone()));
        }
        // Every MCP server switch, each way, each sharing.
        for group in &inventory.mcp_servers {
            for server in &group.items {
                clean(
                    "item_detail (mcp)",
                    &iskillo.item_detail(&server.id, scope.clone()),
                );
                for entry in &server.harnesses {
                    let on = entry.state != State::On;
                    let plans = [
                        iskillo.plan_mcp_turn(&server.id, entry.harness, scope.clone(), on),
                        iskillo.plan_mcp_turn_as(
                            &server.id,
                            entry.harness,
                            scope.clone(),
                            on,
                            Sharing::JustMe,
                        ),
                        iskillo.plan_mcp_turn_as(
                            &server.id,
                            entry.harness,
                            scope.clone(),
                            on,
                            Sharing::SharedViaGit,
                        ),
                    ];
                    for plan in plans {
                        match plan {
                            Ok(plan) => {
                                clean("mcp plan", &plan);
                                match iskillo.apply(&plan) {
                                    Ok(entry) => {
                                        applied += 1;
                                        clean_entry("set_mcp_state", &entry);
                                        break;
                                    }
                                    Err(e) => clean_err("set_mcp_state", &e),
                                }
                            }
                            Err(e) => clean_err("plan_mcp_turn", &e),
                        }
                    }
                }
            }
        }
        // Every Plugin switch.
        let plugins = iskillo.plugins(scope.clone());
        for plugin in plugins.all() {
            let on = plugin.state != State::On;
            for plan in [
                iskillo.plan_turn_plugin(&plugin.id, plugin.harness, scope.clone(), on),
                iskillo.plan_turn_plugin_as(
                    &plugin.id,
                    plugin.harness,
                    scope.clone(),
                    on,
                    Sharing::SharedViaGit,
                ),
            ] {
                match plan {
                    Ok(plan) => match iskillo.apply(&plan) {
                        Ok(entry) => {
                            applied += 1;
                            clean_entry("set_plugin_state", &entry);
                            break;
                        }
                        Err(e) => clean_err("set_plugin_state", &e),
                    },
                    Err(e) => clean_err("plan_turn_plugin", &e),
                }
            }
        }
        // Every Skill switch and Use Everywhere.
        let inventory = iskillo.inventory(scope.clone());
        for item in inventory.all_skills() {
            for entry in &item.harnesses {
                let on = entry.state != State::On;
                for plan in [
                    iskillo.plan_turn(&item.id, entry.harness, scope.clone(), on),
                    iskillo.plan_turn_as(
                        &item.id,
                        entry.harness,
                        scope.clone(),
                        on,
                        Sharing::SharedViaGit,
                    ),
                ] {
                    match plan {
                        Ok(plan) => match iskillo.apply(&plan) {
                            Ok(entry) => {
                                applied += 1;
                                clean_entry("set_skill_state", &entry);
                                break;
                            }
                            Err(e) => clean_err("set_skill_state", &e),
                        },
                        Err(e) => clean_err("plan_turn", &e),
                    }
                }
                if matches!(scope, Scope::Project(_)) {
                    match iskillo.plan_use_everywhere_shared(&item.id, entry.harness, scope.clone())
                    {
                        Ok(plan) => match iskillo.apply(&plan) {
                            Ok(entry) => {
                                applied += 1;
                                clean_entry("use_everywhere", &entry)
                            }
                            Err(e) => clean_err("use_everywhere", &e),
                        },
                        Err(e) => clean_err("plan_use_everywhere", &e),
                    }
                }
            }
        }
    }
    // Pins, setup fixes, uninstalls.
    for item in iskillo.inventory(Scope::Global).all_skills() {
        for harness in [Harness::ClaudeCode, Harness::Codex] {
            if let Ok(plan) = iskillo.plan_pin(&item.id, harness)
                && let Ok(entry) = iskillo.apply(&plan)
            {
                applied += 1;
                clean_entry("pin", &entry);
            }
        }
    }
    for finding in iskillo.check_my_setup().findings {
        if let Ok(plan) = iskillo.plan_setup_fix(&finding.id)
            && let Ok(entry) = iskillo.apply(&plan)
        {
            applied += 1;
            clean_entry("fix_setup_finding", &entry);
        }
    }
    for item in iskillo.inventory(Scope::Global).all_skills() {
        if let Ok(plan) = iskillo.plan_uninstall(&item.id) {
            clean("plan_uninstall", &plan);
            if let Ok(entry) = iskillo.uninstall(&plan) {
                applied += 1;
                clean_entry("uninstall", &entry);
            }
        }
    }
    assert!(applied > 20, "only {applied} changes were made");

    let activity = iskillo.activity().expect("activity");
    for entry in &activity {
        clean_entry("list_activity", entry);
    }
    for entry in activity.iter().rev() {
        match iskillo.undo(entry.id) {
            Ok(undone) => clean_entry("undo_activity", &undone),
            Err(e) => clean_err("undo_activity", &e),
        }
    }
    clean(
        "list_activity after undo",
        &iskillo.activity().expect("activity"),
    );

    // Settings' Clear history (#45): its preview and result, then Activity
    // with the cleared entries marked, as the webview gets it.
    let preview = history::preview(&iskillo).expect("plan_clear_history");
    clean("plan_clear_history", &preview);
    assert!(!preview.entries.is_empty(), "{preview:?}");
    let cleared = history::clear(&iskillo, &preview).expect("clear_history");
    clean("clear_history", &cleared);
    let after = iskillo.activity().expect("activity");
    for entry in &after {
        clean_entry("list_activity after clear_history", entry);
    }
    let marked: Vec<&ActivityEntry> = after
        .iter()
        .filter(|entry| entry.history_cleared_at.is_some())
        .collect();
    assert_eq!(marked.len(), cleared.entries.len());
    for entry in marked {
        let shown = serde_json::to_value(ShownEntry::from(entry.clone())).unwrap();
        assert!(shown["historyClearedAt"].is_string(), "{shown}");
        if let Err(e) = iskillo.undo(entry.id) {
            clean_err("undo_activity after clear_history", &e);
        }
    }
    eprintln!(
        "applied {applied} changes, {} Activity entries",
        activity.len()
    );
}

/// Odd places a secret sits: an argument, a URL's password, Codex's
/// `http_headers` and `env_http_headers`, an OpenCode header.
#[test]
fn secrets_in_arguments_urls_and_headers_reach_nothing_the_ui_gets() {
    const ODD: [&str; 5] = [
        "SECRETX1-arg",
        "SECRETX2-pass",
        "SECRETX3-hdr",
        "SECRETX4-ochdr",
        "SECRETX5-argeq",
    ];
    let home = FakeHome::machine();
    home.write(
        ".codex/config.toml",
        r#"[mcp_servers.odd]
command = "npx"
args = ["-y", "odd-mcp@1.0.0", "--api-key", "SECRETX1-arg", "--token=SECRETX5-argeq"]

[mcp_servers.remote]
url = "https://me:SECRETX2-pass@mcp.odd.invalid/mcp"
http_headers = { Authorization = "Bearer SECRETX3-hdr" }
"#,
    );
    home.write(
        ".config/opencode/opencode.jsonc",
        r#"{ "mcp": { "odd": { "type": "remote", "url": "https://mcp.odd.invalid/x", "headers": { "X-Api-Key": "SECRETX4-ochdr" } } } }"#,
    );
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    let check = |what: &str, sent: &dyn erased::Ser| {
        let text = sent.json();
        for (n, planted) in ODD.iter().enumerate() {
            assert!(
                !text.contains(planted),
                "{what} sends planted value #{n} of ODD"
            );
        }
    };
    let inventory = iskillo.inventory(Scope::Global);
    check("inventory", &inventory);
    check("check_my_setup", &iskillo.check_my_setup());
    for group in &inventory.mcp_servers {
        for server in &group.items {
            check(
                "item_detail",
                &iskillo.item_detail(&server.id, Scope::Global),
            );
            for entry in &server.harnesses {
                for on in [false, true] {
                    if let Ok(plan) =
                        iskillo.plan_mcp_turn(&server.id, entry.harness, Scope::Global, on)
                    {
                        check("plan", &plan);
                        let made = iskillo.apply(&plan).expect("applies");
                        check("set_mcp_state", &made);
                    }
                }
            }
        }
    }
    let activity = iskillo.activity().unwrap();
    assert!(!activity.is_empty());
    check("list_activity", &activity);
    for entry in &activity {
        check("undo", &iskillo.undo(entry.id).map_err(|e| e.to_string()));
    }
}

mod erased {
    pub trait Ser {
        fn json(&self) -> String;
    }
    impl<T: serde::Serialize> Ser for T {
        fn json(&self) -> String {
            serde_json::to_string(self).unwrap()
        }
    }
}
