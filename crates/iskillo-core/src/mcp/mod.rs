//! MCP Servers: every server each Harness's MCP config defines, Everywhere
//! and in a Project, how it runs (in plain words), and its on/off state per
//! Harness, read fresh from the native files (ADR 0004). Turning one on or
//! off writes the Harness's own off switch and never removes a definition
//! (ADR 0002; see [`turn`]).
//!
//! Verified against each Harness's docs (November 2026):
//!
//! - **Claude Code** (<https://code.claude.com/docs/en/mcp>): user servers are
//!   `mcpServers` at the top of `~/.claude.json`, local ones (one Project,
//!   Just me) `projects.<folder>.mcpServers` there, project ones (Shared via
//!   git) `mcpServers` in the Project's `.mcp.json`; for one name, local beats
//!   project beats user. Its only off switch is per Project: the `/mcp` panel
//!   "records your choice per project in `~/.claude.json`" in
//!   `projects.<folder>.disabledMcpServers`, which covers user, local and
//!   Plugin servers, the organization's and claude.ai connectors. Servers
//!   from `.mcp.json` are turned off instead with `disabledMcpjsonServers`
//!   in any settings file ("A `disabledMcpjsonServers` entry in any settings
//!   file still rejects the server",
//!   <https://code.claude.com/docs/en/settings-reference>). There's no off
//!   switch for every Project (`deniedMcpServers` is a block list that no
//!   Project can undo, not an off switch), so Everywhere, Claude Code servers
//!   are shown without one ([`McpNotPossible::ClaudeCodeTurnsOffPerProject`]).
//!   Plugin servers are named `plugin:<plugin>:<server>`; claude.ai connectors
//!   by their display name (Claude Code records the ones it has connected in
//!   `claudeAiMcpEverConnected`), and `disableClaudeAiConnectors: true` in any
//!   settings file turns them all off. The organization's servers are in
//!   `managed-mcp.json` and `managedMcpServers` in `managed-settings.json`, in
//!   Claude Code's system folder (<https://code.claude.com/docs/en/managed-mcp>).
//! - **Codex** (<https://learn.chatgpt.com/docs/extend/mcp>): `[mcp_servers.<name>]`
//!   in `~/.codex/config.toml` (and a trusted Project's `.codex/config.toml`)
//!   with `command`, `args`, `env` or `url`, `bearer_token_env_var`,
//!   `http_headers`; "Set `enabled = false` to disable a server without
//!   deleting it". Codex merges the Project layer over the user's key by key
//!   (`merge_toml_values` in `codex-rs/config/src/merge.rs`), so a Project's
//!   `enabled = false` turns a user server off there.
//! - **OpenCode** (<https://opencode.ai/docs/mcp-servers/>, schema at
//!   <https://opencode.ai/config.json>): `mcp.servers.<name>` with `type`
//!   `local` (`command` array, `environment`) or `remote` (`url`, `headers`),
//!   and `"disabled": true` to keep one without connecting it. The older
//!   `mcp.<name>` with `enabled` is still read (marked deprecated); iskillo
//!   writes each server's switch in the shape it's written in. "A
//!   higher-precedence project config replaces the entire server object with
//!   the same name", so turning a global server off for one Project would
//!   copy its whole definition, settings and keys included, into the
//!   Project's shared file: not offered
//!   ([`McpNotPossible::OpenCodeWouldCopyTheServer`]).
//!
//! Secret values never leave the core: environment variables and headers are
//! listed by name only, and arguments or address parts that look like keys
//! are masked ([`mask`]).

mod claude_code;
pub(crate) mod codex;
pub(crate) mod mask;
mod opencode;
mod turn;

use crate::inventory::{GroupCount, Problem, Scope, State};
use crate::read::Fence;
use crate::{Harness, Sharing, ShownPath};
use serde::Serialize;
use std::path::Path;

pub use turn::McpTurnError;

/// Claude Code's state file, relative to the home: user and local MCP
/// Servers and the per-Project off switches.
pub(crate) const CLAUDE_STATE_FILE: &str = claude_code::STATE_FILE;
/// Claude Code's per-Project off switch for user, local and Plugin servers.
pub(crate) const CLAUDE_DISABLED: &str = claude_code::DISABLED;

/// The key Claude Code files `project` under in `~/.claude.json` (whose text
/// is `state`): the one it already has, or the folder as Claude Code writes
/// it (with forward slashes on Windows).
pub(crate) fn claude_code_project_key(
    state: &str,
    project: &Path,
    platform: crate::Platform,
) -> String {
    let state: serde_json::Value = crate::parse::json(state).unwrap_or(serde_json::Value::Null);
    if let Some(key) = claude_code::project_key(&state, project) {
        return key.to_owned();
    }
    let key = project.display().to_string();
    if platform == crate::Platform::Windows {
        key.replace('\\', "/")
    } else {
        key
    }
}

/// The MCP files of the Project in `project` that aren't settings files
/// watched for Skills already: Claude Code's `.mcp.json` and Codex's
/// Project `config.toml`.
pub(crate) fn project_files(project: &Path) -> Vec<std::path::PathBuf> {
    vec![
        crate::detect::join(project, claude_code::PROJECT_MCP_FILE),
        crate::detect::in_folder(project, codex::PROJECT_CONFIG),
    ]
}

/// The servers that came from one place.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpGroup {
    /// Stable and unique in the inventory, like `settings` or
    /// `plugin:pdf-kit@acme-tools`.
    pub id: String,
    pub source: McpSource,
    /// The file or folder these servers are defined in, as secondary text,
    /// when there's one.
    pub place: Option<ShownPath>,
    /// Sorted by name.
    pub items: Vec<McpServer>,
    /// "x of y on", one per Harness in the inventory's columns.
    pub counts: Vec<GroupCount>,
}

/// Where a group of MCP Servers is defined. The UI words each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum McpSource {
    /// In each Harness's own settings for the user, so it's there everywhere.
    Settings,
    /// In the Project's own files: Just me (Claude Code's local servers in
    /// `~/.claude.json`) or Shared via git (`.mcp.json`, the Project's
    /// `.codex/config.toml` or `opencode.json`).
    #[serde(rename_all = "camelCase")]
    Project { sharing: Sharing },
    /// Comes with a Plugin, which turns it on and off.
    #[serde(rename_all = "camelCase")]
    Plugin { plugin: String, marketplace: String },
    /// A connector of the user's claude.ai account.
    ClaudeAi,
    /// Provided by the user's organization.
    Organization,
}

/// One MCP Server, by name, with an entry per Harness that defines it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpServer {
    /// Stable and unique in the inventory: the group id, `/`, the name.
    pub id: String,
    pub kind: McpKind,
    /// The name the Harnesses know it by.
    pub name: String,
    /// One entry per Harness that defines it, in [`Harness`] order.
    pub harnesses: Vec<McpEntry>,
}

/// Always `mcpServer`; there so the UI can tell items apart.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum McpKind {
    McpServer,
}

impl McpServer {
    /// This server's entry for `harness`, when that Harness defines it.
    pub fn entry(&self, harness: Harness) -> Option<&McpEntry> {
        self.harnesses.iter().find(|entry| entry.harness == harness)
    }
}

/// How one Harness has an MCP Server.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpEntry {
    pub harness: Harness,
    pub state: State,
    /// How it runs, with secret values hidden.
    pub transport: Transport,
    /// How it runs, values and all, for Check my setup's rules only (a key
    /// hidden in [`McpEntry::transport`] can hide a command too). Never
    /// serialized or printed.
    #[serde(skip)]
    pub(crate) unmasked: Unmasked,
    /// The environment variables its definition reads values from (Claude
    /// Code's `${NAME}` without a default, Codex's `env_vars`,
    /// `bearer_token_env_var` and `env_http_headers`, OpenCode's
    /// `{env:NAME}`): what the user sets up for it to work, by name only.
    /// An install writes every secret this way (#31), so it "Needs setup".
    #[serde(skip_serializing_if = "Vec::is_empty")]
    pub needs_setup: Vec<String>,
    /// The file its definition is in; `None` when no local file has it (a
    /// claude.ai connector).
    pub defined_in: Option<ShownPath>,
    /// Who turns it on and off, when that isn't iskillo. Shown, never
    /// switched here.
    pub managed_by: Option<ManagedBy>,
    /// Why this Harness can't turn it on or off here, when it can't.
    pub not_possible: Option<McpNotPossible>,
    /// At Project scope: whether it follows Everywhere or the Project has a
    /// setting of its own, and how a switch here saves. `None` Everywhere
    /// and for servers managed elsewhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<McpProjectSetting>,
}

/// A server's definition as a `.mcp.json` server object, unmasked: `command`,
/// `args` and `env`, or `type`, `url` and `headers` (and Claude Code's
/// `headersHelper`), with their values. `None` when the definition says
/// neither how to start it nor where it is. It never leaves the core: it
/// isn't serialized, and `Debug` doesn't show it.
#[derive(Clone, Default, PartialEq, Eq)]
pub(crate) struct Unmasked(pub(crate) Option<serde_json::Value>);

impl std::fmt::Debug for Unmasked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Unmasked(…)")
    }
}

impl Unmasked {
    /// `server`, when it says how to start it or where it is.
    fn of(server: serde_json::Map<String, serde_json::Value>) -> Unmasked {
        let runs = server.contains_key("command") || server.contains_key("url");
        Unmasked(runs.then_some(serde_json::Value::Object(server)))
    }
}

/// At Project scope, where one Harness's state for a server comes from.
/// The same shape as a Skill's [`ProjectSetting`](crate::inventory::ProjectSetting).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct McpProjectSetting {
    /// The state it would have here without a setting of this Project's own.
    pub everywhere: State,
    /// Set when this Project has its own setting for it, with who it reaches.
    pub set_here: Option<Sharing>,
    pub switch: McpProjectSwitch,
}

/// How a switch in a Project saves for one Harness, or why there's none.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum McpProjectSwitch {
    /// It saves as `sharing` unless another of `choices` is asked for.
    #[serde(rename_all = "camelCase")]
    Saves {
        sharing: Sharing,
        choices: Vec<Sharing>,
    },
    #[serde(rename_all = "camelCase")]
    NotPossible { reason: McpNotPossible },
}

/// How an MCP Server runs, in parts the UI words plainly. Values that could
/// be secrets are never included.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Transport {
    /// A program on this computer (stdio).
    #[serde(rename_all = "camelCase")]
    Command {
        command: String,
        /// Its arguments, with anything that looks like a key masked.
        args: Vec<String>,
        /// The names of the environment variables it's given, never their
        /// values.
        env: Vec<String>,
    },
    /// A server on the internet (or the local network), at an address.
    #[serde(rename_all = "camelCase")]
    Url {
        /// The address, with query values and passwords masked.
        url: String,
        protocol: Protocol,
        /// The names of the headers sent, never their values.
        headers: Vec<String>,
        /// The environment variable a bearer token is read from (Codex's
        /// `bearer_token_env_var`).
        token_from: Option<String>,
    },
    /// No local file says how it runs (a claude.ai connector).
    Unknown,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Protocol {
    /// Streamable HTTP.
    Http,
    /// Server-sent events (older).
    Sse,
    /// WebSocket.
    Ws,
}

/// Who turns a server on and off when iskillo doesn't.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ManagedBy {
    /// The Plugin it comes with.
    #[serde(rename_all = "camelCase")]
    Plugin { plugin: String },
    /// The user's claude.ai account (claude.ai/customize/connectors).
    ClaudeAiAccount,
    /// The user's organization.
    Organization,
}

/// Why a Harness can't turn a server on or off in a place. The UI words each.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum McpNotPossible {
    /// Claude Code only turns MCP servers off one Project at a time.
    ClaudeCodeTurnsOffPerProject,
    /// A server from the Project's `.mcp.json` is turned off in the user's
    /// own Claude Code settings (`disabledMcpjsonServers`), for every Project.
    ClaudeCodeOffInYourSettings,
    /// OpenCode would need the whole server copied into the Project's file.
    OpenCodeWouldCopyTheServer,
    /// Codex ignores this Project's settings until the Project is trusted.
    CodexProjectNotTrusted,
}

/// One server one Harness adapter found, before grouping.
pub(crate) struct Found {
    pub(crate) group_id: String,
    pub(crate) source: McpSource,
    pub(crate) place: Option<ShownPath>,
    pub(crate) name: String,
    pub(crate) entry: McpEntry,
}

/// What the adapters read from outside the home: Claude Code's system folder.
pub(crate) struct Paths<'a> {
    pub(crate) home: &'a crate::detect::Homes,
    pub(crate) claude_code_system: &'a Path,
}

/// Every MCP Server the Harnesses in `harnesses` have in `scope`, grouped.
pub(crate) fn build(
    paths: &Paths<'_>,
    harnesses: &[Harness],
    scope: &Scope,
    problems: &mut Vec<Problem>,
) -> Vec<McpGroup> {
    let home = paths.home.canonical();
    let paths = Paths {
        home: &home,
        claude_code_system: paths.claude_code_system,
    };
    let project = match scope {
        Scope::Project(folder) => Some(canonical(folder)),
        _ => None,
    };
    let project = project.as_deref();
    let mut found = Vec::new();
    for harness in harnesses {
        match harness {
            Harness::ClaudeCode => found.extend(claude_code::servers(&paths, project, problems)),
            Harness::Codex => found.extend(codex::servers(&paths, project, problems)),
            Harness::OpenCode => found.extend(opencode::servers(&paths, project, problems)),
        }
    }
    for found in &mut found {
        if found.entry.needs_setup.is_empty() {
            found.entry.needs_setup = reads_from_env(found.entry.harness, &found.entry.unmasked);
        }
    }
    group(harnesses, found)
}

/// The variables a Claude Code (`${NAME}`, not `${NAME:-default}`) or
/// OpenCode (`{env:NAME}`) definition reads from the environment. Codex's
/// adapter lists its own.
fn reads_from_env(harness: Harness, unmasked: &Unmasked) -> Vec<String> {
    fn strings<'a>(value: &'a serde_json::Value, out: &mut Vec<&'a str>) {
        match value {
            serde_json::Value::String(text) => out.push(text),
            serde_json::Value::Array(items) => items.iter().for_each(|v| strings(v, out)),
            serde_json::Value::Object(map) => map.values().for_each(|v| strings(v, out)),
            _ => {}
        }
    }
    let Some(def) = &unmasked.0 else {
        return Vec::new();
    };
    let (open, close) = match harness {
        Harness::ClaudeCode => ("${", "}"),
        Harness::OpenCode => ("{env:", "}"),
        Harness::Codex => return Vec::new(),
    };
    let mut texts = Vec::new();
    strings(def, &mut texts);
    let mut names = Vec::new();
    for text in texts {
        let mut rest = text;
        while let Some(at) = rest.find(open) {
            rest = &rest[at + open.len()..];
            let Some(end) = rest.find(close) else { break };
            names.push(rest[..end].to_owned());
            rest = &rest[end..];
        }
    }
    tidy_variables(names)
}

/// Variable names only (letters, digits and `_`, not starting with a
/// digit), each once, in order: anything else (a default, a stray brace)
/// is no variable to set up.
pub(crate) fn tidy_variables(names: Vec<String>) -> Vec<String> {
    let mut tidy: Vec<String> = Vec::new();
    for name in names {
        let plain = name.len() <= 128
            && name
                .chars()
                .next()
                .is_some_and(|c| c.is_ascii_alphabetic() || c == '_')
            && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_');
        if plain && !tidy.contains(&name) {
            tidy.push(name);
        }
    }
    tidy
}

fn group(harnesses: &[Harness], found: Vec<Found>) -> Vec<McpGroup> {
    let mut groups: Vec<McpGroup> = Vec::new();
    for found in found {
        let at = match groups.iter().position(|g| g.id == found.group_id) {
            Some(at) => at,
            None => {
                groups.push(McpGroup {
                    id: found.group_id.clone(),
                    source: found.source,
                    place: found.place,
                    items: Vec::new(),
                    counts: Vec::new(),
                });
                groups.len() - 1
            }
        };
        let group = &mut groups[at];
        match group.items.iter_mut().find(|s| s.name == found.name) {
            Some(server) => server.harnesses.push(found.entry),
            None => group.items.push(McpServer {
                id: format!("{}/{}", group.id, found.name),
                kind: McpKind::McpServer,
                name: found.name,
                harnesses: vec![found.entry],
            }),
        }
    }
    for group in &mut groups {
        group.items.sort_by(|a, b| a.name.cmp(&b.name));
        for server in &mut group.items {
            server.harnesses.sort_by_key(|e| e.harness);
        }
        group.counts = counts(harnesses, &group.items);
    }
    groups.sort_by(|a, b| {
        order(&a.source)
            .cmp(&order(&b.source))
            .then(a.id.cmp(&b.id))
    });
    groups
}

/// The Project's own servers first, then the user's, then those managed
/// elsewhere.
fn order(source: &McpSource) -> u8 {
    match source {
        McpSource::Project {
            sharing: Sharing::JustMe,
        } => 0,
        McpSource::Project {
            sharing: Sharing::SharedViaGit,
        } => 1,
        McpSource::Settings => 2,
        McpSource::Plugin { .. } => 3,
        McpSource::ClaudeAi => 4,
        McpSource::Organization => 5,
    }
}

fn counts(harnesses: &[Harness], servers: &[McpServer]) -> Vec<GroupCount> {
    harnesses
        .iter()
        .map(|&harness| {
            let mut count = GroupCount::new(harness, 0, 0, 0);
            for entry in servers.iter().filter_map(|s| s.entry(harness)) {
                if entry.managed_by.is_some() {
                    count.managed_elsewhere += 1;
                } else {
                    count.of += 1;
                    if entry.state == State::On {
                        count.on += 1;
                    }
                }
            }
            count
        })
        .collect()
}

fn canonical(path: &Path) -> std::path::PathBuf {
    dunce::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
}

fn shown(home: &Path, path: &Path) -> ShownPath {
    ShownPath {
        shown: crate::detect::shown_from_home(home, path),
        path: path.to_path_buf(),
    }
}

/// The text of `path`, `None` when it doesn't exist; a problem (and `None`)
/// when it can't be read (see [`crate::read`]), or when it's a file of the
/// Project in `fence` that leads outside it.
fn read_text_in(
    home: &Path,
    fence: &Fence,
    path: &Path,
    problems: &mut Vec<Problem>,
) -> Option<String> {
    match fence.settings(path) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            problems.push(unreadable(home, path, e.to_string()));
            None
        }
    }
}

fn unreadable(home: &Path, path: &Path, reason: String) -> Problem {
    Problem::UnreadableFile {
        file: shown(home, path),
        reason,
    }
}

/// Whether two folder names (as a Harness writes them, as keys) are the same
/// folder.
fn same_folder(written: &str, folder: &Path) -> bool {
    let written = Path::new(written);
    written == folder || canonical(written) == folder
}

/// The value at `key` of an object, as an object (empty when absent).
fn names_of(value: Option<&serde_json::Value>) -> Vec<String> {
    match value {
        Some(serde_json::Value::Object(map)) => map.keys().cloned().collect(),
        _ => Vec::new(),
    }
}

/// A list of strings at `value` (empty when absent or not a list).
fn strings(value: Option<&serde_json::Value>) -> Vec<String> {
    value
        .and_then(serde_json::Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|v| v.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

fn url_transport(
    url: &str,
    protocol: Protocol,
    headers: Vec<String>,
    token_from: Option<String>,
) -> Transport {
    Transport::Url {
        url: mask::url(url),
        protocol,
        headers,
        token_from,
    }
}

fn command_transport(command: &str, args: &[String], env: Vec<String>) -> Transport {
    Transport::Command {
        command: command.to_owned(),
        args: mask::args(args),
        env,
    }
}

impl crate::Inventory {
    /// Every MCP Server, group by group.
    pub fn all_mcp_servers(&self) -> impl Iterator<Item = &McpServer> {
        self.mcp_servers.iter().flat_map(|group| &group.items)
    }

    /// The first MCP Server named `name`, or with inventory id `name`.
    pub fn mcp_server(&self, name: &str) -> Option<&McpServer> {
        self.all_mcp_servers()
            .find(|server| server.id == name)
            .or_else(|| self.all_mcp_servers().find(|server| server.name == name))
    }

    /// How many MCP Servers are on in each Harness, over every group.
    pub fn mcp_counts(&self) -> Vec<GroupCount> {
        let servers: Vec<McpServer> = self.all_mcp_servers().cloned().collect();
        counts(&self.harnesses, &servers)
    }
}
