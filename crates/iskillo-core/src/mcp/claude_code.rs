//! Claude Code's MCP Servers (see the module docs of [`crate::mcp`] for the
//! verified shapes): user servers in `~/.claude.json`, and in a Project its
//! local servers there and its `.mcp.json`, plus Plugin servers, claude.ai
//! connectors and the organization's, which are managed elsewhere.

use super::{
    Found, ManagedBy, McpEntry, McpNotPossible, McpProjectSetting, McpProjectSwitch, McpSource,
    Paths, Protocol, Transport, Unmasked, command_transport, names_of, read_text_in, same_folder,
    shown, strings, unreadable, url_transport,
};
use crate::detect::join;
use crate::inventory::project::{claude_local_settings, claude_shared_settings};
use crate::inventory::{Problem, State};
use crate::plugins::{claude_code as plugins, split_key};
use crate::read::Fence;
use crate::{Harness, Sharing, ShownPath};
use serde_json::{Map, Value};
use std::path::Path;

const HARNESS: Harness = Harness::ClaudeCode;

/// Claude Code's state file, with user and local MCP Servers and the
/// per-Project off switches.
pub(crate) const STATE_FILE: &str = crate::claude_state::FILE;
/// Its user settings.
pub(crate) const USER_SETTINGS: &str = ".claude/settings.json";
/// A Project's shared MCP Servers.
pub(crate) const PROJECT_MCP_FILE: &str = ".mcp.json";
/// The per-Project off switch for everything but `.mcp.json` servers.
pub(crate) const DISABLED: &str = crate::claude_state::DISABLED;
/// The off switch for `.mcp.json` servers, in any settings file.
pub(crate) const DISABLED_MCPJSON: &str = "disabledMcpjsonServers";
const SERVERS: &str = crate::claude_state::SERVERS;

pub(super) fn servers(
    paths: &Paths<'_>,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let home = paths.home;
    let state_path = join(home, STATE_FILE);
    // Only the part iskillo reads (see `crate::claude_state`).
    let state = match crate::claude_state::read(home) {
        Ok(Some(state)) => state,
        Ok(None) => return Vec::new(),
        Err(reason) => {
            problems.push(unreadable(home, &state_path, reason));
            return Vec::new();
        }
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
        let fence = Fence::of(home, project);
        let shared =
            read_json_in(home, &fence, &shared_path, &mut Vec::new()).unwrap_or(Value::Null);
        let local = read_json_in(home, &fence, &local_path, &mut Vec::new()).unwrap_or(Value::Null);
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
        if let Some(json) = read_json_in(home, &Fence::of(home, project), &mcp_json, problems)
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

    found.extend(plugin_servers(paths, project, &disabled, problems));

    for name in strings(state.get(crate::claude_state::CONNECTORS)) {
        let off = connectors_off || is_disabled(&name);
        found.push(Found {
            group_id: "claude-ai".to_owned(),
            source: McpSource::ClaudeAi,
            place: None,
            entry: McpEntry {
                harness: HARNESS,
                state: if off { State::Off } else { State::On },
                transport: Transport::Unknown,
                unmasked: Unmasked::default(),
                needs_setup: Vec::new(),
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
        unmasked: unmasked(def),
        needs_setup: Vec::new(),
        defined_in: Some(file.clone()),
        managed_by: None,
        not_possible: None,
        project,
    }
}

/// `projects.<folder>` in `~/.claude.json` for `project`.
pub(crate) fn project_entry<'a>(state: &'a Value, project: &Path) -> Option<&'a Value> {
    project_key(state, project).and_then(|key| state.get(crate::claude_state::PROJECTS)?.get(key))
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

/// A Claude Code server definition, unmasked, with only the keys that say how
/// it runs.
pub(crate) fn unmasked(def: &Value) -> Unmasked {
    const RUNS: [&str; 7] = [
        "type",
        "command",
        "args",
        "env",
        "url",
        "headers",
        "headersHelper",
    ];
    let server = def
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, _)| RUNS.contains(&key.as_str()))
        // Written or not, stdio is what a command runs on: the same
        // definition as the other Harnesses' without it.
        .filter(|(key, value)| !(key.as_str() == "type" && value.as_str() == Some("stdio")))
        .map(|(key, value)| (key.clone(), value.clone()))
        .collect();
    Unmasked::of(server)
}

/// MCP Servers that come with a Plugin installed for the user, or for the
/// Project. On while the Plugin is on here (see [`plugins::Layers`], the
/// same answer the Plugins list gives) and the Project doesn't turn
/// `plugin:<plugin>:<server>` off, where `<plugin>` is the name in its
/// manifest, which can differ from its marketplace entry's
/// (<https://code.claude.com/docs/en/plugins/components>).
fn plugin_servers(
    paths: &Paths<'_>,
    project: Option<&Path>,
    disabled: &[String],
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let home = paths.home;
    // Problems with these files are reported by the Skills inventory.
    let records = plugins::applying(plugins::records(home, &mut Vec::new()), project);
    let at = plugins::Where {
        home,
        system: paths.claude_code_system,
        project,
        platform: crate::Platform::current(),
    };
    let layers = plugins::Layers::read(&at, &mut Vec::new());
    let mut found = Vec::new();
    for record in records {
        let (plugin, marketplace) = split_key(&record.key);
        let root = &record.install_path;
        let manifest = plugins::manifest(root);
        let manifest_name = manifest
            .get("name")
            .and_then(Value::as_str)
            .unwrap_or(plugin);
        let plugin_on = layers.state(&record.key).0 == State::On;
        for (name, def, file) in plugins::mcp_servers(home, root, &manifest, problems) {
            let off = !plugin_on || disabled.contains(&format!("plugin:{manifest_name}:{name}"));
            found.push(Found {
                group_id: format!("plugin:{}", record.key),
                source: McpSource::Plugin {
                    plugin: plugin.to_owned(),
                    marketplace: marketplace.to_owned(),
                },
                place: Some(shown(home, root)),
                name,
                entry: McpEntry {
                    harness: HARNESS,
                    state: if off { State::Off } else { State::On },
                    transport: transport(&def),
                    unmasked: unmasked(&def),
                    needs_setup: Vec::new(),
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
                    unmasked: unmasked(def),
                    needs_setup: Vec::new(),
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
    read_json_in(home, &Fence::none(), path, problems)
}

/// [`read_json`], refused when `path` is a file of the Project in `fence`
/// that leads outside it.
fn read_json_in(
    home: &Path,
    fence: &Fence,
    path: &Path,
    problems: &mut Vec<Problem>,
) -> Option<Value> {
    let text = read_text_in(home, fence, path, problems)?;
    if text.trim().is_empty() {
        return Some(Value::Object(Map::new()));
    }
    match crate::parse::json(&text) {
        Ok(json) => Some(json),
        Err(e) => {
            problems.push(unreadable(home, path, e.to_string()));
            None
        }
    }
}
