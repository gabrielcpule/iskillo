//! What a fetched Source would add: Skills, MCP Servers, Plugins, hooks,
//! scripts and binaries. Read from the files only; nothing is run.

use super::report::{HookEntry, Inventory, McpServerEntry, McpTransport, PluginEntry, SkillEntry};
use super::tree::{Tree, TreeFile};
use serde_json::{Map, Value};

/// File extensions of programs written as text.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "sh", "bash", "zsh", "fish", "ps1", "psm1", "bat", "cmd", "py", "js", "mjs", "cjs", "ts",
    "mts", "cts", "rb", "pl", "php", "lua",
];

/// File extensions of compiled programs and libraries.
const BINARY_EXTENSIONS: &[&str] = &[
    "exe", "dll", "so", "dylib", "wasm", "jar", "class", "node", "bin", "msi", "app",
];

/// The first bytes of compiled programs: ELF, Windows PE, Mach-O (both byte
/// orders, 32 and 64 bit, and universal) and WebAssembly.
const BINARY_MAGIC: &[&[u8]] = &[
    b"\x7fELF",
    b"MZ",
    b"\xfe\xed\xfa\xce",
    b"\xfe\xed\xfa\xcf",
    b"\xce\xfa\xed\xfe",
    b"\xcf\xfa\xed\xfe",
    b"\xca\xfe\xba\xbe",
    b"\0asm",
];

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
        if is_binary(file) {
            inventory.binaries.push(file.path.clone());
        } else if is_script(file) {
            inventory.scripts.push(file.path.clone());
        }
        let Some(json) = file
            .text
            .as_deref()
            .filter(|_| file.extension().as_deref() == Some("json"))
            .and_then(|text| serde_json::from_str::<Value>(text).ok())
        else {
            continue;
        };
        if name == "plugin.json" && file.path.ends_with(".claude-plugin/plugin.json") {
            inventory.plugins.push(PluginEntry {
                name: string(&json, "name").unwrap_or_else(|| "unnamed".into()),
                version: string(&json, "version"),
                description: string(&json, "description"),
                manifest: file.path.clone(),
            });
            if let Some(servers) = json.get("mcpServers").and_then(Value::as_object) {
                mcp_servers(file, servers, &mut inventory.mcp_servers);
            }
            if let Some(hooks) = json.get("hooks").and_then(Value::as_object) {
                hook_events(file, hooks, &mut inventory.hooks);
            }
        } else if name == "server.json" {
            registry_server(file, &json, &mut inventory.mcp_servers);
        } else if name == "hooks.json" {
            let events = json
                .get("hooks")
                .and_then(Value::as_object)
                .or_else(|| json.as_object());
            if let Some(events) = events {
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
    inventory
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

fn is_binary(file: &TreeFile) -> bool {
    let by_magic = BINARY_MAGIC
        .iter()
        .any(|magic| file.head.starts_with(magic))
        && file.text.is_none();
    by_magic
        || file
            .extension()
            .is_some_and(|ext| BINARY_EXTENSIONS.contains(&ext.as_str()))
}

fn is_script(file: &TreeFile) -> bool {
    file.extension()
        .is_some_and(|ext| SCRIPT_EXTENSIONS.contains(&ext.as_str()))
        || file.head.starts_with(b"#!")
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

/// The `key: value` lines of a Markdown file's `---` front matter. Only its
/// own fields: an indented line belongs to the field above it (such as a
/// `name` under `metadata`).
pub(crate) fn frontmatter(text: &str) -> Vec<(String, String)> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Vec::new();
    }
    lines
        .take_while(|line| line.trim() != "---")
        .filter(|line| !line.starts_with([' ', '\t']))
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| {
            (
                key.trim().to_string(),
                value.trim().trim_matches(['"', '\'']).to_string(),
            )
        })
        .collect()
}
