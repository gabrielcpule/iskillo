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
//!   then local `.claude/settings.local.json`. "A plugin with no entry at any
//!   scope falls back to its `defaultEnabled` value", which "Defaults to
//!   `true`"; the marketplace entry's `defaultEnabled` wins over
//!   `plugin.json`'s.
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
//! Managed settings (outside the home) can force a Plugin on or off; they
//! aren't read yet.

use super::{Contents, Found, Installed, Plugin, inside, short_commit, split_key};
use crate::detect::join;
use crate::inventory::folder;
use crate::inventory::project::{claude_local_settings, claude_shared_settings};
use crate::inventory::{Problem, ProjectSetting, ProjectSwitch, State};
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
    let file = join(home, INSTALLED_PLUGINS);
    let json = match folder::read_json(&file) {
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

pub(crate) fn plugins(
    home: &Path,
    project: Option<&Path>,
    platform: Platform,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let records = applying(records(home, problems), project);
    if records.is_empty() {
        return Vec::new();
    }
    let switches = Switches::read(home, project, platform, problems);
    records
        .into_iter()
        .map(|record| {
            let (name, marketplace) = split_key(&record.key);
            let root = &record.install_path;
            let manifest = manifest(root);
            let (contents, hook_events) = contents(root, &manifest);
            let (state, setting) = switches.state(&record.key, &manifest);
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
                repository: switches.marketplaces.repository(marketplace),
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
                    installed,
                    no_switch: None,
                    project: project.map(|_| setting),
                },
            }
        })
        .collect()
}

/// Everything that decides whether a Plugin is on here.
pub(crate) struct Switches {
    layers: Layers,
    marketplaces: Marketplaces,
}

impl Switches {
    pub(crate) fn read(
        home: &Path,
        project: Option<&Path>,
        platform: Platform,
        problems: &mut Vec<Problem>,
    ) -> Switches {
        Switches {
            layers: Layers::read(home, project, platform, problems),
            marketplaces: Marketplaces::read(home),
        }
    }

    /// The state of the Plugin `key`, whose manifest is `manifest`, and its
    /// Project setting (used only in a Project).
    pub(crate) fn state(&self, key: &str, manifest: &Value) -> (State, ProjectSetting) {
        let (name, marketplace) = split_key(key);
        let default_on = self
            .marketplaces
            .default_enabled(marketplace, name)
            .or_else(|| manifest.get("defaultEnabled").and_then(Value::as_bool))
            .unwrap_or(true);
        self.layers.state(key, default_on)
    }
}

/// The `enabledPlugins` of each settings file that applies, lowest first.
pub(crate) struct Layers {
    user: Map<String, Value>,
    shared: Map<String, Value>,
    local: Map<String, Value>,
}

impl Layers {
    pub(crate) fn read(
        home: &Path,
        project: Option<&Path>,
        platform: Platform,
        problems: &mut Vec<Problem>,
    ) -> Layers {
        let mut read = |path: PathBuf| -> Map<String, Value> {
            match folder::read_json(&path) {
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
        let user = read(join(home, USER_SETTINGS));
        let Some(project) = project else {
            return Layers {
                user,
                shared: Map::new(),
                local: Map::new(),
            };
        };
        let shared = read(claude_shared_settings(project));
        // Like Skills: an older local file beside `.claude/settings.json`
        // still counts, under the one at the repository root.
        let beside = join(project, ".claude/settings.local.json");
        let root = claude_local_settings(home, project, platform);
        let mut local = if root != beside {
            read(beside)
        } else {
            Map::new()
        };
        local.extend(read(root));
        Layers {
            user,
            shared,
            local,
        }
    }

    /// The state of the Plugin `key`, and its Project setting (used only in
    /// a Project): the highest file that mentions it wins, else its default.
    pub(crate) fn state(&self, key: &str, default_on: bool) -> (State, ProjectSetting) {
        let value = |layer: &Map<String, Value>| layer.get(key).and_then(Value::as_bool);
        let state_of = |on: bool| if on { State::On } else { State::Off };
        let (local, shared, user) = (value(&self.local), value(&self.shared), value(&self.user));
        let everywhere = state_of(user.unwrap_or(default_on));
        let state = state_of(local.or(shared).or(user).unwrap_or(default_on));
        let set_here = if local.is_some() {
            Some(Sharing::JustMe)
        } else if shared.is_some() {
            Some(Sharing::SharedViaGit)
        } else {
            None
        };
        (
            state,
            ProjectSetting {
                everywhere,
                set_here,
                switch: ProjectSwitch::Saves {
                    sharing: Sharing::JustMe,
                    choices: vec![Sharing::JustMe, Sharing::SharedViaGit],
                },
            },
        )
    }

    /// The value the files below `sharing`'s give `key` in a Project: for
    /// Just me, the shared file then the user's; for Shared via git, the
    /// user's.
    pub(crate) fn below(&self, key: &str, sharing: Sharing) -> Option<bool> {
        let value = |layer: &Map<String, Value>| layer.get(key).and_then(Value::as_bool);
        match sharing {
            Sharing::JustMe => value(&self.shared).or(value(&self.user)),
            Sharing::SharedViaGit => value(&self.user),
        }
    }
}

/// The `enabledPlugins` object in a parsed settings file.
pub(crate) fn enabled_plugins(json: Option<&Value>) -> Map<String, Value> {
    json.and_then(|json| json.get(ENABLED_PLUGINS))
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// What `known_marketplaces.json` and each marketplace's own
/// `marketplace.json` say.
struct Marketplaces {
    known: Map<String, Value>,
}

impl Marketplaces {
    fn read(home: &Path) -> Marketplaces {
        let known = folder::read_json(&join(home, KNOWN_MARKETPLACES))
            .ok()
            .flatten()
            .and_then(|json| json.as_object().cloned())
            .unwrap_or_default();
        Marketplaces { known }
    }

    /// `owner/repo`, a URL or a folder, whichever the marketplace came from.
    fn repository(&self, marketplace: &str) -> Option<String> {
        let source = self.known.get(marketplace)?.get("source")?;
        ["repo", "url", "path"]
            .iter()
            .find_map(|key| source.get(*key).and_then(Value::as_str))
            .map(str::to_owned)
    }

    /// The marketplace entry's `defaultEnabled` for `plugin`.
    fn default_enabled(&self, marketplace: &str, plugin: &str) -> Option<bool> {
        let location = self
            .known
            .get(marketplace)?
            .get("installLocation")?
            .as_str()?;
        let catalog = folder::read_json(
            &Path::new(location)
                .join(".claude-plugin")
                .join("marketplace.json"),
        )
        .ok()
        .flatten()?;
        catalog
            .get("plugins")?
            .as_array()?
            .iter()
            .find(|entry| entry.get("name").and_then(Value::as_str) == Some(plugin))?
            .get("defaultEnabled")?
            .as_bool()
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
    folder::read_json(&root.join(MANIFEST))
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
    for folder in skills_in(&default) {
        add(folder);
    }
    let declared = paths(manifest.get("skills"));
    for rel in &declared {
        let path = root.join(rel);
        if !inside(root, &path) {
            continue;
        }
        if path.join("SKILL.md").is_file() {
            add(path);
        } else {
            for folder in skills_in(&path) {
                add(folder);
            }
        }
    }
    if declared.is_empty() && !default.is_dir() && root.join("SKILL.md").is_file() {
        add(root.to_path_buf());
    }
    folders
}

/// The `<name>` folders in `folder` that hold a `SKILL.md`, sorted.
fn skills_in(folder: &Path) -> Vec<PathBuf> {
    let mut found: Vec<PathBuf> = fs::read_dir(folder)
        .into_iter()
        .flatten()
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.join("SKILL.md").is_file())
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
    let mut read = |file: &Path| match folder::read_json(file) {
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
                let file = join(root, rel.trim_start_matches("./"));
                if file != default
                    && inside(root, &file)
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
                .filter(|path| inside(root, path))
                .map(|path| markdown_files(&path, 0))
                .sum(),
            None => markdown_files(&root.join(key), 0),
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
    if let Ok(Some(json)) = folder::read_json(&root.join("hooks").join("hooks.json")) {
        add_hooks(&json);
    }
    for declared in each(manifest.get("hooks")) {
        match declared {
            Value::String(rel) => {
                let path = root.join(rel);
                if path != root.join("hooks").join("hooks.json")
                    && inside(root, &path)
                    && let Ok(Some(json)) = folder::read_json(&path)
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
/// folders down, so a link back up can't loop.
fn markdown_files(path: &Path, depth: usize) -> usize {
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
        .map(|entry| markdown_files(&entry.path(), depth + 1))
        .sum()
}
