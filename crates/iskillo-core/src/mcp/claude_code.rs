//! Claude Code's MCP Servers (see the module docs of [`crate::mcp`] for the
//! verified shapes): user servers in `~/.claude.json`, and in a Project its
//! local servers there and its `.mcp.json`, plus Plugin servers, claude.ai
//! connectors and the organization's, which are managed elsewhere.

use super::{
    Found, ManagedBy, McpEntry, McpNotPossible, McpProjectSetting, McpProjectSwitch, McpSource,
    Paths, Protocol, Transport, command_transport, names_of, read_text, same_folder, shown,
    strings, unreadable, url_transport,
};
use crate::detect::join;
use crate::inventory::claude_code::INSTALLED_PLUGINS;
use crate::inventory::project::{claude_local_settings, claude_shared_settings};
use crate::inventory::{Problem, State};
use crate::{Harness, Sharing, ShownPath};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

const HARNESS: Harness = Harness::ClaudeCode;

/// Claude Code's state file, with user and local MCP Servers and the
/// per-Project off switches.
pub(crate) const STATE_FILE: &str = ".claude.json";
/// Its user settings.
pub(crate) const USER_SETTINGS: &str = ".claude/settings.json";
/// A Project's shared MCP Servers.
pub(crate) const PROJECT_MCP_FILE: &str = ".mcp.json";
/// The per-Project off switch for everything but `.mcp.json` servers.
pub(crate) const DISABLED: &str = "disabledMcpServers";
/// The off switch for `.mcp.json` servers, in any settings file.
pub(crate) const DISABLED_MCPJSON: &str = "disabledMcpjsonServers";
const SERVERS: &str = "mcpServers";

pub(super) fn servers(
    paths: &Paths<'_>,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let home = paths.home;
    let state_path = join(home, STATE_FILE);
    let state = read_json(home, &state_path, problems);
    let Some(state) = state else {
        return Vec::new();
    };
    let user_settings =
        read_json(home, &join(home, USER_SETTINGS), &mut Vec::new()).unwrap_or(Value::Null);
    let project_state = project.and_then(|p| project_entry(&state, p));
    let disabled = strings(project_state.and_then(|p| p.get(DISABLED)));
    let is_disabled = |name: &str| disabled.iter().any(|d| d == name);
    let state_file = shown(home, &state_path);

    // Settings that apply here, lowest first: the user's, then the Project's.
    let mut settings = vec![user_settings.clone()];
    let mut project_files = None;
    if let Some(project) = project {
        let shared_path = claude_shared_settings(project);
        let local_path = claude_local_settings(home, project, crate::Platform::current());
        let shared = read_json(home, &shared_path, &mut Vec::new()).unwrap_or(Value::Null);
        let local = read_json(home, &local_path, &mut Vec::new()).unwrap_or(Value::Null);
        settings.push(shared.clone());
        settings.push(local.clone());
        project_files = Some((shared, local));
    }
    let connectors_off = settings
        .iter()
        .any(|s| s.get("disableClaudeAiConnectors").and_then(Value::as_bool) == Some(true));

    let mut found = Vec::new();
    let mut defined: Vec<String> = Vec::new();

    if let (Some(project), Some((shared, local))) = (project, &project_files) {
        // Local servers: this Project only, just for this user.
        if let Some(servers) = project_state
            .and_then(|p| p.get(SERVERS))
            .and_then(Value::as_object)
        {
            for (name, def) in servers {
                let off = is_disabled(name);
                found.push(Found {
                    group_id: "project:just-me".to_owned(),
                    source: McpSource::Project {
                        sharing: Sharing::JustMe,
                    },
                    place: Some(state_file.clone()),
                    name: name.clone(),
                    entry: switchable(
                        def,
                        &state_file,
                        off,
                        Some(McpProjectSetting {
                            everywhere: State::On,
                            set_here: off.then_some(Sharing::JustMe),
                            switch: just_me(),
                        }),
                    ),
                });
                defined.push(name.clone());
            }
        }
        // `.mcp.json`: shared with the team through git.
        let mcp_json = join(project, PROJECT_MCP_FILE);
        if let Some(json) = read_json(home, &mcp_json, problems)
            && let Some(servers) = json.get(SERVERS).and_then(Value::as_object)
        {
            let file = shown(home, &mcp_json);
            let in_list = |settings: &Value, name: &str| {
                strings(settings.get(DISABLED_MCPJSON))
                    .iter()
                    .any(|d| d == name)
            };
            for (name, def) in servers {
                if defined.contains(name) {
                    continue;
                }
                let in_user = in_list(&user_settings, name);
                let in_local = in_list(local, name) || is_disabled(name);
                let in_shared = in_list(shared, name);
                let off = in_user || in_local || in_shared;
                let set_here = if in_local {
                    Some(Sharing::JustMe)
                } else if in_shared {
                    Some(Sharing::SharedViaGit)
                } else {
                    None
                };
                let switch = if in_user {
                    McpProjectSwitch::NotPossible {
                        reason: McpNotPossible::ClaudeCodeOffInYourSettings,
                    }
                } else {
                    McpProjectSwitch::Saves {
                        sharing: Sharing::JustMe,
                        choices: vec![Sharing::JustMe, Sharing::SharedViaGit],
                    }
                };
                let mut entry = switchable(
                    def,
                    &file,
                    off,
                    Some(McpProjectSetting {
                        everywhere: State::On,
                        set_here,
                        switch,
                    }),
                );
                if in_user {
                    entry.not_possible = Some(McpNotPossible::ClaudeCodeOffInYourSettings);
                }
                found.push(Found {
                    group_id: "project:shared".to_owned(),
                    source: McpSource::Project {
                        sharing: Sharing::SharedViaGit,
                    },
                    place: None,
                    name: name.clone(),
                    entry,
                });
                defined.push(name.clone());
            }
        }
    }

    // User servers: everywhere, for this user.
    if let Some(servers) = state.get(SERVERS).and_then(Value::as_object) {
        for (name, def) in servers {
            if defined.contains(name) {
                continue;
            }
            let entry = match project {
                None => {
                    let mut entry = switchable(def, &state_file, false, None);
                    entry.not_possible = Some(McpNotPossible::ClaudeCodeTurnsOffPerProject);
                    entry
                }
                Some(_) => {
                    let off = is_disabled(name);
                    switchable(
                        def,
                        &state_file,
                        off,
                        Some(McpProjectSetting {
                            everywhere: State::On,
                            set_here: off.then_some(Sharing::JustMe),
                            switch: just_me(),
                        }),
                    )
                }
            };
            found.push(Found {
                group_id: "settings".to_owned(),
                source: McpSource::Settings,
                place: None,
                name: name.clone(),
                entry,
            });
        }
    }

    found.extend(plugin_servers(home, &user_settings, &disabled, problems));

    for name in strings(state.get("claudeAiMcpEverConnected")) {
        let off = connectors_off || is_disabled(&name);
        found.push(Found {
            group_id: "claude-ai".to_owned(),
            source: McpSource::ClaudeAi,
            place: None,
            entry: McpEntry {
                harness: HARNESS,
                state: if off { State::Off } else { State::On },
                transport: Transport::Unknown,
                defined_in: None,
                managed_by: Some(ManagedBy::ClaudeAiAccount),
                not_possible: None,
                project: None,
            },
            name,
        });
    }

    found.extend(organization_servers(paths, &disabled, problems));
    found
}

fn just_me() -> McpProjectSwitch {
    McpProjectSwitch::Saves {
        sharing: Sharing::JustMe,
        choices: vec![Sharing::JustMe],
    }
}

/// An entry iskillo can switch (unless the caller says otherwise).
fn switchable(
    def: &Value,
    file: &ShownPath,
    off: bool,
    project: Option<McpProjectSetting>,
) -> McpEntry {
    McpEntry {
        harness: HARNESS,
        state: if off { State::Off } else { State::On },
        transport: transport(def),
        defined_in: Some(file.clone()),
        managed_by: None,
        not_possible: None,
        project,
    }
}

/// `projects.<folder>` in `~/.claude.json` for `project`.
pub(crate) fn project_entry<'a>(state: &'a Value, project: &Path) -> Option<&'a Value> {
    project_key(state, project).and_then(|key| state.get("projects")?.get(key))
}

/// The key Claude Code files `project` under in `~/.claude.json`'s
/// `projects`, when it has one.
pub(crate) fn project_key<'a>(state: &'a Value, project: &Path) -> Option<&'a str> {
    state
        .get("projects")?
        .as_object()?
        .keys()
        .find(|key| same_folder(key, project))
        .map(String::as_str)
}

/// How a Claude Code server definition runs: `command` (stdio, the default)
/// or `type` `http` / `streamable-http`, `sse` or `ws` with a `url`.
pub(crate) fn transport(def: &Value) -> Transport {
    let kind = def.get("type").and_then(Value::as_str);
    let url = def.get("url").and_then(Value::as_str);
    let headers = names_of(def.get("headers"));
    let remote = |protocol| match url {
        Some(url) => url_transport(url, protocol, headers.clone(), None),
        None => Transport::Unknown,
    };
    match kind {
        Some("http" | "streamable-http") => remote(Protocol::Http),
        Some("sse") => remote(Protocol::Sse),
        Some("ws") => remote(Protocol::Ws),
        _ => match def.get("command").and_then(Value::as_str) {
            Some(command) => {
                command_transport(command, &strings(def.get("args")), names_of(def.get("env")))
            }
            None => remote(Protocol::Http),
        },
    }
}

/// MCP Servers that come with a Plugin installed for the user: the
/// Plugin's `.mcp.json`, or `mcpServers` in its `plugin.json` (an object, or
/// the path of a file holding one). On while the Plugin is on and the
/// Project doesn't turn `plugin:<plugin>:<server>` off.
fn plugin_servers(
    home: &Path,
    settings: &Value,
    disabled: &[String],
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let records = join(home, INSTALLED_PLUGINS);
    let Some(records) = read_json(home, &records, &mut Vec::new()) else {
        return Vec::new();
    };
    let Some(plugins) = records.get("plugins").and_then(Value::as_object) else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (key, installs) in plugins {
        let (plugin, marketplace) = key.split_once('@').unwrap_or((key.as_str(), ""));
        let Some(install_path) = installs
            .as_array()
            .into_iter()
            .flatten()
            .find(|install| install.get("scope").and_then(Value::as_str) == Some("user"))
            .and_then(|install| install.get("installPath"))
            .and_then(Value::as_str)
        else {
            continue;
        };
        let root = PathBuf::from(install_path);
        let plugin_on = settings
            .get("enabledPlugins")
            .and_then(|p| p.get(key))
            .and_then(Value::as_bool)
            != Some(false);
        for (name, def, file) in plugin_definitions(home, &root, problems) {
            let off = !plugin_on || disabled.contains(&format!("plugin:{plugin}:{name}"));
            found.push(Found {
                group_id: format!("plugin:{key}"),
                source: McpSource::Plugin {
                    plugin: plugin.to_owned(),
                    marketplace: marketplace.to_owned(),
                },
                place: Some(shown(home, &root)),
                name,
                entry: McpEntry {
                    harness: HARNESS,
                    state: if off { State::Off } else { State::On },
                    transport: transport(&def),
                    defined_in: Some(shown(home, &file)),
                    managed_by: Some(ManagedBy::Plugin {
                        plugin: plugin.to_owned(),
                    }),
                    not_possible: None,
                    project: None,
                },
            });
        }
    }
    found
}

fn plugin_definitions(
    home: &Path,
    root: &Path,
    problems: &mut Vec<Problem>,
) -> Vec<(String, Value, PathBuf)> {
    let mut defs = Vec::new();
    let mut add = |file: PathBuf, json: &Value| {
        let servers = json.get(SERVERS).unwrap_or(json);
        if let Some(servers) = servers.as_object() {
            for (name, def) in servers {
                if def.is_object()
                    && !defs
                        .iter()
                        .any(|(n, _, _): &(String, Value, PathBuf)| n == name)
                {
                    defs.push((name.clone(), def.clone(), file.clone()));
                }
            }
        }
    };
    let mcp_json = root.join(".mcp.json");
    if let Some(json) = read_json(home, &mcp_json, problems) {
        add(mcp_json, &json);
    }
    let manifest = root.join(".claude-plugin").join("plugin.json");
    if let Some(json) = read_json(home, &manifest, &mut Vec::new()) {
        match json.get(SERVERS) {
            Some(Value::Object(_)) => add(manifest.clone(), &json),
            Some(Value::String(rel)) => {
                let file = root.join(rel.trim_start_matches("./"));
                if let Some(json) = read_json(home, &file, problems) {
                    add(file, &json);
                }
            }
            _ => {}
        }
    }
    defs
}

/// The organization's servers: `managed-mcp.json` and `managedMcpServers`
/// in `managed-settings.json`, in Claude Code's system folder.
fn organization_servers(
    paths: &Paths<'_>,
    disabled: &[String],
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let mut found = Vec::new();
    for (file, key) in [
        ("managed-mcp.json", SERVERS),
        ("managed-settings.json", "managedMcpServers"),
    ] {
        let path = paths.claude_code_system.join(file);
        let Some(json) = read_json(paths.home, &path, problems) else {
            continue;
        };
        let Some(servers) = json.get(key).and_then(Value::as_object) else {
            continue;
        };
        for (name, def) in servers {
            let off = disabled.contains(name);
            found.push(Found {
                group_id: "organization".to_owned(),
                source: McpSource::Organization,
                place: None,
                name: name.clone(),
                entry: McpEntry {
                    harness: HARNESS,
                    state: if off { State::Off } else { State::On },
                    transport: transport(def),
                    defined_in: Some(shown(paths.home, &path)),
                    managed_by: Some(ManagedBy::Organization),
                    not_possible: None,
                    project: None,
                },
            });
        }
    }
    found
}

/// A JSON file, `None` when it doesn't exist; a problem (and `None`) when
/// it can't be read or isn't JSON.
fn read_json(home: &Path, path: &Path, problems: &mut Vec<Problem>) -> Option<Value> {
    let text = read_text(home, path, problems)?;
    if text.trim().is_empty() {
        return Some(Value::Object(Map::new()));
    }
    match serde_json::from_str(&text) {
        Ok(json) => Some(json),
        Err(e) => {
            problems.push(unreadable(home, path, e.to_string()));
            None
        }
    }
}
