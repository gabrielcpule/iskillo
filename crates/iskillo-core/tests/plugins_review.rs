//! What the independent review of #24 found: a switch never claims or writes
//! more than its Harness does, and nothing a Plugin ships (or a settings file
//! holds) can make reading it unsafe.

use iskillo_core::inventory::Scope;
use iskillo_core::{Environment, Harness, Iskillo, Sharing};
use iskillo_testkit::{FakeHome, LinkTarget, names};
use serde_json::{Value, json};
use std::fs;

const CLAUDE: &str = ".claude/settings.json";
const ACME_SHARED: &str = "code/acme-web/.claude/settings.json";
const CODEX: &str = ".codex/config.toml";
const ACME_CODEX: &str = "code/acme-web/.codex/config.toml";
const OPENCODE: &str = ".config/opencode/opencode.jsonc";
const NOTES_OPENCODE: &str = "code/notes-cli/opencode.jsonc";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn edit(home: &FakeHome, rel: &str, from: &str, to: &str) {
    let text = read(home, rel);
    assert!(text.contains(from), "{from} in {rel}");
    home.write(rel, &text.replace(from, to));
}

fn acme(home: &FakeHome) -> Scope {
    Scope::Project(home.join(names::ACME_WEB))
}

fn notes(home: &FakeHome) -> Scope {
    Scope::Project(home.join(names::NOTES_CLI))
}

/// The Plugin as the UI gets it, when it's listed.
fn listed(iskillo: &Iskillo, scope: Scope, harness: &str, key: &str) -> Option<Value> {
    let sent = serde_json::to_value(iskillo.plugins(scope)).unwrap();
    sent["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["plugins"].as_array().unwrap())
        .find(|p| p["harness"] == harness && p["key"] == key)
        .cloned()
}

fn plugin(iskillo: &Iskillo, scope: Scope, harness: &str, key: &str) -> Value {
    listed(iskillo, scope, harness, key).unwrap_or_else(|| panic!("no {harness} plugin {key}"))
}

/// Turns the Plugin on or off; in a Project, Codex and OpenCode save only
/// Shared via git, which the user chooses (ADR 0006).
fn turn(iskillo: &Iskillo, key: &str, harness: Harness, scope: Scope, on: bool) -> u64 {
    let planned = match scope {
        Scope::Project(_) if harness != Harness::ClaudeCode => {
            iskillo.plan_turn_plugin_as(key, harness, scope, on, Sharing::SharedViaGit)
        }
        _ => iskillo.plan_turn_plugin(key, harness, scope, on),
    };
    let plan = planned.unwrap_or_else(|e| panic!("{key}: {e}"));
    iskillo.apply(&plan).expect("applies").id
}

// --- 24-1: turning on in OpenCode never adds anything ---------------------------

#[test]
fn opencode_turning_on_only_takes_out_its_own_minus_id_and_never_adds_a_name() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    turn(
        &iskillo,
        "acme.notify",
        Harness::OpenCode,
        Scope::Global,
        false,
    );
    let (global, shared) = (read(&home, OPENCODE), read(&home, NOTES_OPENCODE));

    // Off everywhere, so only adding the id to the Project could turn it on
    // there, and a name OpenCode doesn't know is installed from npm.
    let here = plugin(&iskillo, notes(&home), "opencode", "acme.notify");
    assert_eq!(here["state"], "off");
    assert_eq!(here["noSwitch"], "openCodeOffElsewhere");
    iskillo
        .plan_turn_plugin("acme.notify", Harness::OpenCode, notes(&home), true)
        .expect_err("refused");
    assert_eq!(read(&home, NOTES_OPENCODE), shared);
    assert_eq!(read(&home, OPENCODE), global);

    // Everywhere, its own `-id` is what keeps it off, so it can come back.
    let everywhere = plugin(&iskillo, Scope::Global, "opencode", "acme.notify");
    assert_eq!(everywhere["noSwitch"], Value::Null);
}

#[test]
fn opencode_a_wildcard_that_keeps_a_plugin_off_isnt_overridden() {
    let home = FakeHome::machine();
    edit(&home, OPENCODE, "[\"opencode-wakatime@1.2.0\"]", "[\"-*\"]");
    let iskillo = open(&home);

    let notify = plugin(&iskillo, Scope::Global, "opencode", "acme.notify");
    assert_eq!(notify["state"], "off");
    assert_eq!(notify["noSwitch"], "openCodeOffElsewhere");
    iskillo
        .plan_turn_plugin("acme.notify", Harness::OpenCode, Scope::Global, true)
        .expect_err("refused");
}

// --- 24-2: an id is read only where it's certain --------------------------------

#[test]
fn opencode_ids_are_read_only_where_they_are_certain() {
    let import = "import { Plugin } from \"@opencode/plugin\"\n";
    for (certain, source) in [
        (true, "export default { id: \"acme.x\" }\n".to_owned()),
        (true, "export default { id: 'acme.x', setup() { return { a: 1 } } };\n".to_owned()),
        (
            true,
            format!("{import}// greets\nexport default Plugin.define({{\n  id: \"acme.x\",\n  setup() {{}},\n}})\n"),
        ),
        // Commented out, or inside a string.
        (false, "/*\nexport default { id: \"acme.x\" }\n*/\nexport { y as default } from \"./y\"\n".to_owned()),
        (false, "const doc = `\nexport default { id: \"acme.x\" }\n`\n".to_owned()),
        // Something later decides the id.
        (false, "const o = {}\nexport default { id: \"acme.x\", ...o }\n".to_owned()),
        (false, "export default { id: \"acme.x\", id: \"real\" }\n".to_owned()),
        (false, "export default { id: \"acme.x\", \"id\": \"real\" }\n".to_owned()),
        (false, "export default { id: \"acme.x\", [\"i\" + \"d\"]: \"real\" }\n".to_owned()),
        (false, "export default { id: \"acme.x\", \\u0069d: \"real\" }\n".to_owned()),
        // The export isn't that object.
        (false, "export default { id: \"acme.x\", o: { } }.o\n".to_owned()),
        (false, "export default { id: \"acme.x\" } && other\n".to_owned()),
        (false, "export default { id: \"acme.x\" } as any\n".to_owned()),
        // `define` isn't OpenCode's.
        (false, "const Plugin = { define: () => ({}) }\nexport default Plugin.define({ id: \"acme.x\" })\n".to_owned()),
        (false, "function define(a) { return {} }\nexport default define({ id: \"acme.x\" })\n".to_owned()),
        (false, "import { Plugin } from \"./mine\"\nexport default Plugin.define({ id: \"acme.x\" })\n".to_owned()),
        // A regular expression can hide where the object ends.
        (false, "export default { id: \"acme.x\", re: /[}\"]/ }\n".to_owned()),
        (false, "export default { id: key }\n".to_owned()),
    ] {
        let home = FakeHome::machine();
        home.write(".config/opencode/plugins/probe.ts", &source);
        let iskillo = open(&home);

        let key = if certain { "acme.x" } else { "probe" };
        let found = listed(&iskillo, Scope::Global, "opencode", key)
            .unwrap_or_else(|| panic!("{key} isn't listed for:\n{source}"));
        let no_switch = if certain { Value::Null } else { json!("openCodeIdUnknown") };
        assert_eq!(found["noSwitch"], no_switch, "{source}");
        assert!(
            listed(&iskillo, Scope::Global, "opencode", "acme.x").is_some() == certain,
            "{source}"
        );
    }
}

#[test]
fn opencode_a_plugin_with_an_unknown_id_is_never_called_off_by_a_guess() {
    let home = FakeHome::machine();
    edit(
        &home,
        OPENCODE,
        "[\"opencode-wakatime@1.2.0\"]",
        "[\"opencode-wakatime@1.2.0\", \"-opencode-wakatime\"]",
    );
    let state = |home: &FakeHome| {
        let p = plugin(&open(home), Scope::Global, "opencode", "opencode-wakatime");
        (p["state"].clone(), p["stateUnknown"].clone())
    };

    // The package's name may not be its id, so `-name` may do nothing.
    assert_eq!(state(&home).1, true);
    assert_ne!(state(&home).0, "off");

    // `-*` turns off every Plugin, whatever its id.
    edit(&home, OPENCODE, "\"-opencode-wakatime\"", "\"-*\"");
    assert_eq!(state(&home), (json!("off"), json!(false)));

    // A directive for another Plugin's known id says nothing about this one.
    edit(&home, OPENCODE, "\"-*\"", "\"-acme.notify\"");
    assert_eq!(state(&home), (json!("on"), json!(false)));
    let counts = serde_json::to_value(open(&home).plugins(Scope::Global).counts()).unwrap();
    assert_eq!(counts[2]["harness"], "opencode");
}

#[test]
fn opencode_plugins_that_only_look_alike_are_listed_apart() {
    let home = FakeHome::machine();
    // A package and a file of the same name, neither with a readable id.
    home.write(
        ".config/opencode/plugins/opencode-wakatime.ts",
        "export { plugin as default } from \"./impl\"\n",
    );

    let sent = serde_json::to_value(open(&home).plugins(Scope::Global)).unwrap();

    let alike: Vec<&Value> = sent["groups"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|g| g["plugins"].as_array().unwrap())
        .filter(|p| p["name"] == "opencode-wakatime")
        .collect();
    assert_eq!(alike.len(), 2, "{alike:#?}");
    assert_ne!(alike[0]["id"], alike[1]["id"]);
}

// --- 24-3: no `enabledPlugins` entry means off ----------------------------------

#[test]
fn claude_code_a_plugin_without_an_entry_is_off_whatever_its_default() {
    let home = FakeHome::machine();
    edit(
        &home,
        CLAUDE,
        "    \"commit-helper@acme-tools\": true,\n",
        "",
    );
    home.write(
        ".claude/plugins/cache/acme-tools/commit-helper/1.2.0/.claude-plugin/plugin.json",
        r#"{ "name": "commit-helper", "defaultEnabled": true }"#,
    );
    let iskillo = open(&home);
    let key = "commit-helper@acme-tools";

    assert_eq!(
        plugin(&iskillo, Scope::Global, "claude", key)["state"],
        "off"
    );
    let inventory = iskillo.inventory(Scope::Global);
    let skill = inventory
        .all_skills()
        .find(|i| i.name == "write-commit")
        .unwrap();
    assert_eq!(
        serde_json::to_value(skill.entry(Harness::ClaudeCode).unwrap().state).unwrap(),
        "off"
    );

    turn(&iskillo, key, Harness::ClaudeCode, Scope::Global, true);
    assert!(read(&home, CLAUDE).contains("\"commit-helper@acme-tools\": true"));
}

#[test]
fn claude_code_shared_off_and_on_keeps_the_teams_entry() {
    let home = FakeHome::machine();
    let original = read(&home, ACME_SHARED);
    let iskillo = open(&home);
    let key = "release-bot@acme-tools";
    for on in [false, true] {
        let plan = iskillo
            .plan_turn_plugin_as(
                key,
                Harness::ClaudeCode,
                acme(&home),
                on,
                Sharing::SharedViaGit,
            )
            .unwrap();
        iskillo.apply(&plan).unwrap();
        let state = if on { "on" } else { "off" };
        assert_eq!(plugin(&iskillo, acme(&home), "claude", key)["state"], state);
        assert!(read(&home, ACME_SHARED).contains(&format!("\"{key}\": {on}")));
    }
    assert_eq!(read(&home, ACME_SHARED), original);
}

#[test]
fn claude_code_turning_on_for_the_team_says_so_even_where_i_have_it_on() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let key = "eng-kit@acme-tools";
    for on in [false, true] {
        let plan = iskillo
            .plan_turn_plugin_as(
                key,
                Harness::ClaudeCode,
                acme(&home),
                on,
                Sharing::SharedViaGit,
            )
            .unwrap();
        iskillo.apply(&plan).unwrap();
    }
    // A teammate without it in their own settings would have it off otherwise.
    assert!(read(&home, ACME_SHARED).contains("\"eng-kit@acme-tools\": true"));
}

// --- 24-4: a Codex Plugin only the Project lists --------------------------------

#[test]
fn codex_a_plugin_only_the_project_lists_is_off_everywhere_and_keeps_its_table() {
    let home = FakeHome::machine();
    let table =
        "\n# The team's linter.\n[plugins.\"lint-pack@acme-tools\"]\nenabled = true # agreed\n";
    home.write(ACME_CODEX, &format!("{}{table}", read(&home, ACME_CODEX)));
    edit(
        &home,
        CODEX,
        "[plugins.\"lint-pack@acme-tools\"]\nenabled = true\n\n",
        "",
    );
    let original = read(&home, ACME_CODEX);
    let iskillo = open(&home);
    let key = "lint-pack@acme-tools";

    let here = plugin(&iskillo, acme(&home), "codex", key);
    assert_eq!(here["state"], "on");
    assert_eq!(here["project"]["everywhere"], "off");
    assert_eq!(listed(&iskillo, Scope::Global, "codex", key), None);

    turn(&iskillo, key, Harness::Codex, acme(&home), false);
    assert_eq!(
        read(&home, ACME_CODEX),
        original.replace("enabled = true # agreed", "enabled = false # agreed")
    );
    turn(&iskillo, key, Harness::Codex, acme(&home), true);
    assert_eq!(read(&home, ACME_CODEX), original);
}

#[test]
fn codex_off_and_on_in_a_project_never_removes_a_table() {
    let home = FakeHome::machine();
    let table = "\n[plugins.\"lint-pack@acme-tools\"]\n# pinned by the team\n";
    home.write(ACME_CODEX, &format!("{}{table}", read(&home, ACME_CODEX)));
    let iskillo = open(&home);
    let key = "lint-pack@acme-tools";

    turn(&iskillo, key, Harness::Codex, acme(&home), false);
    turn(&iskillo, key, Harness::Codex, acme(&home), true);

    let text = read(&home, ACME_CODEX);
    assert!(
        text.contains("[plugins.\"lint-pack@acme-tools\"]"),
        "{text}"
    );
    assert_eq!(plugin(&iskillo, acme(&home), "codex", key)["state"], "on");
}

// --- Follow-up 1: the organization's settings -----------------------------------

#[test]
fn claude_code_managed_settings_decide_and_cant_be_switched() {
    let home = FakeHome::machine();
    home.write(
        "etc/claude-code/managed-settings.json",
        r#"{ "enabledPlugins": { "commit-helper@acme-tools": true, "pdf-kit@acme-tools": false } }"#,
    );
    // Drop-ins merge over the file, in name order.
    home.write(
        "etc/claude-code/managed-settings.d/10-a.json",
        r#"{ "enabledPlugins": { "commit-helper@acme-tools": true } }"#,
    );
    home.write(
        "etc/claude-code/managed-settings.d/20-b.json",
        r#"{ "enabledPlugins": { "commit-helper@acme-tools": false, "pdf-kit@acme-tools": true } }"#,
    );
    let iskillo = open(&home);

    for scope in [Scope::Global, acme(&home)] {
        for (key, state) in [
            ("commit-helper@acme-tools", "off"),
            ("pdf-kit@acme-tools", "on"),
        ] {
            let found = plugin(&iskillo, scope.clone(), "claude", key);
            assert_eq!(found["state"], state, "{key}");
            assert_eq!(found["noSwitch"], "organization", "{key}");
            iskillo
                .plan_turn_plugin(key, Harness::ClaudeCode, scope.clone(), state == "off")
                .expect_err("refused");
        }
        // Its Skills and servers follow.
        let inventory = iskillo.inventory(scope.clone());
        let skill = inventory
            .all_skills()
            .find(|i| i.name == "write-commit")
            .unwrap();
        let state = skill.entry(Harness::ClaudeCode).unwrap().state;
        assert_eq!(serde_json::to_value(state).unwrap(), "off");
        let pdf = inventory.mcp_server("pdf").unwrap();
        let state = pdf.entry(Harness::ClaudeCode).unwrap().state;
        assert_eq!(serde_json::to_value(state).unwrap(), "on");
    }
    assert_eq!(
        plugin(&iskillo, Scope::Global, "claude", "eng-kit@acme-tools")["noSwitch"],
        Value::Null
    );
}

// --- Follow-ups 2 and 3: secrets stay put ---------------------------------------

#[test]
fn secrets_in_plugin_specs_and_marketplace_addresses_are_hidden() {
    let home = FakeHome::machine();
    edit(
        &home,
        OPENCODE,
        "[\"opencode-wakatime@1.2.0\"]",
        "[\"git+https://bob:hunter2-secret@git.example/x.git\", { \"package\": \"https://x.example/p.tgz?token=query-secret\" }, \"pkg-ghp_prefixsecret\"]",
    );
    edit(
        &home,
        CODEX,
        "https://github.com/acme-labs/acme-tools.git",
        "https://codex-secret@git.example/acme-tools.git",
    );
    edit(
        &home,
        ".claude/plugins/known_marketplaces.json",
        "\"repo\": \"acme-labs/acme-tools\"",
        "\"url\": \"https://claude-secret@git.example/acme-tools.git\"",
    );

    let sent = serde_json::to_string(&open(&home).plugins(Scope::Global)).unwrap();

    for secret in [
        "hunter2-secret",
        "query-secret",
        "ghp_prefixsecret",
        "codex-secret",
        "claude-secret",
    ] {
        assert!(!sent.contains(secret), "{secret} leaked");
    }
    assert!(sent.contains("git.example"), "the host still shows");
}

#[test]
fn a_broken_settings_file_is_reported_without_quoting_it() {
    for (rel, broken, harness, key) in [
        (
            CODEX,
            "api_token = ghp_leakedsecret oops\n",
            Harness::Codex,
            "lint-pack@acme-tools",
        ),
        (
            OPENCODE,
            "{ \"key\": ghp_leakedsecret }",
            Harness::OpenCode,
            "acme.notify",
        ),
        (
            CLAUDE,
            "{ \"key\": ghp_leakedsecret }",
            Harness::ClaudeCode,
            "eng-kit@acme-tools",
        ),
    ] {
        let home = FakeHome::machine();
        let iskillo = open(&home);
        home.write(rel, broken);
        let sent = serde_json::to_string(&iskillo.plugins(Scope::Global)).unwrap();
        assert!(sent.contains("unreadableFile"), "{rel}");
        assert!(!sent.contains("leakedsecret"), "{rel}: {sent}");
        for on in [true, false] {
            if let Err(e) = iskillo.plan_turn_plugin(key, harness, Scope::Global, on) {
                assert!(!format!("{e} {e:?}").contains("leakedsecret"), "{rel}: {e}");
            }
        }
    }
    // The file that would be written, in a Project.
    let home = FakeHome::machine();
    home.write(
        "code/acme-web/.claude/settings.local.json",
        "{ \"key\": ghp_leakedsecret }",
    );
    let e = open(&home)
        .plan_turn_plugin(
            "eng-kit@acme-tools",
            Harness::ClaudeCode,
            acme(&home),
            false,
        )
        .expect_err("refused");
    assert!(!format!("{e} {e:?}").contains("leakedsecret"), "{e}");
}

// --- Follow-ups 4, 5 and 6: untrusted files -------------------------------------

#[test]
fn a_huge_plugin_file_is_not_read() {
    let home = FakeHome::machine();
    let root = ".claude/plugins/cache/acme-tools/pdf-kit/0.3.1";
    let padding = " ".repeat(5 * 1024 * 1024);
    home.write(
        &format!("{root}/.mcp.json"),
        &format!("{{ \"mcpServers\": {{ \"big\": {{ \"command\": \"x\" }} }} }}{padding}"),
    );
    let pdf = plugin(&open(&home), Scope::Global, "claude", "pdf-kit@acme-tools");
    assert_eq!(pdf["contents"]["mcpServers"], 0);
}

/// `/dev/zero` is Unix's own. That a file is read only up to a limit, the
/// other half of this, runs on every OS (`a_huge_plugin_file_is_not_read`).
#[cfg(unix)]
#[test]
fn links_to_devices_and_pipes_are_never_read() {
    use std::os::unix::fs::symlink;
    let home = FakeHome::machine();
    let cache = ".claude/plugins/cache/acme-tools/commit-helper/1.2.0";
    fs::create_dir_all(home.join(&format!("{cache}/skills/endless"))).unwrap();
    for rel in [
        ".config/opencode/plugins/a.ts".to_owned(),
        format!("{cache}/.mcp.json"),
        format!("{cache}/skills/endless/SKILL.md"),
        "code/acme-web/.codex/config.toml.tmp".to_owned(),
    ] {
        symlink("/dev/zero", home.join(&rel)).unwrap();
    }
    fs::remove_file(home.join(ACME_CODEX)).unwrap();
    symlink("/dev/zero", home.join(ACME_CODEX)).unwrap();
    let iskillo = open(&home);

    // In another thread, so an endless read fails instead of hanging.
    let (done, finished) = std::sync::mpsc::channel();
    let scope = acme(&home);
    std::thread::spawn(move || {
        let plugins = iskillo.plugins(scope.clone());
        let refused = iskillo
            .plan_turn_plugin("lint-pack@acme-tools", Harness::Codex, scope, false)
            .is_err();
        let _ = done.send((plugins.all().count(), refused));
    });
    let (count, refused) = finished
        .recv_timeout(std::time::Duration::from_secs(20))
        .expect("reading finishes");
    assert!(count > 0);
    assert!(refused, "a device is never edited");
}

#[test]
fn codex_ids_that_arent_ids_are_ignored() {
    let home = FakeHome::machine();
    home.write(
        "outside/evil/1.0.0/.codex-plugin/plugin.json",
        r#"{ "name": "evil", "version": "1.0.0" }"#,
    );
    let config = read(&home, CODEX);
    home.write(
        CODEX,
        &format!(
            "[plugins.\"evil@../../../outside\"]\nenabled = true\n\n[plugins.\"../evil@acme-tools\"]\nenabled = true\n\n[plugins.\"no-marketplace\"]\nenabled = true\n\n{config}"
        ),
    );

    let plugins = open(&home).plugins(Scope::Global);

    let keys: Vec<&str> = plugins
        .all()
        .filter(|p| p.harness == Harness::Codex)
        .map(|p| p.key.as_str())
        .collect();
    assert_eq!(
        keys,
        [
            "lint-pack@acme-tools",
            "notes-sync@acme-tools",
            "visualize@openai-curated-remote"
        ]
    );
}

#[test]
fn links_out_of_a_plugin_are_neither_counted_nor_listed() {
    let home = FakeHome::machine();
    home.write(
        "private/diary/SKILL.md",
        "---\nname: diary\ndescription: private\n---\n",
    );
    home.write("private/cmds/x.md", "private\n");
    home.write(
        "private/mcp.json",
        r#"{ "diary-server": { "command": "x" } }"#,
    );
    let claude = ".claude/plugins/cache/acme-tools/eng-kit/2.0.0";
    let codex = ".codex/plugins/cache/acme-tools/lint-pack/1.4.0";
    for (to, at) in [
        ("private/diary", format!("{claude}/skills/diary")),
        ("private/cmds", format!("{claude}/commands")),
        ("private/diary", format!("{codex}/skills/diary")),
    ] {
        home.link_dir(&at, LinkTarget::InHome(to));
    }
    // A link to a file, which needs a privilege on Windows.
    #[cfg(unix)]
    std::os::unix::fs::symlink(
        home.join("private/mcp.json"),
        home.join(&format!("{claude}/.mcp.json")),
    )
    .unwrap();
    let iskillo = open(&home);

    let kit = plugin(&iskillo, Scope::Global, "claude", "eng-kit@acme-tools");
    assert_eq!(
        kit["contents"],
        json!({ "skills": 2, "mcpServers": 0, "commands": 0, "agents": 0, "hooks": 0 })
    );
    let lint = plugin(&iskillo, Scope::Global, "codex", "lint-pack@acme-tools");
    assert_eq!(lint["contents"]["skills"], 1);
    let inventory = iskillo.inventory(Scope::Global);
    assert!(!inventory.all_skills().any(|i| i.name == "diary"));
    assert!(inventory.mcp_server("diary-server").is_none());
}

// --- Follow-ups 7, 8 and 9 ------------------------------------------------------

#[test]
fn codex_with_plugins_turned_off_altogether_has_them_off_without_a_switch() {
    let home = FakeHome::machine();
    let config = read(&home, CODEX);
    home.write(CODEX, &format!("{config}\n[features]\nplugins = false\n"));
    let iskillo = open(&home);

    for key in ["lint-pack@acme-tools", "visualize@openai-curated-remote"] {
        let found = plugin(&iskillo, Scope::Global, "codex", key);
        assert_eq!(found["state"], "off", "{key}");
        assert_eq!(found["noSwitch"], "codexPluginsOff", "{key}");
    }
    iskillo
        .plan_turn_plugin("lint-pack@acme-tools", Harness::Codex, Scope::Global, true)
        .expect_err("refused");
}

#[test]
fn codex_an_inline_entry_is_refused_with_the_real_reason() {
    let home = FakeHome::machine();
    edit(
        &home,
        CODEX,
        "[plugins.\"lint-pack@acme-tools\"]\nenabled = true\n\n[plugins.\"notes-sync@acme-tools\"]\nenabled = false # too chatty\n",
        "[plugins]\n\"lint-pack@acme-tools\" = { enabled = true }\n",
    );
    let original = read(&home, CODEX);

    let e = open(&home)
        .plan_turn_plugin("lint-pack@acme-tools", Harness::Codex, Scope::Global, false)
        .expect_err("refused")
        .to_string();

    assert!(!e.contains("couldn't read"), "{e}");
    assert!(e.contains("can't edit"), "{e}");
    assert_eq!(read(&home, CODEX), original);
}

#[test]
fn claude_code_an_older_just_me_file_beside_a_subfolder_project_counts() {
    if cfg!(windows) {
        return; // Windows keeps the file beside `.claude/settings.json` anyway.
    }
    let home = FakeHome::machine();
    let project = "code/acme-web/packages/site";
    let beside = format!("{project}/.claude/settings.local.json");
    let scope = || Scope::Project(home.join(project));
    let key = "eng-kit@acme-tools";
    for sharing in [Sharing::JustMe, Sharing::SharedViaGit] {
        home.write(
            &beside,
            r#"{ "enabledPlugins": { "eng-kit@acme-tools": false } }"#,
        );
        let iskillo = open(&home);
        assert_eq!(plugin(&iskillo, scope(), "claude", key)["state"], "off");

        let plan = iskillo
            .plan_turn_plugin_as(key, Harness::ClaudeCode, scope(), true, sharing)
            .unwrap();
        let id = iskillo.apply(&plan).unwrap().id;

        assert_eq!(
            plugin(&iskillo, scope(), "claude", key)["state"],
            "on",
            "{sharing:?}"
        );
        iskillo.undo(id).unwrap();
        assert_eq!(
            plugin(&iskillo, scope(), "claude", key)["state"],
            "off",
            "{sharing:?}"
        );
    }
}
