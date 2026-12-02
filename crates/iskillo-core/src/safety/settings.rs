//! The commands a Harness runs by itself, or with an MCP Server: what the
//! settings files in a Source declare.
//!
//! Read strictly. A file where a Harness looks for such commands is either
//! understood whole, or it's *unread*: reported as not understood, along with
//! whatever could be read of it. There are more shapes than this knows, and
//! guessing that an unknown one runs nothing is how a command hides.

use super::bytes;
use super::report::{HookEntry, McpServerEntry, McpTransport, PluginEntry};
use super::tree::{Tree, TreeFile};
use regex::Regex;
use serde_json::Value;
use std::collections::BTreeSet;
use std::sync::OnceLock;

/// More hooks or MCP Servers than anyone declares: the rest aren't looked at,
/// and the file that declares them is unread.
const MAX_DECLARED: usize = 500;
/// Settings bigger than this aren't parsed.
const MAX_SETTINGS_BYTES: usize = 1024 * 1024;
/// A command longer than this is cut, and the file that declares it is
/// unread.
const MAX_COMMAND_BYTES: usize = 8 * 1024;

/// What the settings files declare.
#[derive(Default)]
pub(crate) struct Declared {
    pub plugins: Vec<PluginEntry>,
    pub hooks: Vec<HookEntry>,
    pub servers: Vec<McpServerEntry>,
    /// What each MCP Server's command comes to, with its environment.
    pub server_commands: Vec<ServerCommand>,
    /// Files that declare something and weren't understood.
    pub unread: BTreeSet<String>,
}

pub(crate) struct ServerCommand {
    pub command: String,
    pub file: String,
    pub line: Option<usize>,
}

impl Declared {
    /// Every command, for telling which files they run.
    pub fn commands(&self) -> impl Iterator<Item = &str> {
        self.hooks
            .iter()
            .map(|hook| hook.command.as_str())
            .chain(self.server_commands.iter().map(|s| s.command.as_str()))
    }
}

/// The words of a command that could be file names, lower case.
pub(crate) fn words(command: &str) -> impl Iterator<Item = String> {
    command
        .split(|c: char| !(c.is_alphanumeric() || matches!(c, '.' | '-' | '_')))
        .filter(|word| !word.is_empty())
        .map(str::to_lowercase)
}

/// Reads every settings file in `tree`.
pub(crate) fn read(tree: &Tree) -> Declared {
    let mut reader = Reader {
        tree,
        out: Declared::default(),
        done: BTreeSet::new(),
        line_starts: None,
    };
    for file in &tree.files {
        reader.file(file);
    }
    reader.out
}

/// A settings file, by its place.
enum Place {
    Hooks,
    Servers,
    Manifest,
    Marketplace,
    /// Claude Code's own settings. `true` where Claude Code loads them.
    Settings(bool),
    LanguageServers,
    /// An MCP Registry `server.json`.
    Registry,
    /// Where a Harness looks for commands, in a format that isn't read.
    OpenCode,
    CodexConfig,
    Unsupported,
    /// Any other JSON, which may be an example of one of these.
    Other,
}

fn place(path: &str) -> Option<Place> {
    let path = path.to_ascii_lowercase();
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", &path));
    let parent = folder.rsplit('/').next().unwrap_or(folder);
    Some(match name {
        "hooks.json" => Place::Hooks,
        ".mcp.json" => Place::Servers,
        ".lsp.json" => Place::LanguageServers,
        "plugin.json" if matches!(parent, ".claude-plugin" | ".codex-plugin") => Place::Manifest,
        "marketplace.json" if parent == ".claude-plugin" => Place::Marketplace,
        "settings.json" | "settings.local.json" => Place::Settings(parent == ".claude"),
        "server.json" => Place::Registry,
        "opencode.json" | "opencode.jsonc" => Place::OpenCode,
        "config.toml" if parent == ".codex" => Place::CodexConfig,
        "monitors.json" if parent == "monitors" => Place::Unsupported,
        _ if name.ends_with(".json") => Place::Other,
        _ => return None,
    })
}

struct Reader<'a> {
    tree: &'a Tree,
    out: Declared,
    /// Files read already.
    done: BTreeSet<String>,
    /// Where the lines of the file being read start.
    line_starts: Option<(&'a str, Vec<usize>)>,
}

impl<'a> Reader<'a> {
    fn file(&mut self, file: &'a TreeFile) {
        if declares_in_front_matter(file) {
            self.unread(file);
        }
        let Some(place) = place(&file.path) else {
            return;
        };
        let parsed = json(file);
        match (place, &parsed) {
            (Place::Hooks, Some(json)) => self.hooks_file(file, json),
            (Place::Servers, Some(json)) => self.servers_file(file, json),
            (Place::Manifest, Some(json)) => self.manifest(file, json),
            (Place::Marketplace, Some(json)) => self.marketplace(file, json),
            (Place::Settings(loaded), Some(json)) => self.settings(file, json, loaded),
            (Place::LanguageServers, Some(json)) => self.language_servers(file, json),
            (Place::Registry, Some(json)) => {
                registry_server(file, json, &mut self.out.servers);
                self.other(file, json);
            }
            (Place::Other, Some(json)) => self.other(file, json),
            (Place::OpenCode, parsed) => {
                if !parsed.as_ref().is_some_and(is_inert_opencode) {
                    self.unread(file);
                }
            }
            (Place::CodexConfig, _) => {
                if !is_inert_codex(file) {
                    self.unread(file);
                }
            }
            (Place::Unsupported, _) => self.unread(file),
            // JSON that isn't, where nothing loads it.
            (Place::Registry | Place::Other | Place::Settings(false), None) => {}
            (_, None) => self.unread(file),
        }
    }

    fn unread(&mut self, file: &TreeFile) {
        self.out.unread.insert(file.path.clone());
    }

    /// `{ "hooks": { ... } }`, or the events themselves.
    fn hooks_file(&mut self, file: &'a TreeFile, json: &Value) {
        if !self.done.insert(file.path.clone()) {
            return;
        }
        let Some(object) = json.as_object() else {
            return self.unread(file);
        };
        match object.get("hooks") {
            Some(events) => {
                if object
                    .keys()
                    .any(|k| !matches!(k.as_str(), "hooks" | "description" | "version" | "$schema"))
                {
                    self.unread(file);
                }
                self.events(file, events);
            }
            None => self.events(file, json),
        }
    }

    /// Claude Code's hook shape: `{ "<Event>": [ { "matcher": "...", "hooks":
    /// [ { "type": "command", "command": "..." } ] } ] }`. Some tools leave
    /// out the groups.
    fn events(&mut self, file: &'a TreeFile, events: &Value) {
        let Some(events) = events.as_object() else {
            return self.unread(file);
        };
        for (event, groups) in events {
            let Some(groups) = groups.as_array() else {
                // `"description": "..."` beside the events.
                if !groups.is_string() || event != "description" {
                    self.unread(file);
                }
                continue;
            };
            for group in groups {
                let Some(object) = group.as_object() else {
                    self.unread(file);
                    continue;
                };
                let matcher = string(group, "matcher").filter(|m| !m.is_empty());
                match object.get("hooks") {
                    Some(Value::Array(hooks)) => {
                        if object
                            .keys()
                            .any(|k| !matches!(k.as_str(), "hooks" | "matcher" | "description"))
                        {
                            self.unread(file);
                        }
                        for hook in hooks {
                            self.hook(file, event, &matcher, hook);
                        }
                    }
                    Some(_) => self.unread(file),
                    None => self.hook(file, event, &matcher, group),
                }
            }
        }
    }

    fn hook(&mut self, file: &'a TreeFile, event: &str, matcher: &Option<String>, hook: &Value) {
        const INERT: &[&str] = &[
            "type",
            "matcher",
            "timeout",
            "async",
            "asyncRewake",
            "rewakeMessage",
            "rewakeSummary",
            "if",
            "shell",
            "statusMessage",
            "once",
            "description",
            "name",
            "id",
        ];
        const COMMANDS: &[&str] = &["command", "bash", "powershell"];
        let Some(object) = hook.as_object() else {
            return self.unread(file);
        };
        let of_a_command = object
            .get("type")
            .is_none_or(|kind| kind.as_str() == Some("command"));
        let mut any = false;
        for (key, value) in object {
            let key = key.as_str();
            if COMMANDS.contains(&key) {
                match with_args(value, object.get("args")) {
                    Some(command) => {
                        any = true;
                        self.add_hook(file, event, matcher.clone(), command);
                    }
                    None => self.unread(file),
                }
            } else if key != "args" && !INERT.contains(&key) {
                self.unread(file);
            }
        }
        if !any || !of_a_command {
            self.unread(file);
        }
    }

    fn add_hook(
        &mut self,
        file: &'a TreeFile,
        event: &str,
        matcher: Option<String>,
        command: String,
    ) {
        if self.out.hooks.len() >= MAX_DECLARED {
            return self.unread(file);
        }
        let after = match self.out.hooks.last() {
            Some(last) if last.file == file.path => last.line,
            _ => 0,
        };
        let line = self
            .line_of(file, &command, after)
            .or_else(|| self.line_of(file, "command", after))
            .unwrap_or(after.max(1));
        let command = self.within_limit(file, command);
        self.out.hooks.push(HookEntry {
            event: event.to_owned(),
            matcher,
            command,
            file: file.path.clone(),
            line,
        });
    }

    /// The line the JSON string `value` is on, after line `after`.
    fn line_of(&mut self, file: &'a TreeFile, value: &str, after: usize) -> Option<usize> {
        let text = file.text.as_deref()?;
        let encoded = serde_json::to_string(value).ok()?;
        let encoded = encoded.trim_matches('"');
        if self.line_starts.as_ref().map(|(path, _)| *path) != Some(&file.path) {
            let starts = std::iter::once(0)
                .chain(text.match_indices('\n').map(|(at, _)| at + 1))
                .collect();
            self.line_starts = Some((&file.path, starts));
        }
        let (_, starts) = self.line_starts.as_ref()?;
        let from = *starts.get(after)?;
        let at = from + text.get(from..)?.find(encoded)?;
        Some(starts.partition_point(|start| *start <= at))
    }

    fn within_limit(&mut self, file: &TreeFile, mut command: String) -> String {
        if command.len() > MAX_COMMAND_BYTES {
            self.unread(file);
            let mut end = MAX_COMMAND_BYTES;
            while !command.is_char_boundary(end) {
                end -= 1;
            }
            command.truncate(end);
        }
        command
    }

    /// `.mcp.json`: `{ "mcpServers": { ... } }`, or the servers themselves.
    fn servers_file(&mut self, file: &'a TreeFile, json: &Value) {
        if !self.done.insert(file.path.clone()) {
            return;
        }
        let Some(object) = json.as_object() else {
            return self.unread(file);
        };
        match object.get("mcpServers") {
            Some(servers) => {
                if object.keys().any(|k| {
                    !matches!(k.as_str(), "mcpServers" | "$schema" | "description")
                        && !k.starts_with('_')
                }) {
                    self.unread(file);
                }
                self.servers(file, servers, true);
            }
            None => self.servers(file, json, true),
        }
    }

    /// MCP Servers by name. Where `strict`, anything but a server this reads
    /// whole makes the file unread.
    fn servers(&mut self, file: &'a TreeFile, servers: &Value, strict: bool) {
        const INERT: &[&str] = &[
            "type",
            "transport",
            "command",
            "args",
            "env",
            "env_vars",
            "url",
            "serverUrl",
            "httpUrl",
            "headers",
            "http_headers",
            "headersHelper",
            "cwd",
            "timeout",
            "tool_timeout_sec",
            "startup_timeout_sec",
            "bearer_token_env_var",
            "oauth",
            "oauth_resource",
            "scopes",
            "note",
            "description",
            "name",
            "title",
            "icon",
            "disabled",
            "enabled",
            "alwaysAllow",
            "autoApprove",
            "trust",
            "tools",
            "enabled_tools",
            "disabled_tools",
        ];
        let not_understood = |reader: &mut Self| {
            if strict {
                reader.unread(file);
            }
        };
        let Some(servers) = servers.as_object() else {
            return not_understood(self);
        };
        for (name, server) in servers {
            if name.starts_with('_') || name == "$schema" {
                continue;
            }
            let Some(object) = server.as_object() else {
                not_understood(self);
                continue;
            };
            if object
                .keys()
                .any(|k| !INERT.contains(&k.as_str()) && !k.starts_with('_'))
            {
                not_understood(self);
            }
            if self.out.servers.len() >= MAX_DECLARED {
                self.unread(file);
                return;
            }
            let command = match object.get("command") {
                None => None,
                Some(program) => match with_args(program, object.get("args")) {
                    Some(command) => Some(self.within_limit(file, command)),
                    None => {
                        not_understood(self);
                        continue;
                    }
                },
            };
            let url = ["url", "serverUrl", "httpUrl"]
                .iter()
                .find_map(|key| string(server, key));
            if command.is_none() && url.is_none() {
                not_understood(self);
            }
            if let Some(command) = &command {
                let mut whole: String = object
                    .get("env")
                    .and_then(Value::as_object)
                    .into_iter()
                    .flatten()
                    .filter_map(|(key, value)| Some(format!("{key}={} ", value.as_str()?)))
                    .collect();
                whole.push_str(command);
                let whole = self.within_limit(file, whole);
                let program = string(server, "command").unwrap_or_default();
                let line = self.line_of(file, &program, 0);
                self.out.server_commands.push(ServerCommand {
                    line,
                    command: whole,
                    file: file.path.clone(),
                });
            }
            if let Some(helper) = object.get("headersHelper") {
                match helper.as_str() {
                    Some(helper) => {
                        self.add_hook(file, "headersHelper", None, helper.to_owned());
                    }
                    None => not_understood(self),
                }
            }
            let transport = match string(server, "type").as_deref() {
                Some(kind) => transport(kind),
                None if command.is_some() => McpTransport::Stdio,
                None => McpTransport::Http,
            };
            self.out.servers.push(McpServerEntry {
                name: name.clone(),
                transport,
                command,
                url,
                file: file.path.clone(),
            });
        }
    }

    /// A Plugin's manifest, Claude Code's or Codex's.
    fn manifest(&mut self, file: &'a TreeFile, json: &Value) {
        if json.is_object() {
            self.out.plugins.push(PluginEntry {
                name: string(json, "name").unwrap_or_else(|| "unnamed".into()),
                version: string(json, "version"),
                description: string(json, "description"),
                manifest: file.path.clone(),
            });
        }
        // The folder that holds `.claude-plugin`.
        let root = file.path.rsplitn(3, '/').nth(2).unwrap_or("").to_owned();
        self.components(file, json, &root);
    }

    /// `.claude-plugin/marketplace.json`: each Plugin it lists can declare
    /// what a manifest can.
    fn marketplace(&mut self, file: &'a TreeFile, json: &Value) {
        let root = file.path.rsplitn(3, '/').nth(2).unwrap_or("").to_owned();
        let Some(plugins) = json.get("plugins").and_then(Value::as_array) else {
            return self.unread(file);
        };
        for plugin in plugins {
            // A folder here; elsewhere is another repository.
            let folder = plugin
                .get("source")
                .and_then(Value::as_str)
                .and_then(|source| resolve(&root, source))
                .unwrap_or_else(|| root.clone());
            self.components(file, plugin, &folder);
        }
    }

    /// What a Plugin declares, in its manifest or a marketplace.
    fn components(&mut self, file: &'a TreeFile, json: &Value, root: &str) {
        /// About the Plugin, or folders whose files are looked at anyway.
        const INERT: &[&str] = &[
            "name",
            "version",
            "description",
            "author",
            "homepage",
            "repository",
            "license",
            "keywords",
            "tags",
            "category",
            "displayName",
            "interface",
            "logo",
            "icon",
            "types",
            "suggestedPrompts",
            "privacyPolicyUrl",
            "documentationUrl",
            "supportUrl",
            "schemaVersion",
            "$schema",
            "strict",
            "source",
            "owner",
            "relevance",
            "userConfig",
            "skills",
            "commands",
            "agents",
            "outputStyles",
            "apps",
        ];
        let Some(object) = json.as_object() else {
            return self.unread(file);
        };
        for (key, value) in object {
            match key.as_str() {
                "hooks" | "mcpServers" | "lspServers" => {
                    self.component(file, key, value, root, true);
                }
                key if INERT.contains(&key) => {}
                // Something this doesn't know. Words can't run; a path, or
                // anything with parts, could.
                _ => match value {
                    Value::Null | Value::Bool(_) | Value::Number(_) => {}
                    Value::String(text) if !text.starts_with(['.', '/', '$', '~']) => {}
                    _ => self.unread(file),
                },
            }
        }
    }

    /// `hooks`, `mcpServers` or `lspServers`: inline, a path, or a list of
    /// either.
    fn component(&mut self, file: &'a TreeFile, key: &str, value: &Value, root: &str, lists: bool) {
        match value {
            Value::Object(object) => match key {
                // Inline hooks can be wrapped the way a hooks file is.
                "hooks" => self.events(file, object.get("hooks").unwrap_or(value)),
                "mcpServers" => {
                    self.servers(file, object.get("mcpServers").unwrap_or(value), true);
                }
                _ => self.language_servers(file, value),
            },
            Value::String(path) => {
                let found = resolve(root, path).and_then(|path| find(self.tree, &path));
                let Some(target) = found else {
                    // A folder, or a file that isn't here.
                    return self.unread(file);
                };
                match (key, json(target)) {
                    ("hooks", Some(json)) => self.hooks_file(target, &json),
                    ("mcpServers", Some(json)) => self.servers_file(target, &json),
                    (_, Some(json)) => self.language_servers(target, &json),
                    (_, None) => self.unread(target),
                }
            }
            Value::Array(parts) if lists => {
                for part in parts {
                    self.component(file, key, part, root, false);
                }
            }
            _ => self.unread(file),
        }
    }

    /// `{ "<name>": { "command": "...", "args": [...] } }`
    fn language_servers(&mut self, file: &'a TreeFile, json: &Value) {
        let Some(servers) = json.as_object() else {
            return self.unread(file);
        };
        for server in servers.values() {
            match server
                .get("command")
                .and_then(|program| with_args(program, server.get("args")))
            {
                Some(command) => self.add_hook(file, "lspServers", None, command),
                None => self.unread(file),
            }
        }
    }

    /// Claude Code's settings: hooks, and the commands some settings are.
    fn settings(&mut self, file: &'a TreeFile, json: &Value, loaded: bool) {
        let Some(object) = json.as_object() else {
            if loaded {
                self.unread(file);
            }
            return;
        };
        for (key, value) in object {
            match key.as_str() {
                "hooks" if loaded || value.is_object() => self.events(file, value),
                "mcpServers" => self.servers(file, value, loaded),
                key => {
                    let is_command = ["Helper", "Refresh", "Export", "Command"]
                        .iter()
                        .any(|end| key.ends_with(end));
                    if let Some(command) = value.get("command").and_then(Value::as_str) {
                        self.add_hook(file, key, None, command.to_owned());
                    } else if let Some(command) = value.as_str().filter(|_| is_command) {
                        self.add_hook(file, key, None, command.to_owned());
                    } else if loaded && (is_command || value.get("command").is_some()) {
                        self.unread(file);
                    }
                }
            }
        }
    }

    /// Any other JSON: Claude Desktop style configs and the like, which no
    /// Harness here loads.
    fn other(&mut self, file: &'a TreeFile, json: &Value) {
        if self.done.contains(&file.path) {
            return;
        }
        if let Some(servers) = json.get("mcpServers") {
            self.servers(file, servers, false);
        }
    }
}

/// A Skill, agent or command can declare hooks and MCP Servers in its front
/// matter. Those aren't read (#56).
fn declares_in_front_matter(file: &TreeFile) -> bool {
    static DECLARES: OnceLock<Regex> = OnceLock::new();
    let is_markdown = bytes::extension(file.name())
        .is_some_and(|ext| matches!(ext.as_str(), "md" | "mdc" | "markdown"));
    let Some(text) = file.text.as_deref().filter(|_| is_markdown) else {
        return false;
    };
    let Some(rest) = text.trim_start().strip_prefix("---") else {
        return false;
    };
    let front_matter = rest.split("\n---").next().unwrap_or(rest);
    DECLARES
        .get_or_init(|| {
            Regex::new(r#"(?im)(^|[{,])[ \t]*["']?(hooks|mcpServers)["']?[ \t]*:"#).expect("valid")
        })
        .is_match(front_matter)
}

/// OpenCode settings with nothing in them that could run something.
fn is_inert_opencode(json: &Value) -> bool {
    json.as_object().is_some_and(|object| {
        object.keys().all(|key| {
            matches!(
                key.as_str(),
                "$schema" | "theme" | "model" | "small_model" | "instructions" | "permission"
            )
        })
    })
}

/// Codex settings with nothing in them that could run something.
fn is_inert_codex(file: &TreeFile) -> bool {
    let text = file.text.as_deref().filter(|_| !file.cut);
    text.and_then(|text| text.parse::<toml::Table>().ok())
        .is_some_and(|table| {
            table.keys().all(|key| {
                matches!(
                    key.as_str(),
                    "model" | "model_reasoning_effort" | "approval_policy" | "sandbox_mode"
                )
            })
        })
}

/// A command and its arguments, when they're words.
fn with_args(program: &Value, args: Option<&Value>) -> Option<String> {
    let mut command = program.as_str()?.to_owned();
    for arg in match args {
        None | Some(Value::Null) => &[][..],
        Some(args) => args.as_array()?.as_slice(),
    } {
        command.push(' ');
        command.push_str(arg.as_str()?);
    }
    Some(command)
}

/// `path`, as a manifest writes it, from the checked folder: `None` when it
/// leaves it.
fn resolve(root: &str, path: &str) -> Option<String> {
    let path = path
        .strip_prefix("${CLAUDE_PLUGIN_ROOT}")
        .or_else(|| path.strip_prefix("${PLUGIN_ROOT}"))
        .unwrap_or(path);
    let mut parts: Vec<&str> = root.split('/').filter(|p| !p.is_empty()).collect();
    for part in path.split(['/', '\\']) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

fn find<'a>(tree: &'a Tree, path: &str) -> Option<&'a TreeFile> {
    tree.files
        .binary_search_by(|f| f.path.as_str().cmp(path))
        .ok()
        .map(|i| &tree.files[i])
}

/// A file as JSON, when it's text, all there, and not too big.
fn json(file: &TreeFile) -> Option<Value> {
    file.text
        .as_deref()
        .filter(|text| !file.cut && text.len() <= MAX_SETTINGS_BYTES)
        .and_then(|text| serde_json::from_str(text).ok())
}

/// An MCP Registry `server.json`: one MCP Server per package or remote.
fn registry_server(file: &TreeFile, json: &Value, out: &mut Vec<McpServerEntry>) {
    let list = |key: &str| {
        json.get(key)
            .and_then(Value::as_array)
            .map(Vec::as_slice)
            .unwrap_or_default()
    };
    let name = string(json, "name").unwrap_or_else(|| "unnamed".into());
    for package in list("packages") {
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
        if out.len() >= MAX_DECLARED {
            return;
        }
        out.push(McpServerEntry {
            name: identifier.clone(),
            transport,
            command: Some(command),
            url: None,
            file: file.path.clone(),
        });
    }
    for remote in list("remotes") {
        if out.len() >= MAX_DECLARED {
            return;
        }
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

fn string(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_string)
}
