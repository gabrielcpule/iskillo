//! The four tools iskillo knows as Bundles, installed into a fake home the
//! way each one's own installer leaves a machine, plus two tools only the
//! heuristics recognise. Each function adds to whatever the home already
//! has: JSON files are merged, not replaced.
//!
//! What each installer writes is taken from its repository (see each
//! definition in `crates/iskillo-core/rules/bundles/`); only the parts
//! iskillo reads are written.

use crate::{FakeHome, LinkTarget};
use serde_json::{Value, json};
use std::fs;

/// The folder [`with_bundles`] puts on the stand-in `PATH`, relative to the
/// home: where a global `npm install` puts `caveman`.
pub const PATH_FOLDER: &str = "opt/node/bin";

/// The machine-shaped fixture with all four known tools installed and the
/// two only heuristics recognise. Pass [`PATH_FOLDER`] (joined to the home)
/// as the environment's program folders.
pub fn with_bundles() -> FakeHome {
    let home = FakeHome::machine();
    headroom(&home);
    rtk(&home);
    graphify(&home);
    caveman(&home);
    tokenwise(&home);
    lintel(&home);
    home
}

/// Merges `patch` into the JSON object in `rel` (creating it): objects are
/// merged key by key, arrays are appended to, anything else is replaced.
pub fn merge_json(home: &FakeHome, rel: &str, patch: Value) {
    let path = home.join(rel);
    let mut value = fs::read_to_string(&path)
        .ok()
        .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        .unwrap_or_else(|| json!({}));
    merge(&mut value, patch);
    home.write(
        rel,
        &(serde_json::to_string_pretty(&value).expect("serializes") + "\n"),
    );
}

fn merge(into: &mut Value, patch: Value) {
    match (into, patch) {
        (Value::Object(into), Value::Object(patch)) => {
            for (key, value) in patch {
                match into.get_mut(&key) {
                    Some(existing) => merge(existing, value),
                    None => {
                        into.insert(key, value);
                    }
                }
            }
        }
        (Value::Array(into), Value::Array(patch)) => into.extend(patch),
        (into, patch) => *into = patch,
    }
}

/// Appends `text` to the file in `rel` (creating it).
pub fn append(home: &FakeHome, rel: &str, text: &str) {
    let before = fs::read_to_string(home.join(rel)).unwrap_or_default();
    home.write(rel, &format!("{before}{text}"));
}

/// A program file, as an installer leaves one; never run.
pub fn program(home: &FakeHome, rel: &str) {
    home.write(rel, "#!/bin/sh\n# a stand-in program; tests never run it\n");
}

/// A Claude Code Plugin installed for the user from `marketplace`, on, with
/// its manifest at `version`. Returns its folder, relative to the home.
pub fn claude_plugin(
    home: &FakeHome,
    name: &str,
    marketplace: &str,
    version: &str,
    repo: &str,
) -> String {
    let folder = format!(".claude/plugins/cache/{marketplace}/{name}/{version}");
    home.write(
        &format!("{folder}/.claude-plugin/plugin.json"),
        &format!("{{ \"name\": \"{name}\", \"version\": \"{version}\" }}\n"),
    );
    let install_path = home.join(&folder).display().to_string();
    merge_json(
        home,
        ".claude/plugins/installed_plugins.json",
        json!({ "version": 2, "plugins": { format!("{name}@{marketplace}"): [ {
            "scope": "user",
            "installPath": install_path,
            "version": version,
            "installedAt": "2026-11-01T10:00:00.000Z",
            "lastUpdated": "2026-11-01T10:00:00.000Z"
        } ] } }),
    );
    let location = home
        .join(&format!(".claude/plugins/marketplaces/{marketplace}"))
        .display()
        .to_string();
    merge_json(
        home,
        ".claude/plugins/known_marketplaces.json",
        json!({ marketplace: {
            "source": { "source": "github", "repo": repo },
            "installLocation": location,
            "lastUpdated": "2026-11-20T12:00:00.000Z"
        } }),
    );
    merge_json(
        home,
        ".claude/settings.json",
        json!({ "enabledPlugins": { format!("{name}@{marketplace}"): true } }),
    );
    folder
}

/// A hook in a Claude Code settings file or a Codex `hooks.json`.
pub fn settings_hook(home: &FakeHome, rel: &str, event: &str, command: &str) {
    merge_json(
        home,
        rel,
        json!({ "hooks": { event: [ { "matcher": "Bash", "hooks": [ { "type": "command", "command": command } ] } ] } }),
    );
}

/// headroom (headroomlabs-ai/headroom): the `headroom` program, its
/// Plugins `headroom` (startup hooks and a `bin/` launcher) and
/// `headroom-skill` from `headroom-marketplace`, and its MCP server.
pub fn headroom(home: &FakeHome) {
    program(home, ".local/bin/headroom");
    let repo = "headroomlabs-ai/headroom";
    let hooks = claude_plugin(home, "headroom", "headroom-marketplace", "0.45.0", repo);
    home.write(
        &format!("{hooks}/hooks/hooks.json"),
        r#"{ "hooks": {
  "SessionStart": [ { "matcher": "startup|resume", "hooks": [ { "type": "command", "command": "headroom init hook ensure" } ] } ],
  "PreToolUse": [ { "matcher": "Bash", "hooks": [ { "type": "command", "command": "headroom init hook ensure" } ] } ]
} }
"#,
    );
    program(home, &format!("{hooks}/bin/headroom-hook.sh"));
    let skill = claude_plugin(
        home,
        "headroom-skill",
        "headroom-marketplace",
        "0.45.0",
        repo,
    );
    home.write(
        &format!("{skill}/skills/headroom/SKILL.md"),
        "---\nname: headroom\ndescription: Add headroom compress() to an app.\n---\n",
    );
    merge_json(
        home,
        ".claude.json",
        json!({ "mcpServers": { "headroom": { "type": "stdio", "command": "headroom", "args": ["mcp", "serve"] } } }),
    );
}

/// RTK (rtk-ai/rtk): the `rtk` program, its Claude Code and Codex hooks,
/// `RTK.md` included from `CLAUDE.md` and Codex's `AGENTS.md`, and its
/// OpenCode Plugin file.
pub fn rtk(home: &FakeHome) {
    program(home, ".cargo/bin/rtk");
    settings_hook(
        home,
        ".claude/settings.json",
        "PreToolUse",
        "rtk hook claude",
    );
    home.write(".claude/RTK.md", "# RTK\n");
    append(home, ".claude/CLAUDE.md", "@RTK.md\n");
    settings_hook(home, ".codex/hooks.json", "PreToolUse", "rtk hook codex");
    home.write(".codex/RTK.md", "# RTK\n");
    let rtk_md = home.join(".codex/RTK.md").display().to_string();
    append(home, ".codex/AGENTS.md", &format!("@{rtk_md}\n"));
    home.write(
        ".config/opencode/plugins/rtk.ts",
        "export default {\n  id: \"rtk\",\n  server: async () => ({}),\n}\n",
    );
}

/// graphify (Graphify-Labs/graphify): the `graphify` program, its Skill in
/// Claude Code's folder and its section in `CLAUDE.md`.
pub fn graphify(home: &FakeHome) {
    program(home, ".local/bin/graphify");
    home.write(
        ".claude/skills/graphify/SKILL.md",
        "---\nname: graphify\ndescription: Turn a folder into a knowledge graph.\n---\n",
    );
    append(
        home,
        ".claude/CLAUDE.md",
        "\n## graphify\n\nThis project has a graphify knowledge graph.\n",
    );
}

/// caveman (JuliusBrussee/caveman): two of its Skills from `npx skills add
/// JuliusBrussee/caveman -g`, its OpenCode folder Plugin, and the `caveman`
/// program in [`PATH_FOLDER`].
pub fn caveman(home: &FakeHome) {
    program(home, &format!("{PATH_FOLDER}/caveman"));
    home.write(
        ".config/opencode/plugins/caveman/package.json",
        "{ \"name\": \"caveman-opencode\", \"main\": \"plugin.js\" }\n",
    );
    home.write(
        ".config/opencode/plugins/caveman/server.js",
        "export default { id: \"caveman\", server: async () => ({}) }\n",
    );
    // Its installer also lists "./plugins/caveman" in opencode.json's `plugin`;
    // left out here because the Plugins list then shows the folder twice
    // (a follow-up for the OpenCode adapter, not for Bundles).
    for name in ["caveman", "caveman-commit"] {
        home.write(
            &format!(".agents/skills/{name}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: Talk like caveman.\n---\n"),
        );
        home.link_dir(
            &format!(".claude/skills/{name}"),
            LinkTarget::Relative(&format!("../../.agents/skills/{name}")),
        );
        merge_json(
            home,
            ".agents/.skill-lock.json",
            json!({ "version": 3, "skills": { name: {
                "source": "JuliusBrussee/caveman",
                "sourceType": "github",
                "sourceUrl": "https://github.com/JuliusBrussee/caveman.git",
                "skillPath": format!("skills/{name}/SKILL.md"),
                "skillFolderHash": "4d5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f70",
                "installedAt": "2026-11-02T09:00:00.000Z",
                "updatedAt": "2026-11-02T09:00:00.000Z"
            } } }),
        );
    }
}

/// tokenwise (invented): a Claude Code Plugin with hooks and a program in
/// its `bin/`, from its own marketplace, which only the "Plugin with a
/// program and hooks" heuristic recognises; plus a Skill from the same
/// repository through `npx skills`.
pub fn tokenwise(home: &FakeHome) {
    let folder = claude_plugin(
        home,
        "tokenwise",
        "tokenwise",
        "1.0.0",
        "tokenwise-dev/tokenwise",
    );
    home.write(
        &format!("{folder}/hooks/hooks.json"),
        r#"{ "hooks": { "UserPromptSubmit": [ { "hooks": [ { "type": "command", "command": "tokenwise count" } ] } ] } }
"#,
    );
    program(home, &format!("{folder}/bin/tokenwise"));
    home.write(
        ".agents/skills/tokenwise-tips/SKILL.md",
        "---\nname: tokenwise-tips\ndescription: Spend fewer tokens.\n---\n",
    );
    home.link_dir(
        ".claude/skills/tokenwise-tips",
        LinkTarget::Relative("../../.agents/skills/tokenwise-tips"),
    );
    merge_json(
        home,
        ".agents/.skill-lock.json",
        json!({ "version": 3, "skills": { "tokenwise-tips": {
            "source": "tokenwise-dev/tokenwise",
            "sourceType": "github",
            "sourceUrl": "https://github.com/tokenwise-dev/tokenwise.git",
            "skillPath": "skills/tokenwise-tips/SKILL.md",
            "skillFolderHash": "5e6f708192a3b4c5d6e7f8091a2b3c4d5e6f7081",
            "installedAt": "2026-11-03T09:00:00.000Z",
            "updatedAt": "2026-11-03T09:00:00.000Z"
        } } }),
    );
}

/// lintel (invented): a `lintel` program and an `@LINTEL.md` line in
/// `CLAUDE.md`, with a hook that runs it, which only the "include and a
/// matching program" heuristic recognises.
pub fn lintel(home: &FakeHome) {
    program(home, ".local/bin/lintel");
    home.write(".claude/LINTEL.md", "# lintel\n");
    append(home, ".claude/CLAUDE.md", "\n@LINTEL.md\n");
    settings_hook(
        home,
        ".claude/settings.json",
        "Stop",
        "lintel check --quiet",
    );
}
