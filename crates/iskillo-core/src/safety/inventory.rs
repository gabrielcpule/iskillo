//! What a fetched Source would add: Skills, MCP Servers, Plugins, hooks,
//! scripts and binaries. Read from the files only; nothing is run.

use super::bytes::Kind;
use super::report::{HookEntry, Inventory, McpServerEntry, McpTransport, PluginEntry, SkillEntry};
use super::tree::{Tree, TreeFile};
use serde_json::{Map, Value};
use std::collections::BTreeSet;

/// File extensions of programs written as text.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "psm1",
    "bat",
    "cmd",
    "py",
    "js",
    "mjs",
    "cjs",
    "ts",
    "mts",
    "cts",
    "rb",
    "pl",
    "php",
    "lua",
    "ksh",
    "csh",
    "dash",
    "command",
    "tool",
    "jsx",
    "tsx",
    "pyw",
    "vbs",
    "vbe",
    "wsf",
    "hta",
    "applescript",
    "awk",
    "tcl",
    "nu",
];

/// More hooks or MCP Servers than anyone declares: the rest aren't looked at,
/// and the file that declares them is reported.
const MAX_DECLARED: usize = 500;
/// Settings bigger than this aren't parsed, and are reported when they're
/// where hooks or servers are declared.
const MAX_SETTINGS_BYTES: usize = 1024 * 1024;

pub(crate) fn inventory(tree: &Tree) -> Inventory {
    let mut inventory = Inventory {
        files: tree.files.len(),
        ..Inventory::default()
    };
    for file in &tree.files {
        let name = file.name();
        if name == "SKILL.md" {
            inventory.skills.push(skill(file));
        }
        if file.kind == Kind::Program {
            inventory.binaries.push(file.path.clone());
        } else if is_script(file) {
            inventory.scripts.push(file.path.clone());
        }
    }
    for file in &tree.files {
        if file.extension().as_deref() == Some("json")
            && let Some(json) = json(file)
        {
            declared(file, &json, &mut inventory);
        }
    }
    // Settings a Plugin's manifest keeps under another name.
    for (path, key) in pointed_to(tree) {
        let Some(file) = find(tree, &path) else {
            continue;
        };
        let already = if key == "hooks" {
            inventory.hooks.iter().any(|h| h.file == path)
        } else {
            inventory.mcp_servers.iter().any(|s| s.file == path)
        };
        if already {
            continue;
        }
        let Some(json) = json(file) else {
            continue;
        };
        if let Some(object) = inside(&json, key) {
            if key == "hooks" {
                hook_events(file, object, &mut inventory.hooks);
            } else {
                mcp_servers(file, object, &mut inventory.mcp_servers);
            }
        }
    }
    inventory.hooks.truncate(MAX_DECLARED);
    inventory.mcp_servers.truncate(MAX_DECLARED);
    inventory
}

/// The hooks, MCP Servers and Plugin a JSON file declares.
fn declared(file: &TreeFile, json: &Value, inventory: &mut Inventory) {
    let name = file.name().to_ascii_lowercase();
    if is_plugin_manifest(&file.path) {
        inventory.plugins.push(PluginEntry {
            name: string(json, "name").unwrap_or_else(|| "unnamed".into()),
            version: string(json, "version"),
            description: string(json, "description"),
            manifest: file.path.clone(),
        });
        if let Some(servers) = json.get("mcpServers").and_then(Value::as_object) {
            mcp_servers(file, servers, &mut inventory.mcp_servers);
        }
        if let Some(hooks) = json.get("hooks").and_then(Value::as_object) {
            hook_events(file, hooks, &mut inventory.hooks);
        }
    } else if name == "server.json" {
        registry_server(file, json, &mut inventory.mcp_servers);
    } else if name == "hooks.json" {
        if let Some(events) = inside(json, "hooks") {
            hook_events(file, events, &mut inventory.hooks);
        }
    } else if let Some(servers) = json.get("mcpServers").and_then(Value::as_object) {
        // `.mcp.json`, Claude Desktop style configs and the like.
        mcp_servers(file, servers, &mut inventory.mcp_servers);
    }
    if (name == "settings.json" || name == "settings.local.json")
        && let Some(events) = json.get("hooks").and_then(Value::as_object)
    {
        hook_events(file, events, &mut inventory.hooks);
    }
}

/// Files that declare hooks or MCP Servers, as far as their place or a
/// Plugin's manifest says, and couldn't be made sense of. What they declare
/// is unknown, so it isn't nothing.
pub(crate) fn unread_settings(tree: &Tree, inventory: &Inventory) -> Vec<String> {
    let pointed: BTreeSet<String> = pointed_to(tree).into_iter().map(|(p, _)| p).collect();
    let mut unread: BTreeSet<String> = tree
        .files
        .iter()
        .filter(|file| is_settings(&file.path) || pointed.contains(&file.path))
        .filter(|file| json(file).is_none())
        .map(|file| file.path.clone())
        .collect();
    if inventory.hooks.len() >= MAX_DECLARED {
        unread.extend(inventory.hooks.last().map(|h| h.file.clone()));
    }
    if inventory.mcp_servers.len() >= MAX_DECLARED {
        unread.extend(inventory.mcp_servers.last().map(|s| s.file.clone()));
    }
    unread.into_iter().collect()
}

/// Whether a Harness loads hooks or MCP Servers from a file here.
fn is_settings(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
    match name {
        "hooks.json" | ".mcp.json" => true,
        "plugin.json" => is_plugin_manifest(&path),
        "settings.json" | "settings.local.json" => {
            folder == ".claude" || folder.ends_with("/.claude")
        }
        _ => false,
    }
}

fn is_plugin_manifest(path: &str) -> bool {
    path.to_ascii_lowercase()
        .ends_with(".claude-plugin/plugin.json")
}

/// The files a Plugin's manifest names for its hooks and MCP Servers, with
/// the key that names them.
fn pointed_to(tree: &Tree) -> BTreeSet<(String, &'static str)> {
    let mut out = BTreeSet::new();
    for file in tree.files.iter().filter(|f| is_plugin_manifest(&f.path)) {
        let Some(json) = json(file) else { continue };
        // The folder that holds `.claude-plugin`.
        let root = file.path.rsplitn(3, '/').nth(2).unwrap_or("");
        for key in ["hooks", "mcpServers"] {
            let named = match json.get(key) {
                Some(Value::String(one)) => vec![one.as_str()],
                Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
                _ => Vec::new(),
            };
            for path in named {
                out.insert((resolve(root, path), key));
            }
        }
    }
    out
}

/// `path`, as a manifest writes it, from the checked folder.
fn resolve(root: &str, path: &str) -> String {
    let path = path.trim_start_matches("${CLAUDE_PLUGIN_ROOT}");
    let mut parts: Vec<&str> = root.split('/').filter(|p| !p.is_empty()).collect();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop();
            }
            part => parts.push(part),
        }
    }
    parts.join("/")
}

fn find<'a>(tree: &'a Tree, path: &str) -> Option<&'a TreeFile> {
    tree.files
        .binary_search_by(|f| f.path.as_str().cmp(path))
        .ok()
        .map(|i| &tree.files[i])
}

/// The object under `key`, or the whole of `json` when it has no such key.
fn inside<'a>(json: &'a Value, key: &str) -> Option<&'a Map<String, Value>> {
    json.get(key)
        .and_then(Value::as_object)
        .or_else(|| json.as_object())
}

/// A file as JSON, when it's text, all there, and not too big.
fn json(file: &TreeFile) -> Option<Value> {
    file.text
        .as_deref()
        .filter(|text| !file.cut && text.len() <= MAX_SETTINGS_BYTES)
        .and_then(|text| serde_json::from_str(text).ok())
}

fn skill(file: &TreeFile) -> SkillEntry {
    let frontmatter = frontmatter(file.text.as_deref().unwrap_or_default());
    let folder = file
        .path
        .rsplit_once('/')
        .map(|(folder, _)| folder)
        .unwrap_or("");
    let fallback = folder.rsplit('/').next().unwrap_or(folder);
    let field = |key: &str| {
        frontmatter
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };
    SkillEntry {
        name: field("name").unwrap_or_else(|| fallback.to_string()),
        description: field("description"),
        path: file.path.clone(),
    }
}

fn is_script(file: &TreeFile) -> bool {
    file.extension()
        .is_some_and(|ext| SCRIPT_EXTENSIONS.contains(&ext.as_str()))
        || (file.text.is_some() && file.head.starts_with(b"#!"))
}

fn mcp_servers(file: &TreeFile, servers: &Map<String, Value>, out: &mut Vec<McpServerEntry>) {
    for (name, server) in servers {
        let command = string(server, "command").map(|program| {
            let args = server
                .get("args")
                .and_then(Value::as_array)
                .map(|args| {
                    args.iter()
                        .filter_map(Value::as_str)
                        .collect::<Vec<_>>()
                        .join(" ")
                })
                .unwrap_or_default();
            if args.is_empty() {
                program
            } else {
                format!("{program} {args}")
            }
        });
        let url = string(server, "url").or_else(|| string(server, "serverUrl"));
        let transport = match string(server, "type").as_deref() {
            Some(kind) => transport(kind),
            None if command.is_some() => McpTransport::Stdio,
            None => McpTransport::Http,
        };
        out.push(McpServerEntry {
            name: name.clone(),
            transport,
            command,
            url,
            file: file.path.clone(),
        });
    }
}

/// An MCP Registry `server.json`: one MCP Server per package or remote.
fn registry_server(file: &TreeFile, json: &Value, out: &mut Vec<McpServerEntry>) {
    let name = string(json, "name").unwrap_or_else(|| "unnamed".into());
    for package in json
        .get("packages")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let Some(identifier) = string(package, "identifier") else {
            continue;
        };
        let version = string(package, "version");
        let pinned = |sep: &str| match &version {
            Some(v) => format!("{identifier}{sep}{v}"),
            None => identifier.clone(),
        };
        let command = match string(package, "registryType").as_deref() {
            Some("npm") => format!("npx -y {}", pinned("@")),
            Some("pypi") => format!("uvx {}", pinned("==")),
            Some("oci") => format!("docker run -i --rm {}", pinned(":")),
            Some("nuget") => format!("dnx {}", pinned("@")),
            _ => pinned("@"),
        };
        let transport = package
            .get("transport")
            .and_then(|t| string(t, "type"))
            .map(|t| transport(&t))
            .unwrap_or(McpTransport::Stdio);
        out.push(McpServerEntry {
            name: identifier.clone(),
            transport,
            command: Some(command),
            url: None,
            file: file.path.clone(),
        });
    }
    for remote in json
        .get("remotes")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        out.push(McpServerEntry {
            name: name.clone(),
            transport: string(remote, "type")
                .map(|t| transport(&t))
                .unwrap_or(McpTransport::Http),
            command: None,
            url: string(remote, "url"),
            file: file.path.clone(),
        });
    }
}

fn transport(kind: &str) -> McpTransport {
    match kind {
        "stdio" => McpTransport::Stdio,
        "sse" => McpTransport::Sse,
        _ => McpTransport::Http,
    }
}

/// Claude Code's hook shape: `{ "<Event>": [ { "matcher": "...", "hooks":
/// [ { "type": "command", "command": "..." } ] } ] }`.
fn hook_events(file: &TreeFile, events: &Map<String, Value>, out: &mut Vec<HookEntry>) {
    let mut searched_from = 0;
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            let matcher = string(group, "matcher").filter(|m| !m.is_empty());
            for hook in group
                .get("hooks")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
            {
                let Some(command) = string(hook, "command") else {
                    continue;
                };
                if out.len() >= MAX_DECLARED {
                    return;
                }
                let line = command_line(file, &command, searched_from);
                searched_from = line;
                out.push(HookEntry {
                    event: event.clone(),
                    matcher: matcher.clone(),
                    command,
                    file: file.path.clone(),
                    line,
                });
            }
        }
    }
}

/// The line a JSON string value sits on, searching after line `after`.
fn command_line(file: &TreeFile, command: &str, after: usize) -> usize {
    let encoded = serde_json::to_string(command).unwrap_or_default();
    let encoded = encoded.trim_matches('"');
    let find = |needle: &str| {
        file.lines()
            .find(|(n, line)| *n > after && line.contains(needle))
            .map(|(n, _)| n)
    };
    find(encoded)
        .or_else(|| find("\"command\""))
        .unwrap_or(after.max(1))
}

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}

/// The `key: value` lines of a Markdown file's `---` front matter.
pub(crate) fn frontmatter(text: &str) -> Vec<(String, String)> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Vec::new();
    }
    lines
        .take_while(|line| line.trim() != "---")
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| {
            (
                key.trim().to_string(),
                value.trim().trim_matches(['"', '\'']).to_string(),
            )
        })
        .collect()
}
