//! Claude Code's Plugins.
//!
//! Verified against Claude Code's docs (November 2026):
//!
//! - <https://code.claude.com/docs/en/plugins/loading>: Plugins live under
//!   `~/.claude/plugins`; "`installed_plugins.json` records each install with
//!   its `scope`, `installPath`, and `version`"; each installed version is in
//!   `cache/<marketplace>/<plugin>/<version>/`; "`known_marketplaces.json`
//!   records each marketplace Claude Code has fetched, with its `source`,
//!   `installLocation`, `lastUpdated`". The file is
//!   `{ "version": 2, "plugins": { "<plugin>@<marketplace>": [ { scope,
//!   installPath, version, projectPath?, gitCommitSha?, ... } ] } }` on real
//!   installs; `projectPath` is set for `project` and `local` installs
//!   (<https://code.claude.com/docs/en/plugins/cli-reference>, `plugin list
//!   --json`).
//! - <https://code.claude.com/docs/en/settings-reference#enabledplugins>:
//!   `enabledPlugins` maps `plugin-name@marketplace-name` to a Boolean, in
//!   any settings file. The loading page: "For each plugin id, the value that
//!   applies is the one from the highest-precedence source that mentions the
//!   id": user `~/.claude/settings.json`, then project `.claude/settings.json`,
//!   then local `.claude/settings.local.json`, then managed, where "`true`
//!   force-enables and `false` blocks, and no other source overrides them".
//!   "A marketplace plugin with no entry at any scope stays off, and when you
//!   install one, Claude Code writes its entry from `defaultEnabled`": so
//!   `defaultEnabled` only matters to an install, and no entry means off.
//! - <https://code.claude.com/docs/en/plugins/manifest-reference>: the
//!   manifest `.claude-plugin/plugin.json` is optional. Default parts:
//!   `skills/` ("One `<name>/SKILL.md` per skill"), `commands/`, `agents/`,
//!   `hooks/hooks.json`, `.mcp.json`. "Replaces the default: `commands`,
//!   `agents`"; "Adds to the default: `skills`. The `skills/` directory is
//!   still scanned"; "Merges: `hooks`, `mcpServers`". A `skills` entry is "a
//!   directory of `<name>/SKILL.md` folders or one folder holding
//!   `SKILL.md` directly", which is how nested Skills
//!   (`skills/engineering/tdd`) are reached. "A plugin with `SKILL.md` at its
//!   root, no `skills/`, and no `skills` key loads as a single skill".
//!
//! - <https://code.claude.com/docs/en/managed-settings>: the managed file is
//!   `managed-settings.json` in Claude Code's system folder, with
//!   `managed-settings.d/*.json` merged over it. Settings an organization
//!   delivers another way (from claude.ai or MDM), which rank above the file,
//!   can't be read here.
//! - "Claude Code doesn't let it declare components outside its own
//!   directory" (loading page): a path or link out of the Plugin is skipped.

use super::{
    Contents, Found, Installed, NoSwitch, Plugin, inside, masked, read, short_commit, split_key,
};
use crate::detect::join;
use crate::inventory::folder;
use crate::inventory::project::{claude_local_settings, claude_shared_settings};
use crate::inventory::{NotPossible, Problem, ProjectSetting, ProjectSwitch, State};
use crate::read::Fence;
use crate::{Harness, Platform, Sharing};
use serde_json::{Map, Value};
use std::fs;
use std::path::{Path, PathBuf};

const HARNESS: Harness = Harness::ClaudeCode;

/// Claude Code's Plugin install records.
pub(crate) const INSTALLED_PLUGINS: &str = ".claude/plugins/installed_plugins.json";
/// The marketplaces Claude Code has fetched.
pub(crate) const KNOWN_MARKETPLACES: &str = ".claude/plugins/known_marketplaces.json";
/// The user's settings, which hold `enabledPlugins` everywhere.
pub(crate) const USER_SETTINGS: &str = ".claude/settings.json";
/// The key in Claude Code's settings that turns Plugins on and off.
pub(crate) const ENABLED_PLUGINS: &str = "enabledPlugins";
/// A Plugin's manifest, relative to its folder.
const MANIFEST: &str = ".claude-plugin/plugin.json";

/// An MCP Server a Plugin brings: its name, definition and the file it is in.
pub(crate) type McpDefinition = (String, Value, PathBuf);

/// One install of a Plugin, as `installed_plugins.json` records it.
pub(crate) struct Record {
    pub(crate) key: String,
    pub(crate) scope: String,
    pub(crate) install_path: PathBuf,
    pub(crate) version: Option<String>,
    pub(crate) commit: Option<String>,
    pub(crate) project_path: Option<PathBuf>,
}

/// Every install record, in file order. A missing file is no records; an
/// unreadable one is reported.
pub(crate) fn records(home: &Path, problems: &mut Vec<Problem>) -> Vec<Record> {
    let mut records = recorded(home, problems);
    for record in installed_by_iskillo(home) {
        if !records.iter().any(|r| r.key == record.key) {
            records.push(record);
        }
    }
    records
}

/// The Plugins iskillo installed in its own marketplace (#31, see
/// [`crate::install_plugin`]), which load in place from its folder: one
/// user record each for the entries its catalogue lists by `./<name>` whose
/// folder is there. Claude Code records none of them in
/// `installed_plugins.json`.
fn installed_by_iskillo(home: &Path) -> Vec<Record> {
    let marketplace = join(home, crate::install_plugin::MARKETPLACE_FOLDER);
    let Ok(Some(catalogue)) =
        read::json(&marketplace.join(".claude-plugin").join("marketplace.json"))
    else {
        return Vec::new();
    };
    if catalogue.get("name").and_then(Value::as_str) != Some(crate::install_plugin::MARKETPLACE) {
        return Vec::new();
    }
    each(catalogue.get("plugins"))
        .into_iter()
        .filter_map(|entry| {
            let name = entry.get("name").and_then(Value::as_str)?;
            let source = entry.get("source").and_then(Value::as_str)?;
            let folder = source.strip_prefix("./")?;
            let plain = |part: &str| {
                !part.is_empty() && !matches!(part, "." | "..") && !part.contains(['/', '\\'])
            };
            if !plain(name) || folder != name {
                return None;
            }
            let install_path = marketplace.join(folder);
            let real = install_path
                .symlink_metadata()
                .is_ok_and(|meta| meta.is_dir());
            real.then(|| Record {
                key: format!("{name}@{}", crate::install_plugin::MARKETPLACE),
                scope: "user".to_owned(),
                install_path,
                version: None,
                commit: None,
                project_path: None,
            })
        })
        .collect()
}

/// What `installed_plugins.json` records.
fn recorded(home: &Path, problems: &mut Vec<Problem>) -> Vec<Record> {
    let file = join(home, INSTALLED_PLUGINS);
    let json = match read::json(&file) {
        Ok(Some(json)) => json,
        Ok(None) => return Vec::new(),
        Err(reason) => {
            problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &file),
                reason,
            });
            return Vec::new();
        }
    };
    let Some(plugins) = json.get("plugins").and_then(Value::as_object) else {
        return Vec::new();
    };
    let text = |install: &Value, key: &str| {
        install
            .get(key)
            .and_then(Value::as_str)
            .filter(|s| !s.is_empty())
            .map(str::to_owned)
    };
    let mut records = Vec::new();
    for (key, installs) in plugins {
        for install in installs.as_array().into_iter().flatten() {
            let Some(install_path) = text(install, "installPath") else {
                continue;
            };
            records.push(Record {
                key: key.clone(),
                scope: text(install, "scope").unwrap_or_else(|| "user".to_owned()),
                install_path: PathBuf::from(install_path),
                version: text(install, "version"),
                commit: text(install, "gitCommitSha"),
                project_path: text(install, "projectPath").map(PathBuf::from),
            });
        }
    }
    records
}

/// The install of each Plugin that applies in `project` (or everywhere when
/// `None`): one for this Project if there is one, else the user's.
pub(crate) fn applying(records: Vec<Record>, project: Option<&Path>) -> Vec<Record> {
    let for_project = |record: &Record| match (project, &record.project_path) {
        (Some(project), Some(path)) => {
            matches!(record.scope.as_str(), "project" | "local")
                && folder::canonical(path).unwrap_or_else(|_| path.clone()) == project
        }
        _ => false,
    };
    let mut chosen: Vec<Record> = Vec::new();
    for record in records {
        let wanted = record.scope == "user" || for_project(&record);
        if !wanted {
            continue;
        }
        match chosen.iter().position(|c| c.key == record.key) {
            // A Project's own install wins over the user's.
            Some(at) if for_project(&record) => chosen[at] = record,
            Some(_) => {}
            None => chosen.push(record),
        }
    }
    chosen
}

/// Where Claude Code's settings are read: the user's home, the
/// organization's folder, and the Project, if any.
#[derive(Clone, Copy)]
pub(crate) struct Where<'a> {
    pub(crate) home: &'a Path,
    pub(crate) system: &'a Path,
    pub(crate) project: Option<&'a Path>,
    pub(crate) platform: Platform,
}

pub(crate) fn plugins(at: &Where<'_>, problems: &mut Vec<Problem>) -> Vec<Found> {
    let (home, project) = (at.home, at.project);
    let records = applying(records(home, problems), project);
    if records.is_empty() {
        return Vec::new();
    }
    let layers = Layers::read(at, problems);
    let marketplaces = Marketplaces::read(home);
    records
        .into_iter()
        .map(|record| {
            let (name, marketplace) = split_key(&record.key);
            let root = &record.install_path;
            let manifest = manifest(root);
            let (contents, hook_events) = contents(root, &manifest);
            let (state, setting) = layers.state(&record.key);
            let installed = match (record.scope.as_str(), &record.project_path) {
                ("project", Some(path)) => Installed::Project {
                    project: folder::shown(home, path),
                },
                ("local", Some(path)) => Installed::Local {
                    project: folder::shown(home, path),
                },
                _ => Installed::User,
            };
            let version = manifest
                .get("version")
                .and_then(Value::as_str)
                .map(str::to_owned)
                .or_else(|| record.commit.as_deref().map(short_commit))
                .or(record.version.clone().filter(|v| v != "unknown"));
            Found {
                repository: marketplaces.repository(marketplace),
                plugin: Plugin {
                    id: format!("claude:{}", record.key),
                    key: record.key.clone(),
                    name: name.to_owned(),
                    marketplace: marketplace.to_owned(),
                    harness: HARNESS,
                    description: manifest
                        .get("description")
                        .and_then(Value::as_str)
                        .map(str::to_owned),
                    version,
                    folder: Some(folder::shown(home, root)),
                    runs_code: contents.hooks > 0,
                    contents,
                    hook_events,
                    state,
                    state_unknown: false,
                    installed,
                    no_switch: layers
                        .managed
                        .get(&record.key)
                        .is_some_and(Value::is_boolean)
                        .then_some(NoSwitch::Organization),
                    project: project.map(|_| setting),
                },
            }
        })
        .collect()
}

/// The `enabledPlugins` of each settings file that applies, lowest first:
/// everything that decides whether a Plugin is on here.
pub(crate) struct Layers {
    user: Map<String, Value>,
    shared: Map<String, Value>,
    /// An older Just-me file beside `.claude/settings.json`, when the current
    /// one is at the repository root.
    beside: Map<String, Value>,
    local: Map<String, Value>,
    managed: Map<String, Value>,
}

/// The older Just-me file beside a Project's `.claude/settings.json`, which
/// Claude Code still reads, when it keeps the current one at the repository
/// root.
pub(crate) fn older_local_settings(
    home: &Path,
    project: &Path,
    platform: Platform,
) -> Option<PathBuf> {
    let beside = join(project, ".claude/settings.local.json");
    (claude_local_settings(home, project, platform) != beside).then_some(beside)
}

impl Layers {
    pub(crate) fn read(at: &Where<'_>, problems: &mut Vec<Problem>) -> Layers {
        let home = at.home;
        let fence = match at.project {
            Some(project) => Fence::of(home, project),
            None => Fence::none(),
        };
        let mut read = |path: PathBuf| -> Map<String, Value> {
            match read::json_fenced(&fence, &path) {
                Ok(json) => enabled_plugins(json.as_ref()),
                Err(reason) => {
                    let file = folder::shown(home, &path);
                    if !problems
                        .iter()
                        .any(|p| matches!(p, Problem::UnreadableFile { file: f, .. } if *f == file))
                    {
                        problems.push(Problem::UnreadableFile { file, reason });
                    }
                    Map::new()
                }
            }
        };
        let mut managed = Map::new();
        for file in managed_files(at.system) {
            managed.extend(read(file));
        }
        let mut layers = Layers {
            user: read(join(home, USER_SETTINGS)),
            shared: Map::new(),
            beside: Map::new(),
            local: Map::new(),
            managed,
        };
        if let Some(project) = at.project {
            layers.shared = read(claude_shared_settings(project));
            if let Some(older) = older_local_settings(home, project, at.platform) {
                layers.beside = read(older);
            }
            layers.local = read(claude_local_settings(home, project, at.platform));
        }
        layers
    }

    /// The state of the Plugin `key`, and its Project setting (used only in
    /// a Project): the highest file that mentions it wins; off when none does.
    pub(crate) fn state(&self, key: &str) -> (State, ProjectSetting) {
        let value = |layer: &Map<String, Value>| layer.get(key).and_then(Value::as_bool);
        let state_of = |on: Option<bool>| {
            if on == Some(true) {
                State::On
            } else {
                State::Off
            }
        };
        let managed = value(&self.managed);
        let just_me = value(&self.local).or(value(&self.beside));
        let (shared, user) = (value(&self.shared), value(&self.user));
        let set_here = if just_me.is_some() {
            Some(Sharing::JustMe)
        } else {
            shared.map(|_| Sharing::SharedViaGit)
        };
        (
            state_of(managed.or(just_me).or(shared).or(user)),
            ProjectSetting {
                everywhere: state_of(managed.or(user)),
                set_here: set_here.filter(|_| managed.is_none()),
                switch: if managed.is_some() {
                    ProjectSwitch::NotPossible {
                        reason: NotPossible::Organization,
                    }
                } else {
                    ProjectSwitch::Saves {
                        sharing: Sharing::JustMe,
                        choices: vec![Sharing::JustMe, Sharing::SharedViaGit],
                    }
                },
            },
        )
    }

    /// The value the files under the current Just-me file give `key`.
    pub(crate) fn below_just_me(&self, key: &str) -> Option<bool> {
        [&self.beside, &self.shared, &self.user]
            .into_iter()
            .find_map(|layer| layer.get(key).and_then(Value::as_bool))
    }
}

/// The organization's settings files that exist, in the order they merge.
pub(crate) fn managed_files(system: &Path) -> Vec<PathBuf> {
    let mut dropped_in: Vec<PathBuf> = fs::read_dir(system.join("managed-settings.d"))
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension().is_some_and(|e| e == "json")
                && !path
                    .file_name()
                    .is_some_and(|n| n.to_string_lossy().starts_with('.'))
        })
        .collect();
    dropped_in.sort();
    dropped_in.insert(0, system.join("managed-settings.json"));
    dropped_in
}

/// The `enabledPlugins` object in a parsed settings file.
pub(crate) fn enabled_plugins(json: Option<&Value>) -> Map<String, Value> {
    json.and_then(|json| json.get(ENABLED_PLUGINS))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// What `known_marketplaces.json` says.
struct Marketplaces {
    known: Map<String, Value>,
}

impl Marketplaces {
    fn read(home: &Path) -> Marketplaces {
        let known = read::json(&join(home, KNOWN_MARKETPLACES))
            .ok()
            .flatten()
            .and_then(|json| json.as_object().cloned())
            .unwrap_or_default();
        Marketplaces { known }
    }

    /// `owner/repo`, a URL (any password in it hidden) or a folder, whichever
    /// the marketplace came from.
    fn repository(&self, marketplace: &str) -> Option<String> {
        let source = self.known.get(marketplace)?.get("source")?;
        ["repo", "url", "path"]
            .iter()
            .find_map(|key| source.get(*key).and_then(Value::as_str))
            .map(masked)
    }
}

/// The manifest the Plugin in `root` has: Claude Code's, or Codex's.
fn manifest_file(root: &Path) -> PathBuf {
    [MANIFEST, ".codex-plugin/plugin.json"]
        .iter()
        .map(|rel| join(root, rel))
        .find(|file| file.is_file())
        .unwrap_or_else(|| join(root, MANIFEST))
}

/// A Plugin's manifest, or an empty object when it has none (or it can't be
/// read: Claude Code then loads the standard layout).
pub(crate) fn manifest(root: &Path) -> Value {
    read::json_in(root, &root.join(MANIFEST))
        .ok()
        .flatten()
        .filter(Value::is_object)
        .unwrap_or_else(|| Value::Object(Map::new()))
}

/// The folders of every Skill the Plugin in `root` brings: each
/// `skills/<name>` with a `SKILL.md`, then each folder the manifest's
/// `skills` lists (a Skill itself, or a folder of Skills), or the Plugin
/// itself when it's a single Skill. Each once, in that order.
pub(crate) fn skill_folders(root: &Path, manifest: &Value) -> Vec<PathBuf> {
    let mut folders: Vec<PathBuf> = Vec::new();
    let mut add = |folder: PathBuf| {
        let real = folder::canonical(&folder).unwrap_or_else(|_| folder.clone());
        if !folders
            .iter()
            .any(|f| folder::canonical(f).unwrap_or_else(|_| f.clone()) == real)
        {
            folders.push(folder);
        }
    };
    let default = root.join("skills");
    for folder in skills_in(root, &default) {
        add(folder);
    }
    let declared = paths(manifest.get("skills"));
    for rel in &declared {
        let path = root.join(rel);
        if !inside(root, &path) {
            continue;
        }
        if read::is_skill(root, &path) {
            add(path);
        } else {
            for folder in skills_in(root, &path) {
                add(folder);
            }
        }
    }
    if declared.is_empty() && !default.is_dir() && read::is_skill(root, root) {
        add(root.to_path_buf());
    }
    folders
}

/// The `<name>` folders in `folder` that hold a `SKILL.md` of the Plugin's
/// own, sorted.
fn skills_in(root: &Path, folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| read::is_skill(root, path))
        .collect();
    found.sort();
    found
}

/// A manifest value that names one path or several, as relative paths.
fn paths(value: Option<&Value>) -> Vec<String> {
    match value {
        Some(Value::String(path)) => vec![path.clone()],
        Some(Value::Array(items)) => items
            .iter()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect(),
        _ => Vec::new(),
    }
}

/// The MCP Servers the Plugin in `root` brings, each with its definition and
/// the file it's in: `.mcp.json` first (with or without its `mcpServers`
/// wrapper), then each shape the manifest's `mcpServers` declares; "A server
/// name declared later replaces an earlier one". A bundle (`.mcpb`) isn't
/// opened.
pub(crate) fn mcp_servers(
    home: &Path,
    root: &Path,
    manifest: &Value,
    problems: &mut Vec<Problem>,
) -> Vec<McpDefinition> {
    let mut servers: Vec<McpDefinition> = Vec::new();
    let mut add = |json: &Value, file: &Path| {
        let map = json
            .get("mcpServers")
            .and_then(Value::as_object)
            .or_else(|| json.as_object());
        for (name, def) in map.into_iter().flatten().filter(|(_, d)| d.is_object()) {
            let server = (name.clone(), def.clone(), file.to_path_buf());
            match servers.iter_mut().find(|(n, _, _)| n == name) {
                Some(earlier) => *earlier = server,
                None => servers.push(server),
            }
        }
    };
    let mut read = |file: &Path| match read::json_in(root, file) {
        Ok(json) => json,
        Err(reason) => {
            problems.push(Problem::UnreadableFile {
                file: folder::shown(home, file),
                reason,
            });
            None
        }
    };
    let default = root.join(".mcp.json");
    if let Some(json) = read(&default) {
        add(&json, &default);
    }
    for declared in each(manifest.get("mcpServers")) {
        match declared {
            Value::String(rel) if rel.ends_with(".json") => {
                let file = crate::detect::in_folder(root, rel.trim_start_matches("./"));
                if file != default
                    && let Some(json) = read(&file)
                {
                    add(&json, &file);
                }
            }
            Value::Object(_) => add(declared, &manifest_file(root)),
            _ => {}
        }
    }
    servers
}

/// What the Plugin in `root` brings, and the events its hooks run on.
pub(crate) fn contents(root: &Path, manifest: &Value) -> (Contents, Vec<String>) {
    let markdown = |key: &str| -> usize {
        match manifest.get(key) {
            Some(value) => paths(Some(value))
                .iter()
                .map(|rel| root.join(rel))
                .map(|path| markdown_files(root, &path, 0))
                .sum(),
            None => markdown_files(root, &root.join(key), 0),
        }
    };
    let servers = mcp_servers(root, root, manifest, &mut Vec::new());

    let mut hooks = 0;
    let mut events: Vec<String> = Vec::new();
    let mut add_hooks = |json: &Value| {
        let map = json
            .get("hooks")
            .and_then(Value::as_object)
            .or_else(|| json.as_object());
        for (event, matchers) in map.into_iter().flatten() {
            let mut commands = 0;
            for matcher in matchers.as_array().into_iter().flatten() {
                commands += matcher
                    .get("hooks")
                    .and_then(Value::as_array)
                    .map_or(0, Vec::len);
            }
            if commands > 0 {
                hooks += commands;
                if !events.contains(event) {
                    events.push(event.clone());
                }
            }
        }
    };
    if let Ok(Some(json)) = read::json_in(root, &root.join("hooks").join("hooks.json")) {
        add_hooks(&json);
    }
    for declared in each(manifest.get("hooks")) {
        match declared {
            Value::String(rel) => {
                let path = root.join(rel);
                if path != root.join("hooks").join("hooks.json")
                    && let Ok(Some(json)) = read::json_in(root, &path)
                {
                    add_hooks(&json);
                }
            }
            Value::Object(_) => add_hooks(declared),
            _ => {}
        }
    }

    (
        Contents {
            skills: skill_folders(root, manifest).len(),
            mcp_servers: servers.len(),
            commands: markdown("commands"),
            agents: markdown("agents"),
            hooks,
        },
        events,
    )
}

/// A manifest value that may be one thing or a list of them.
fn each(value: Option<&Value>) -> Vec<&Value> {
    match value {
        Some(Value::Array(items)) => items.iter().collect(),
        Some(value) => vec![value],
        None => Vec::new(),
    }
}

/// How many Markdown files `path` is (a file) or holds (a folder, at any
/// depth: `commands/db/migrate.md` is `/plugin:db:migrate`). Stops a few
/// folders down, so a link back up can't loop, and never leaves the Plugin.
fn markdown_files(root: &Path, path: &Path, depth: usize) -> usize {
    let link = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    if (depth == 0 || link) && !inside(root, path) {
        return 0;
    }
    if path.is_file() {
        return usize::from(path.extension().is_some_and(|e| e == "md"));
    }
    if depth > 8 {
        return 0;
    }
    fs::read_dir(path)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| markdown_files(root, &entry.path(), depth + 1))
        .sum()
}
