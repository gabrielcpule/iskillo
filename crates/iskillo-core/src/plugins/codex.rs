//! Codex's Plugins.
//!
//! Verified against Codex's source (openai/codex `main`, November 2026):
//!
//! - Installed Plugins are in `~/.codex/plugins/cache/<marketplace>/<plugin>/<version>/`
//!   (`PLUGINS_CACHE_DIR` in `codex-rs/core-plugin-common/src/installed.rs`;
//!   `PluginStore::plugin_root` in `codex-rs/core-plugins/src/store.rs`). The
//!   version folder is the manifest's `version`, or `local` without one;
//!   `active_plugin_version` picks `local` when it exists, else the highest.
//! - The switch is `[plugins."<plugin>@<marketplace>"] enabled = true|false`
//!   in `config.toml` (`PluginsConfigToml` / `PluginConfig` in
//!   `codex-rs/config/src/types.rs`). Codex loads only the Plugins listed
//!   there (`configured_plugins_from_stack`), plus ones installed from the
//!   user's ChatGPT account; an entry without `enabled` is on unless
//!   `[plugins._default] enabled = false` (`load_plugins_from_layer_stack_with_scope`
//!   in `codex-rs/core-plugins/src/loader.rs`). Codex's own writer
//!   (`set_user_plugin_enabled` in `codex-rs/config/src/plugin_edit.rs`)
//!   writes `[plugins."demo@market"]\nenabled = true` in the user's file.
//! - A Project's `.codex/config.toml` is a config layer above the user's
//!   (`precedence` in `codex-rs/config/src/config_layer_source.rs`), used
//!   only when the Project is trusted, and `plugins` isn't on its deny list
//!   (`configured_plugins_from_stack_merges_enabled_effective_layers` in
//!   `loader_tests.rs`). The user's file has no per-Project Plugin key, so a
//!   Project setting is always shared via git. A Plugin only the Project
//!   lists isn't loaded anywhere else.
//! - `[features] plugins = false` turns every Plugin off (the `plugins`
//!   feature, on by default, in `codex-rs/features/src/lib.rs`).
//! - Ids are checked: names of ASCII letters, digits, `_` and `-` (a Plugin's
//!   also inner single dots), split at the last `@` (`PluginId::parse` in
//!   `codex-rs/core-plugin-common/src/plugin_id.rs`). Others are ignored, and
//!   never joined into a path.
//! - The manifest is `.codex-plugin/plugin.json` (Codex also reads a
//!   Claude Code one, `find_plugin_manifest_path`). `skills` (a path or
//!   paths) replaces the default `skills/`; `mcpServers` (a path or an
//!   inline object) and `hooks` (paths, or hooks files written in) default
//!   to `.mcp.json` and `hooks/hooks.json`
//!   (`codex-rs/core-plugins/src/manifest.rs`, `loader.rs`). Codex has no
//!   agents in Plugins; commands become Skills when installed.
//! - Marketplaces are `[marketplaces.<name>]` with `source` in `config.toml`
//!   (`codex-rs/config/src/marketplace_edit.rs`).
//! - Codex's docs: "Restart Codex after changing the configuration".

use super::claude_code::McpDefinition;
use super::turn::{Edited, PluginTurnError};
use super::{Contents, Found, Installed, NoSwitch, Plugin, inside, masked, read, split_key};
use crate::config_doc::Format;
use crate::detect::{Homes, description};
use crate::inventory::folder;
use crate::inventory::{NotPossible, Problem, ProjectSetting, ProjectSwitch, State};
use crate::read::Fence;
use crate::{Harness, Iskillo, Sharing};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};

const HARNESS: Harness = Harness::Codex;
pub(crate) const CACHE: &str = ".codex/plugins/cache";
/// Beside a Plugin's versions when it came from the user's ChatGPT account.
const REMOTE_MARKER: &str = ".codex-remote-plugin-install.json";
/// The `[plugins]` key that sets the default for every Plugin.
const DEFAULT_KEY: &str = "_default";

/// Whether Codex is on the machine: its settings folder exists.
pub(crate) fn on_machine(home: &Homes) -> bool {
    home.join(description(HARNESS).folder).is_dir()
}

/// The user's `config.toml`.
fn user_config(home: &Homes) -> PathBuf {
    home.join(description(HARNESS).skill_switches)
}

/// A Project's own Codex config, which teammates get through git.
pub(crate) fn project_config(project: &Path) -> PathBuf {
    crate::detect::in_folder(project, ".codex/config.toml")
}

/// A `config.toml` read as a table; empty when it's missing, reported (never
/// quoted: it may hold keys) when it can't be read or isn't valid TOML.
fn read_toml(home: &Path, file: &Path, problems: &mut Vec<Problem>) -> toml::Table {
    read_toml_in(home, &Fence::none(), file, problems)
}

/// [`read_toml`], refused when `file` is a file of the Project in `fence`
/// that leads outside it.
fn read_toml_in(
    home: &Path,
    fence: &Fence,
    file: &Path,
    problems: &mut Vec<Problem>,
) -> toml::Table {
    let parsed = read::text_in(fence, file)
        .and_then(|text| crate::parse::toml_table(&text.unwrap_or_default()).map_err(String::from));
    parsed.unwrap_or_else(|reason| {
        problems.push(Problem::UnreadableFile {
            file: folder::shown(home, file),
            reason,
        });
        toml::Table::new()
    })
}

/// Whether `key` is an id Codex accepts (see the module docs).
fn valid_id(key: &str) -> bool {
    let plain = |c: char| c.is_ascii_alphanumeric() || c == '_' || c == '-';
    let Some((name, marketplace)) = key.rsplit_once('@') else {
        return false;
    };
    let dotted = name
        .split('.')
        .all(|part| !part.is_empty() && part.chars().all(plain));
    dotted && !marketplace.is_empty() && marketplace.chars().all(plain)
}

/// `[plugins]` of one config layer: each Plugin's `enabled` (`None` when
/// the entry has none), and `_default`'s.
#[derive(Default)]
struct Layer {
    plugins: Vec<(String, Option<bool>)>,
    default: Option<bool>,
}

impl Layer {
    fn of(config: &toml::Table) -> Layer {
        let Some(table) = config.get("plugins").and_then(toml::Value::as_table) else {
            return Layer::default();
        };
        let enabled = |entry: &toml::Value| entry.get("enabled").and_then(toml::Value::as_bool);
        Layer {
            plugins: table
                .iter()
                .filter(|(key, _)| *key != DEFAULT_KEY && valid_id(key))
                .map(|(key, entry)| (key.clone(), enabled(entry)))
                .collect(),
            default: table.get(DEFAULT_KEY).and_then(enabled),
        }
    }

    fn lists(&self, key: &str) -> bool {
        self.plugins.iter().any(|(k, _)| k == key)
    }

    fn enabled(&self, key: &str) -> Option<bool> {
        self.plugins
            .iter()
            .find(|(k, _)| k == key)
            .and_then(|(_, enabled)| *enabled)
    }
}

/// Whether Codex trusts the Project in `project`, from the user's
/// `[projects."<path>"] trust_level`.
fn trusted(config: &toml::Table, project: &Path) -> bool {
    config
        .get("projects")
        .and_then(toml::Value::as_table)
        .into_iter()
        .flatten()
        .any(|(path, entry)| {
            let path = PathBuf::from(path);
            folder::canonical(&path).unwrap_or(path) == project
                && entry.get("trust_level").and_then(toml::Value::as_str) == Some("trusted")
        })
}

pub(crate) fn plugins(
    home: &Homes,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let config = read_toml(home, &user_config(home), problems);
    let user = Layer::of(&config);
    let trusted_project = project.filter(|p| trusted(&config, p));
    let here_config = match trusted_project {
        Some(project) => read_toml_in(
            home,
            &Fence::of(home, project),
            &project_config(project),
            problems,
        ),
        None => toml::Table::new(),
    };
    let here = Layer::of(&here_config);
    let feature = |config: &toml::Table| config.get("features")?.get("plugins")?.as_bool();
    let all_off = feature(&here_config).or(feature(&config)) == Some(false);
    let marketplaces = config.get("marketplaces").and_then(toml::Value::as_table);
    let repository = |marketplace: &str| {
        marketplaces
            .and_then(|m| m.get(marketplace))
            .and_then(|m| m.get("source"))
            .and_then(toml::Value::as_str)
            .map(masked)
    };

    let mut keys: Vec<String> = user.plugins.iter().map(|(k, _)| k.clone()).collect();
    for (key, _) in &here.plugins {
        if !keys.contains(key) {
            keys.push(key.clone());
        }
    }
    let mut found = Vec::new();
    for key in &keys {
        let (name, marketplace) = split_key(key);
        let Some(root) = active_version(&home.join(CACHE).join(marketplace).join(name)) else {
            // Listed but not installed: Codex reports it as an error and
            // loads nothing.
            continue;
        };
        // Codex loads only what's listed, so without the user's own entry
        // it's off everywhere else.
        let everywhere_on = user.lists(key) && user.enabled(key).or(user.default).unwrap_or(true);
        // Layers merge key by key, then an explicit `enabled` beats `_default`.
        let on = here
            .enabled(key)
            .or(user.enabled(key))
            .or(here.default)
            .or(user.default)
            .unwrap_or(true);
        let set_here = here.enabled(key).is_some()
            || !user.lists(key)
            || (here.default.is_some() && user.enabled(key).is_none());
        let setting = project.map(|_| ProjectSetting {
            everywhere: state_of(everywhere_on && !all_off),
            set_here: set_here.then_some(Sharing::SharedViaGit),
            switch: match trusted_project {
                _ if all_off => ProjectSwitch::NotPossible {
                    reason: NotPossible::CodexPluginsOff,
                },
                Some(_) => ProjectSwitch::Saves {
                    sharing: Sharing::SharedViaGit,
                    choices: vec![Sharing::SharedViaGit],
                },
                None => ProjectSwitch::NotPossible {
                    reason: NotPossible::CodexProjectNotTrusted,
                },
            },
        });
        let installed = match project {
            Some(project) if !user.lists(key) => Installed::Project {
                project: folder::shown(home, project),
            },
            _ => Installed::User,
        };
        found.push(found_plugin(
            home,
            key,
            &root,
            state_of(on && !all_off),
            all_off.then_some(NoSwitch::CodexPluginsOff),
            setting,
            repository(marketplace),
        ));
        if let Some(found) = found.last_mut() {
            found.plugin.installed = installed;
        }
    }

    // Plugins installed from the user's ChatGPT account, with no entry.
    for (marketplace, plugin_dir) in plugin_dirs(&home.join(CACHE)) {
        let name = file_name(&plugin_dir);
        let key = format!("{name}@{marketplace}");
        if keys.contains(&key) || !valid_id(&key) || !plugin_dir.join(REMOTE_MARKER).is_file() {
            continue;
        }
        let Some(root) = active_version(&plugin_dir) else {
            continue;
        };
        let setting = project.map(|_| ProjectSetting {
            everywhere: state_of(!all_off),
            set_here: None,
            switch: ProjectSwitch::NotPossible {
                reason: if all_off {
                    NotPossible::CodexPluginsOff
                } else {
                    NotPossible::CodexRemotePlugin
                },
            },
        });
        found.push(found_plugin(
            home,
            &key,
            &root,
            state_of(!all_off),
            Some(if all_off {
                NoSwitch::CodexPluginsOff
            } else {
                NoSwitch::CodexRemotePlugin
            }),
            setting,
            None,
        ));
    }
    found
}

fn found_plugin(
    home: &Path,
    key: &str,
    root: &Path,
    state: State,
    no_switch: Option<NoSwitch>,
    project: Option<ProjectSetting>,
    repository: Option<String>,
) -> Found {
    let (name, marketplace) = split_key(key);
    let manifest = manifest(root);
    let (contents, hook_events) = contents(root, &manifest);
    let text = |key: &str| manifest.get(key).and_then(Value::as_str).map(str::to_owned);
    Found {
        repository,
        plugin: Plugin {
            id: format!("codex:{key}"),
            key: key.to_owned(),
            name: name.to_owned(),
            marketplace: marketplace.to_owned(),
            harness: HARNESS,
            description: text("description"),
            // The version folder is the manifest's version, `local`, or a
            // short commit for OpenAI's curated Plugins.
            version: text("version").or_else(|| Some(file_name(root))),
            folder: Some(folder::shown(home, root)),
            runs_code: contents.hooks > 0,
            contents,
            hook_events,
            state,
            state_unknown: false,
            installed: Installed::User,
            no_switch,
            project,
        },
    }
}

fn state_of(on: bool) -> State {
    if on { State::On } else { State::Off }
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Every `<marketplace>/<plugin>` folder in the cache, sorted.
fn plugin_dirs(cache: &Path) -> Vec<(String, PathBuf)> {
    let mut dirs = Vec::new();
    for marketplace in subfolders(cache) {
        let name = file_name(&marketplace);
        for plugin in subfolders(&marketplace) {
            dirs.push((name.clone(), plugin));
        }
    }
    dirs
}

fn subfolders(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|e| e.path())
        .filter(|p| p.is_dir() && !file_name(p).starts_with('.'))
        .collect();
    found.sort();
    found
}

/// The version folder Codex uses: `local` when there is one, else the
/// highest version.
fn active_version(plugin_dir: &Path) -> Option<PathBuf> {
    let local = plugin_dir.join("local");
    if local.is_dir() {
        return Some(local);
    }
    subfolders(plugin_dir).into_iter().max_by(|a, b| {
        let parts = |p: &Path| -> Vec<u64> {
            file_name(p)
                .split(['.', '-', '+'])
                .map(|part| part.parse::<u64>().unwrap_or(0))
                .collect()
        };
        parts(a)
            .cmp(&parts(b))
            .then(file_name(a).cmp(&file_name(b)))
    })
}

/// A Codex Plugin's manifest, or an empty object.
fn manifest(root: &Path) -> Value {
    [".codex-plugin/plugin.json", ".claude-plugin/plugin.json"]
        .iter()
        .find_map(|rel| {
            read::json_in(root, &crate::detect::in_folder(root, rel))
                .ok()
                .flatten()
        })
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(serde_json::Map::new()))
}

/// What a Codex Plugin brings: Skills found under its Skill folders, MCP
/// Servers, commands, and hook commands with their events. Codex Plugins
/// have no agents.
fn contents(root: &Path, manifest: &Value) -> (Contents, Vec<String>) {
    let skills = skill_folders(root, manifest);
    // Codex reads the same shapes for MCP Servers and hooks as Claude Code.
    let (claude_like, hook_events) = super::claude_code::contents(root, manifest);
    (
        Contents {
            skills: skills.len(),
            mcp_servers: claude_like.mcp_servers,
            commands: claude_like.commands,
            agents: 0,
            hooks: claude_like.hooks,
        },
        hook_events,
    )
}

/// Each Codex Plugin in `project` (or everywhere) with the folders of the
/// Skills it brings, for the Skills inventory.
pub(crate) fn plugin_skills(home: &Homes, project: Option<&Path>) -> Vec<(Plugin, Vec<PathBuf>)> {
    plugins(home, project, &mut Vec::new())
        .into_iter()
        .filter_map(|found| {
            let root = found.plugin.folder.as_ref()?.path.clone();
            let folders = skill_folders(&root, &manifest(&root));
            Some((found.plugin, folders))
        })
        .collect()
}

/// The Skill folders under a Codex Plugin's Skill roots: the manifest's
/// `skills`, else `skills/`. Sorted, each once.
fn skill_folders(root: &Path, manifest: &Value) -> Vec<PathBuf> {
    let declared: Vec<String> = match manifest.get("skills") {
        Some(Value::String(path)) => vec![path.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => vec!["./skills".to_owned()],
    };
    let mut skills = Vec::new();
    for rel in declared {
        let path = root.join(rel);
        if inside(root, &path) {
            skill_files(root, &path, 0, &mut skills);
        }
    }
    skills.sort();
    skills.dedup();
    skills
}

/// Every Skill folder at or under `folder` (a folder with `SKILL.md`; its own
/// subfolders aren't searched), a few levels down at most.
fn skill_files(root: &Path, folder: &Path, depth: usize, out: &mut Vec<PathBuf>) {
    if read::is_skill(root, folder) {
        out.push(folder.to_path_buf());
        return;
    }
    if depth > 6 {
        return;
    }
    for sub in subfolders(folder) {
        let link = fs::symlink_metadata(&sub).is_ok_and(|m| m.file_type().is_symlink());
        if !link || inside(root, &sub) {
            skill_files(root, &sub, depth + 1, out);
        }
    }
}

/// `[plugins."<id>"] enabled` in the user's `config.toml`, or (in a trusted
/// Project) in the Project's own `.codex/config.toml`. Always written, never
/// removed: the table may be the team's, and no entry means not loaded.
pub(crate) fn switch(
    iskillo: &Iskillo,
    plugin: &Plugin,
    on: bool,
    project: Option<&Path>,
) -> Result<Edited, PluginTurnError> {
    let path = vec![
        "plugins".to_owned(),
        plugin.key.clone(),
        "enabled".to_owned(),
    ];
    let (file, sharing) = match project {
        None => (user_config(&iskillo.homes()), None),
        Some(project) => (project_config(project), Some(Sharing::SharedViaGit)),
    };
    let mut edited = Edited::open(iskillo.shown_path(file), Format::Toml, sharing)?;
    edited.set(&path, Some(Value::from(on)))?;
    Ok(edited)
}

/// Each Codex Plugin in `project` (or everywhere) with the MCP Servers it
/// brings (name, definition, file), for the MCP inventory.
pub(crate) fn plugin_mcp_servers(
    home: &Homes,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<(Plugin, Vec<McpDefinition>)> {
    plugins(home, project, &mut Vec::new())
        .into_iter()
        .filter_map(|found| {
            let root = found.plugin.folder.as_ref()?.path.clone();
            let servers = super::claude_code::mcp_servers(home, &root, &manifest(&root), problems);
            Some((found.plugin, servers))
        })
        .collect()
}
