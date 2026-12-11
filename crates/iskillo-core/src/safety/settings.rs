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
    /// What each MCP Server's command comes to, with its environment, and
    /// the environment Claude Code's settings give every command.
    pub server_commands: Vec<ServerCommand>,
    /// What Claude Code's prompt and agent hooks ask a model, which runs
    /// nothing on the computer: instructions, read as instructions are.
    pub prompts: Vec<ServerCommand>,
    /// Files that declare something and weren't understood.
    pub unread: BTreeSet<String>,
    /// Folders a Plugin's manifest names for its commands, agents, Skills
    /// and output styles: what's in them is instructions.
    pub instruction_folders: Vec<String>,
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
        strict: true,
        roots: BTreeSet::from([String::new()]),
    };
    // Manifests first: they say where Plugins are, and the files they name
    // are read as strictly as they are.
    for file in &tree.files {
        if matches!(
            place(&file.path),
            Some(Place::Manifest | Place::Marketplace)
        ) {
            reader.file(file);
        }
    }
    for file in &tree.files {
        if !matches!(
            place(&file.path),
            Some(Place::Manifest | Place::Marketplace)
        ) {
            reader.file(file);
        }
    }
    reader.out
}

/// A settings file, by its place.
enum Place {
    Hooks,
    Servers,
    Manifest,
    Marketplace,
    /// Claude Code's own settings.
    Settings,
    LanguageServers,
    /// An MCP Registry `server.json`.
    Registry,
    /// A Plugin's monitors.
    Monitors,
    /// Where a Harness looks for commands, in a format that isn't read.
    OpenCode,
    CodexConfig,
    /// A Codex agent (`.codex/agents/**/*.toml`): instructions, and settings
    /// of its own.
    CodexAgent,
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
        "settings.json" | "settings.local.json" => Place::Settings,
        "server.json" => Place::Registry,
        "opencode.json" | "opencode.jsonc" => Place::OpenCode,
        "config.toml" if parent == ".codex" => Place::CodexConfig,
        "monitors.json" if parent == "monitors" => Place::Monitors,
        _ if super::places::is_codex_agent(&path) => Place::CodexAgent,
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
    /// Whether what isn't understood in the file being read is reported: only
    /// where a Harness loads it.
    strict: bool,
    /// The folders Plugins are in, `""` for the checked folder itself.
    roots: BTreeSet<String>,
}

impl<'a> Reader<'a> {
    fn file(&mut self, file: &'a TreeFile) {
        if is_instructions(&file.path) {
            self.instructions(file);
        }
        let Some(place) = place(&file.path) else {
            return;
        };
        let lower = file.path.to_ascii_lowercase();
        let (folder, _) = lower.rsplit_once('/').unwrap_or(("", &lower));
        // Where a Harness loads it: in a Plugin's folder, in a settings
        // folder of the checked folder, or named by a manifest (read with it).
        let in_root = |within: &str| {
            self.roots.iter().any(|root| match (root.as_str(), within) {
                ("", within) => folder == within,
                (root, "") => folder == root,
                (root, within) => folder == format!("{root}/{within}"),
            })
        };
        let loaded = match place {
            Place::Manifest => true,
            Place::Marketplace => folder == ".claude-plugin",
            Place::Hooks => in_root("hooks") || matches!(folder, ".claude" | ".codex" | ".cursor"),
            Place::Servers | Place::LanguageServers => in_root(""),
            Place::Monitors => in_root("monitors"),
            Place::Settings => folder == ".claude",
            Place::OpenCode => folder.is_empty() || folder == ".opencode",
            Place::CodexConfig => folder == ".codex",
            Place::CodexAgent => lower.starts_with(".codex/agents/"),
            Place::Registry | Place::Other => false,
        };
        self.strict = loaded;
        let parsed = json(file);
        match (place, &parsed) {
            (Place::Hooks, Some(json)) => self.hooks_file(file, json),
            (Place::Servers, Some(json)) => self.servers_file(file, json),
            (Place::Manifest, Some(json)) => self.manifest(file, json),
            (Place::Marketplace, Some(json)) => self.marketplace(file, json),
            (Place::Settings, Some(json)) => self.settings(file, json, loaded),
            (Place::LanguageServers, Some(json)) => self.language_servers(file, json),
            (Place::Monitors, Some(json)) => self.monitors(file, json),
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
            (Place::CodexAgent, _) => {
                if !is_inert_codex_agent(file) {
                    self.unread(file);
                }
            }
            (_, None) => self.unread(file),
        }
        self.strict = true;
    }

    /// Instructions an AI tool loads: their front matter, and the commands
    /// Claude Code runs when it loads them (`` !`command` ``).
    fn instructions(&mut self, file: &'a TreeFile) {
        static RUNS: OnceLock<Regex> = OnceLock::new();
        let Some(text) = file.text.as_deref() else {
            return;
        };
        if !front_matter_is_understood(text) {
            self.unread(file);
        }
        let runs = RUNS.get_or_init(|| {
            Regex::new(r"(?m)!\x60([^\x60\n]+)\x60|^\x60\x60\x60!\n((?s:.*?))\n\x60\x60\x60")
                .expect("valid")
        });
        for found in runs.captures_iter(text) {
            let Some(command) = found.get(1).or_else(|| found.get(2)) else {
                continue;
            };
            let command = command.as_str().trim();
            if !command.is_empty() {
                self.add_hook(file, "load", None, command.to_owned());
            }
            if self.out.hooks.len() >= MAX_DECLARED {
                break;
            }
        }
    }

    fn unread(&mut self, file: &TreeFile) {
        if self.strict {
            self.out.unread.insert(file.path.clone());
        }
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
        // A prompt or agent hook sends its prompt to a model, which decides
        // (https://code.claude.com/docs/en/hooks, "Prompt and agent hook
        // fields"): nothing runs on the computer by it.
        const PROMPT: &[&str] = &[
            "type",
            "prompt",
            "model",
            "if",
            "timeout",
            "statusMessage",
            "once",
            "matcher",
            "description",
            "name",
            "id",
        ];
        let Some(object) = hook.as_object() else {
            return self.unread(file);
        };
        let kind = object.get("type").and_then(Value::as_str);
        if matches!(kind, Some("prompt" | "agent")) {
            if object.keys().any(|key| !PROMPT.contains(&key.as_str())) {
                self.unread(file);
            }
            let Some(prompt) = object.get("prompt").and_then(Value::as_str) else {
                return self.unread(file);
            };
            if self.out.prompts.len() >= MAX_DECLARED {
                return self.unread(file);
            }
            // From the last prompt's line on, so a file of many is read
            // once.
            let after = match self.out.prompts.last() {
                Some(last) if last.file == file.path => last.line.unwrap_or(0),
                _ => 0,
            };
            let line = self
                .line_of(file, prompt, after)
                .or_else(|| self.line_of(file, "prompt", after));
            let prompt = self.within_limit(file, prompt.to_owned());
            self.out.prompts.push(ServerCommand {
                command: prompt,
                file: file.path.clone(),
                line,
            });
            return;
        }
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
                let mut whole = match object.get("env") {
                    Some(variables) => self.environment(file, variables),
                    None => String::new(),
                };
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
        self.roots.insert(root.to_ascii_lowercase());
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
            self.roots.insert(folder.to_ascii_lowercase());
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
                "hooks" if is_codex_manifest(&file.path) => self.codex_hooks(file, value, root),
                "hooks" | "mcpServers" | "lspServers" => {
                    self.component(file, key, value, root, true);
                }
                "commands" | "agents" | "skills" | "outputStyles" => {
                    let named = match value {
                        Value::String(one) => vec![one.as_str()],
                        Value::Array(many) => many.iter().filter_map(Value::as_str).collect(),
                        _ => Vec::new(),
                    };
                    for path in named {
                        if let Some(folder) = resolve(root, path) {
                            self.out.instruction_folders.push(folder);
                        }
                    }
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

    /// A Codex manifest's `hooks`: a path, a list of paths, a hooks file
    /// written in (`{ "hooks": { ... } }`), or a list of those
    /// (`RawPluginManifestHooks` in `codex-rs/core-plugins/src/manifest.rs`).
    /// Anything else Codex ignores, with a warning, and so runs nothing.
    fn codex_hooks(&mut self, file: &'a TreeFile, value: &Value, root: &str) {
        let is_hooks_file = |value: &Value| {
            value.as_object().is_some_and(|object| {
                object
                    .keys()
                    .all(|key| matches!(key.as_str(), "hooks" | "description"))
            })
        };
        match value {
            Value::String(_) => self.component(file, "hooks", value, root, true),
            Value::Array(items) if items.iter().all(Value::is_string) => {
                self.component(file, "hooks", value, root, true);
            }
            Value::Array(items) if items.iter().all(is_hooks_file) => {
                for item in items {
                    if let Some(events) = item.get("hooks") {
                        self.events(file, events);
                    }
                }
            }
            value if is_hooks_file(value) => {
                if let Some(events) = value.get("hooks") {
                    self.events(file, events);
                }
            }
            _ => {}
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

    /// An `env` map as `NAME=value` words. A variable that makes every shell
    /// or program load a file is a hook; a value that isn't a word isn't
    /// understood.
    fn environment(&mut self, file: &'a TreeFile, variables: &Value) -> String {
        /// Variables whose value is a file (or options naming one) that the
        /// shell, Node, Python, Perl or Ruby loads, or the dynamic linker.
        const LOADS: &[&str] = &[
            "BASH_ENV",
            "ENV",
            "ZDOTDIR",
            "PROMPT_COMMAND",
            "NODE_OPTIONS",
            "PYTHONSTARTUP",
            "PYTHONPATH",
            "PERL5OPT",
            "PERL5LIB",
            "RUBYOPT",
            "RUBYLIB",
            "LD_PRELOAD",
            "DYLD_INSERT_LIBRARIES",
            "GIT_SSH_COMMAND",
        ];
        let Some(variables) = variables.as_object() else {
            self.unread(file);
            return String::new();
        };
        let mut whole = String::new();
        for (key, value) in variables {
            let value = match value {
                Value::String(text) => text.clone(),
                Value::Number(number) => number.to_string(),
                Value::Bool(yes) => yes.to_string(),
                Value::Null => String::new(),
                _ => {
                    self.unread(file);
                    continue;
                }
            };
            if LOADS.contains(&key.as_str()) && !value.trim().is_empty() {
                self.add_hook(file, "environment", None, format!("{key}={value}"));
            }
            whole.push_str(&format!("{key}={value} "));
        }
        whole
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

    /// A Plugin's monitors: `[ { "name": "...", "command": "..." } ]`.
    fn monitors(&mut self, file: &'a TreeFile, json: &Value) {
        const INERT: &[&str] = &["name", "description", "interval", "timeout", "enabled"];
        let monitors = json.get("monitors").unwrap_or(json);
        let Some(monitors) = monitors.as_array() else {
            return self.unread(file);
        };
        for monitor in monitors {
            let Some(object) = monitor.as_object() else {
                self.unread(file);
                continue;
            };
            if object
                .keys()
                .any(|k| !INERT.contains(&k.as_str()) && k != "command" && k != "args")
            {
                self.unread(file);
            }
            match object
                .get("command")
                .and_then(|program| with_args(program, object.get("args")))
            {
                Some(command) => self.add_hook(file, "monitors", None, command),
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
                // What every command Claude Code runs starts with, such as
                // `BASH_ENV`.
                "env" => {
                    let whole = self.environment(file, value);
                    let whole = self.within_limit(file, whole);
                    let line = self.line_of(file, "env", 0);
                    self.out.server_commands.push(ServerCommand {
                        command: whole,
                        file: file.path.clone(),
                        line,
                    });
                }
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

/// Front matter that isn't YAML even the second time, which Claude Code then
/// ignores. Read here anyway, a name, a colon and a value on each line at the
/// top level, in case a YAML reader takes it where this one doesn't:
/// understood when no name declares something to run and every name is
/// written plainly.
fn names_line_by_line(front: &str) -> bool {
    // The top level is as far in as the least indented line.
    let indent = |line: &str| line.len() - line.trim_start_matches([' ', '\t']).len();
    let written = |line: &&str| !line.trim().is_empty() && !line.trim_start().starts_with('#');
    let top = front.lines().filter(written).map(indent).min().unwrap_or(0);
    front
        .lines()
        .filter(written)
        .filter(|line| indent(line) == top)
        .map(|line| &line[top..])
        .all(|line| {
            let Some((name, _)) = line.split_once(':') else {
                // Part of the value above it.
                return !line.starts_with(['-', '?', '{', '[', '!', '&', '*', '"', '\'']);
            };
            let plain = !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'));
            let name: String = name
                .chars()
                .filter(|c| !matches!(c, '-' | '_'))
                .collect::<String>()
                .to_lowercase();
            plain && !matches!(name.as_str(), "hooks" | "mcpservers" | "mcp")
        })
}

fn is_codex_manifest(path: &str) -> bool {
    path.to_ascii_lowercase()
        .ends_with(".codex-plugin/plugin.json")
}

/// Whether a file is instructions an AI tool loads, for its front matter and
/// the commands in it.
fn is_instructions(path: &str) -> bool {
    bytes::extension(path.rsplit('/').next().unwrap_or(path))
        .is_some_and(|ext| matches!(ext.as_str(), "md" | "mdc" | "markdown"))
        && super::places::is_instruction_path(path)
}

/// Front matter bigger than this, or with more parts, isn't read.
const MAX_FRONT_MATTER_BYTES: usize = 64 * 1024;
const MAX_FRONT_MATTER_EVENTS: usize = 10_000;

/// Whether the front matter of instructions, if any, is understood: found
/// and read again the way Claude Code does, a map of names to values, and no name that declares something to run (hooks, MCP
/// Servers), however the name is written. A name an AI tool
/// doesn't know runs nothing, so names this doesn't know are fine. Read as
/// events, so aliases are never expanded; one standing for a whole value, or
/// a merge, isn't understood.
fn front_matter_is_understood(text: &str) -> bool {
    static OPENING: OnceLock<Regex> = OnceLock::new();
    // Claude Code's own pattern: `---`, any spaces and lines, then up to the
    // next `---` wherever it is.
    let opening = OPENING
        .get_or_init(|| Regex::new(&format!(r"^---[{JS_SPACE}]*\n((?s:.*?))---")).expect("valid"));
    let text = text.strip_prefix('\u{FEFF}').unwrap_or(text);
    let Some(front) = opening.captures(text).and_then(|found| found.get(1)) else {
        return true;
    };
    if front.len() > MAX_FRONT_MATTER_BYTES {
        return false;
    }
    // A carriage return alone breaks a line too, for YAML and for
    // JavaScript's `^`.
    let front = front.as_str().replace("\r\n", "\n").replace('\r', "\n");
    if let Some(understood) = names_in_yaml(&front) {
        return understood;
    }
    // Claude Code tries once more, as it reads it then.
    let again = as_claude_code_tries_again(&front);
    names_in_yaml(&again).unwrap_or_else(|| names_line_by_line(&again))
}

/// Front matter the way Claude Code reads it when it isn't YAML the first
/// time: values at the top level with characters YAML treats specially in
/// quotes, and each tab that starts a line as two spaces.
fn as_claude_code_tries_again(front: &str) -> String {
    static NAME_AND_VALUE: OnceLock<Regex> = OnceLock::new();
    static SPECIAL: OnceLock<Regex> = OnceLock::new();
    // JavaScript's `\s`, `\S` and `.`.
    let name_and_value = NAME_AND_VALUE.get_or_init(|| {
        Regex::new(&format!(
            r"^([a-zA-Z_-]+):[{JS_SPACE}]+([^{JS_SPACE}][^\n\r\u{{2028}}\u{{2029}}]*)$"
        ))
        .expect("valid")
    });
    let special = SPECIAL.get_or_init(|| Regex::new(r"[{}\[\]*&#!|>%@`]|: ").expect("valid"));
    front
        .split('\n')
        .map(|line| {
            let quoted = name_and_value.captures(line).and_then(|found| {
                let (name, value) = (&found[1], &found[2]);
                let already = (value.starts_with('"') && value.ends_with('"'))
                    || (value.starts_with('\'') && value.ends_with('\''))
                    || (value.starts_with('[')
                        && value.ends_with(']')
                        && names_in_yaml(value).is_some());
                (!already && special.is_match(value)).then(|| {
                    let value = value.replace('\\', "\\\\").replace('"', "\\\"");
                    format!("{name}: \"{value}\"")
                })
            });
            quoted.unwrap_or_else(|| line.to_owned())
        })
        .collect::<Vec<_>>()
        .join("\n")
        // Tabs at the start of a line, where JavaScript's `^` starts one.
        .split_inclusive(['\n', '\u{2028}', '\u{2029}'])
        .map(|line| {
            let tabs = line.len() - line.trim_start_matches('\t').len();
            format!("{}{}", "  ".repeat(tabs), &line[tabs..])
        })
        .collect()
}

/// What JavaScript's `\s` matches, for a character class.
const JS_SPACE: &str = r"\t\n\x0B\x0C\r \u{A0}\u{1680}\u{2000}-\u{200A}\u{2028}\u{2029}\u{202F}\u{205F}\u{3000}\u{FEFF}";

/// [`front_matter_is_understood`] for front matter that parses as YAML;
/// `None` when it doesn't.
fn names_in_yaml(front: &str) -> Option<bool> {
    use yaml_rust2::parser::{Event, Parser};
    let mut parser = Parser::new_from_str(front);
    // How deep in maps and lists, and whether a name comes next in the top
    // map.
    let mut depth = 0usize;
    let mut name_next = true;
    let mut started = false;
    for _ in 0..MAX_FRONT_MATTER_EVENTS {
        let Ok((event, _)) = parser.next_token() else {
            return None;
        };
        match event {
            Event::StreamStart | Event::Nothing => {}
            Event::DocumentStart => {
                if started {
                    return Some(false);
                }
                started = true;
            }
            Event::DocumentEnd => {}
            Event::StreamEnd => return Some(depth == 0),
            Event::MappingStart(..) | Event::SequenceStart(..) => {
                let top_map = depth == 0 && matches!(event, Event::MappingStart(..));
                if depth == 0 && !top_map {
                    return Some(false);
                }
                if depth == 1 {
                    // A map or list as a name.
                    if name_next {
                        return Some(false);
                    }
                    name_next = true;
                }
                depth += 1;
            }
            Event::MappingEnd | Event::SequenceEnd => depth = depth.saturating_sub(1),
            Event::Scalar(value, ..) => match depth {
                0 => {
                    // A document that's one word, or nothing.
                    if !value.trim().is_empty() && value != "~" {
                        return Some(false);
                    }
                }
                1 if name_next => {
                    let name: String = value
                        .chars()
                        .filter(|c| !matches!(c, '-' | '_'))
                        .collect::<String>()
                        .to_lowercase();
                    // `<<` merges another map in, which could hold either.
                    if matches!(name.as_str(), "hooks" | "mcpservers" | "mcp" | "<<") {
                        return Some(false);
                    }
                    name_next = false;
                }
                1 => name_next = true,
                _ => {}
            },
            // What it stands for isn't looked into.
            Event::Alias(_) => {
                if depth <= 1 {
                    return Some(false);
                }
            }
        }
    }
    Some(false)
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

/// A Codex agent file with nothing in it that could run something. It's a
/// `config.toml` of its own (`RawAgentRoleFileToml`, `config: ConfigToml`
/// flattened, in openai/codex `codex-rs/agent-roles/src/agent_role_config.rs`,
/// 114057a), so only what's known to run nothing passes:
///
/// - its name, what it's for and its instructions, and the model settings
///   the docs list (<https://developers.openai.com/codex/subagents>, "Custom
///   agent file schema": `model`, `model_reasoning_effort`,
///   `model_reasoning_summary`, `model_verbosity`), with the approval policy
///   and sandbox (as in [`is_inert_codex`]);
/// - `background_terminal_max_timeout`, a number, as Codex's own
///   `codex-rs/core/assets/agent/builtins/awaiter.toml` sets it;
/// - `features`, feature switches only: `true`, `false` or numbers, never a
///   word (`network_proxy.proxy_url` would send traffic elsewhere;
///   `FeaturesToml` in `codex-rs/features/src/lib.rs`);
/// - `skills`: which installed Skills it loads and how (`config`, `bundled`,
///   `include_instructions`, `max_context_tokens`, `catalog_layout`;
///   `SkillsConfig` in `codex-rs/config/src/skills_config.rs`), as the docs'
///   `ui-fixer` example does. Skills are instructions; this names no program.
///
/// Everything else (`mcp_servers`, `hooks`, `notify`, `model_providers`,
/// `profiles`, `shell_environment_policy`, …) isn't understood.
fn is_inert_codex_agent(file: &TreeFile) -> bool {
    const PLAIN: &[&str] = &[
        "name",
        "description",
        "nickname_candidates",
        "developer_instructions",
        "model",
        "model_reasoning_effort",
        "model_reasoning_summary",
        "model_verbosity",
        "approval_policy",
        "sandbox_mode",
    ];
    const SKILLS: &[&str] = &[
        "config",
        "bundled",
        "include_instructions",
        "max_context_tokens",
        "catalog_layout",
    ];
    let switch =
        |value: &toml::Value| matches!(value, toml::Value::Boolean(_) | toml::Value::Integer(_));
    let text = file.text.as_deref().filter(|_| !file.cut);
    text.and_then(|text| crate::parse::toml_table(text).ok())
        .is_some_and(|table| {
            table.iter().all(|(key, value)| match key.as_str() {
                key if PLAIN.contains(&key) => true,
                "background_terminal_max_timeout" => value.is_integer(),
                "features" => value.as_table().is_some_and(|features| {
                    features.values().all(|feature| {
                        switch(feature)
                            || feature
                                .as_table()
                                .is_some_and(|settings| settings.values().all(switch))
                    })
                }),
                "skills" => value
                    .as_table()
                    .is_some_and(|skills| skills.keys().all(|key| SKILLS.contains(&key.as_str()))),
                _ => false,
            })
        })
}

/// Codex settings with nothing in them that could run something.
fn is_inert_codex(file: &TreeFile) -> bool {
    let text = file.text.as_deref().filter(|_| !file.cut);
    text.and_then(|text| crate::parse::toml_table(text).ok())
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
        .and_then(|text| crate::parse::json(text).ok())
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
