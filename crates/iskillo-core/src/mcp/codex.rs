//! Codex's MCP Servers: `[mcp_servers.<name>]` in `~/.codex/config.toml`,
//! and in a trusted Project its `.codex/config.toml`, merged over the
//! user's key by key. `enabled = false` is the off switch (see the module
//! docs of [`crate::mcp`]).

use super::{
    Found, ManagedBy, McpEntry, McpNotPossible, McpProjectSetting, McpProjectSwitch, McpSource,
    Paths, Protocol, Transport, Unmasked, command_transport, read_text_in, same_folder, shown,
    unreadable, url_transport,
};
use crate::detect::{Homes, description};
use crate::inventory::{Problem, State};
use crate::read::Fence;
use crate::{Harness, Sharing};
use std::path::{Path, PathBuf};
use toml::{Table, Value};

const HARNESS: Harness = Harness::Codex;
pub(crate) const SERVERS: &str = "mcp_servers";
pub(crate) const ENABLED: &str = "enabled";
/// A Project's Codex settings, relative to the Project.
pub(crate) const PROJECT_CONFIG: &str = ".codex/config.toml";

/// The user's `config.toml`.
pub(crate) fn user_config(home: &Homes) -> PathBuf {
    home.join(description(HARNESS).skill_switches)
}

pub(super) fn servers(
    paths: &Paths<'_>,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let mut found = own_servers(paths, project, problems);
    found.extend(plugin_servers(paths.home, project, problems));
    found
}

/// MCP Servers that come with a Codex Plugin, which its own switch turns on
/// and off. Their definitions have Claude Code's shape (`.mcp.json`).
fn plugin_servers(home: &Homes, project: Option<&Path>, problems: &mut Vec<Problem>) -> Vec<Found> {
    let mut found = Vec::new();
    for (plugin, servers) in crate::plugins::codex::plugin_mcp_servers(home, project, problems) {
        for (name, def, file) in servers {
            found.push(Found {
                group_id: format!("plugin:codex:{}", plugin.key),
                source: McpSource::Plugin {
                    plugin: plugin.name.clone(),
                    marketplace: plugin.marketplace.clone(),
                },
                place: plugin.folder.clone(),
                name,
                entry: McpEntry {
                    harness: HARNESS,
                    state: plugin.state,
                    transport: super::claude_code::transport(&def),
                    unmasked: super::claude_code::unmasked(&def),
                    needs_setup: Vec::new(),
                    defined_in: Some(shown(home, &file)),
                    managed_by: Some(ManagedBy::Plugin {
                        plugin: plugin.name.clone(),
                    }),
                    not_possible: None,
                    project: None,
                },
            });
        }
    }
    found
}

fn own_servers(
    paths: &Paths<'_>,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let home = paths.home;
    let user_path = user_config(home);
    // The Skills adapter already reports a `config.toml` that isn't TOML.
    let user = read_toml(home, &user_path, &mut Vec::new()).unwrap_or_default();
    let user_file = shown(home, &user_path);
    let user_servers = servers_in(&user);

    let Some(project) = project else {
        return user_servers
            .iter()
            .map(|(name, def)| Found {
                group_id: "settings".to_owned(),
                source: McpSource::Settings,
                place: None,
                name: name.clone(),
                entry: McpEntry {
                    harness: HARNESS,
                    state: state_of(def),
                    transport: transport(def),
                    unmasked: unmasked(def),
                    needs_setup: reads_from_env(def),
                    defined_in: Some(user_file.clone()),
                    managed_by: None,
                    not_possible: None,
                    project: None,
                },
            })
            .collect();
    };

    let project_path = crate::detect::in_folder(project, PROJECT_CONFIG);
    let project_config =
        read_toml_in(home, &Fence::of(home, project), &project_path, problems).unwrap_or_default();
    let project_file = shown(home, &project_path);
    let project_servers = servers_in(&project_config);
    let trusted = trusted(&user, project);
    let not_trusted = (!trusted).then_some(McpNotPossible::CodexProjectNotTrusted);
    let shared = || McpProjectSwitch::Saves {
        sharing: Sharing::SharedViaGit,
        choices: vec![Sharing::SharedViaGit],
    };
    let switch = || match not_trusted {
        Some(reason) => McpProjectSwitch::NotPossible { reason },
        None => shared(),
    };

    let mut found = Vec::new();
    for (name, def) in &user_servers {
        let here = project_servers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, d)| d);
        // A Project table with its own `command` or `url` is the Project's
        // own server; one with only switches changes the user's.
        if here.is_some_and(defines_a_server) {
            continue;
        }
        let everywhere = state_of(def);
        let set_here = trusted && here.is_some_and(|t| t.contains_key(ENABLED));
        let state = match here.filter(|_| trusted) {
            Some(here) if here.contains_key(ENABLED) => state_of(here),
            _ => everywhere,
        };
        found.push(Found {
            group_id: "settings".to_owned(),
            source: McpSource::Settings,
            place: None,
            name: name.clone(),
            entry: McpEntry {
                harness: HARNESS,
                state,
                transport: transport(def),
                unmasked: unmasked(def),
                needs_setup: reads_from_env(def),
                defined_in: Some(user_file.clone()),
                managed_by: None,
                not_possible: not_trusted,
                project: Some(McpProjectSetting {
                    everywhere,
                    set_here: set_here.then_some(Sharing::SharedViaGit),
                    switch: switch(),
                }),
            },
        });
    }
    for (name, def) in &project_servers {
        if !defines_a_server(def) {
            continue;
        }
        // Merged over the user's table of the same name, if any.
        let mut merged = user_servers
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, d)| d.clone())
            .unwrap_or_default();
        for (key, value) in def {
            merged.insert(key.clone(), value.clone());
        }
        let state = if trusted {
            state_of(&merged)
        } else {
            State::Off
        };
        found.push(Found {
            group_id: "project:shared".to_owned(),
            source: McpSource::Project {
                sharing: Sharing::SharedViaGit,
            },
            place: None,
            name: name.clone(),
            entry: McpEntry {
                harness: HARNESS,
                state,
                transport: transport(&merged),
                unmasked: unmasked(&merged),
                needs_setup: reads_from_env(&merged),
                defined_in: Some(project_file.clone()),
                managed_by: None,
                not_possible: not_trusted,
                project: Some(McpProjectSetting {
                    everywhere: State::On,
                    set_here: (trusted && def.contains_key(ENABLED))
                        .then_some(Sharing::SharedViaGit),
                    switch: switch(),
                }),
            },
        });
    }
    found
}

/// Whether Codex trusts `project`: `[projects."<folder>"] trust_level =
/// "trusted"` in the user's `config.toml`. Codex reads a Project's
/// `.codex/config.toml` only then.
pub(crate) fn trusted(user: &Table, project: &Path) -> bool {
    user.get("projects")
        .and_then(Value::as_table)
        .into_iter()
        .flatten()
        .any(|(folder, settings)| {
            same_folder(folder, project)
                && settings.get("trust_level").and_then(Value::as_str) == Some("trusted")
        })
}

fn defines_a_server(table: &Table) -> bool {
    table.contains_key("command") || table.contains_key("url")
}

fn servers_in(config: &Table) -> Vec<(String, Table)> {
    config
        .get(SERVERS)
        .and_then(Value::as_table)
        .into_iter()
        .flatten()
        .filter_map(|(name, def)| Some((name.clone(), def.as_table()?.clone())))
        .collect()
}

/// On unless `enabled = false`.
fn state_of(def: &Table) -> State {
    if def.get(ENABLED).and_then(Value::as_bool) == Some(false) {
        State::Off
    } else {
        State::On
    }
}

fn transport(def: &Table) -> Transport {
    let names = |key: &str| -> Vec<String> {
        def.get(key)
            .and_then(Value::as_table)
            .map(|t| t.keys().cloned().collect())
            .unwrap_or_default()
    };
    if let Some(url) = def.get("url").and_then(Value::as_str) {
        let mut headers = names("http_headers");
        headers.extend(names("env_http_headers"));
        let token_from = def
            .get("bearer_token_env_var")
            .and_then(Value::as_str)
            .map(str::to_owned);
        return url_transport(url, Protocol::Http, headers, token_from);
    }
    match def.get("command").and_then(Value::as_str) {
        Some(command) => {
            let args: Vec<String> = def
                .get("args")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect();
            let mut env = names("env");
            // `env_vars` passes variables through by name.
            env.extend(
                def.get("env_vars")
                    .and_then(Value::as_array)
                    .into_iter()
                    .flatten()
                    .filter_map(|v| v.as_str().map(str::to_owned)),
            );
            command_transport(command, &args, env)
        }
        None => Transport::Unknown,
    }
}

/// A Codex server definition, unmasked, as a `.mcp.json` server object:
/// `command`, `args`, `env` (with the names `env_vars` passes through), or
/// `url` and `headers` (with the variables `env_http_headers` reads them
/// from).
fn unmasked(def: &Table) -> Unmasked {
    let json = |value: &Value| serde_json::to_value(value).unwrap_or(serde_json::Value::Null);
    let table = |key: &str| -> serde_json::Map<String, serde_json::Value> {
        def.get(key)
            .and_then(Value::as_table)
            .into_iter()
            .flatten()
            .map(|(name, value)| (name.clone(), json(value)))
            .collect()
    };
    let mut server = serde_json::Map::new();
    if let Some(url) = def.get("url") {
        let mut headers = table("http_headers");
        headers.extend(table("env_http_headers"));
        server.insert("type".to_owned(), "http".into());
        server.insert("url".to_owned(), json(url));
        server.insert("headers".to_owned(), headers.into());
    } else if let Some(command) = def.get("command") {
        let mut env = table("env");
        for name in def
            .get("env_vars")
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            env.entry(name.to_owned()).or_insert_with(|| "".into());
        }
        server.insert("command".to_owned(), json(command));
        if let Some(args) = def.get("args") {
            server.insert("args".to_owned(), json(args));
        }
        server.insert("env".to_owned(), env.into());
    }
    Unmasked::of(server)
}

/// The variables Codex reads a server's values from (`env_vars`,
/// `bearer_token_env_var`, `env_http_headers`; `RawMcpServerConfig` in
/// `codex-rs/config/src/mcp_types.rs`, openai/codex `aa7be69`).
fn reads_from_env(def: &Table) -> Vec<String> {
    let mut names: Vec<String> = def
        .get("env_vars")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    names.extend(
        def.get("bearer_token_env_var")
            .and_then(Value::as_str)
            .map(str::to_owned),
    );
    names.extend(
        def.get("env_http_headers")
            .and_then(Value::as_table)
            .into_iter()
            .flatten()
            .filter_map(|(_, value)| value.as_str().map(str::to_owned)),
    );
    super::tidy_variables(names)
}

pub(crate) fn read_toml(home: &Path, path: &Path, problems: &mut Vec<Problem>) -> Option<Table> {
    read_toml_in(home, &Fence::none(), path, problems)
}

/// [`read_toml`], refused when `path` is a file of the Project in `fence`
/// that leads outside it.
fn read_toml_in(
    home: &Path,
    fence: &Fence,
    path: &Path,
    problems: &mut Vec<Problem>,
) -> Option<Table> {
    let text = read_text_in(home, fence, path, problems)?;
    match crate::parse::toml_table(&text) {
        Ok(table) => Some(table),
        Err(e) => {
            problems.push(unreadable(home, path, e.to_string()));
            None
        }
    }
}
