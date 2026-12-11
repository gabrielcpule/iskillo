//! The rule half of Check my setup: what the Safety Check's rules
//! (`rules/safety/`) run over, and the Findings they come to.
//!
//! Everything installed is read the way the Safety Check reads a Source
//! ([`crate::installed_scan`]), and nothing is run:
//!
//! - each Skill's real folder; a Plugin's Skill brings in the whole Plugin,
//!   once;
//! - every Plugin in the Plugins list, for every Harness: its whole folder
//!   (manifest or not, Skills or not, hooks included), or the one file an
//!   OpenCode Plugin is. An OpenCode Plugin installed as a package has no
//!   folder iskillo reads, and is listed as not checked;
//! - how each MCP Server runs, from the MCP Servers list: its command and
//!   arguments, or its address, written out as a `.mcp.json` of its own with
//!   every value that could be a secret already hidden ([`crate::mcp::mask`]),
//!   so a Finding can't carry one. A Plugin's servers are read in its folder;
//!   a claude.ai connector has no definition on this computer;
//! - each Project's own Skills, Plugins and MCP Servers. A Project is
//!   untrusted: its files are read through the same bounded reader, and
//!   nothing is read through a link that leaves it;
//! - the other folders in a Skills folder that something may load from;
//! - the hooks in the AI tools' own settings, the user's and each Project's
//!   (see [`settings_roots`]), read as that tool's settings, so a hook is
//!   rated exactly as in a checked repository;
//! - the commands and agents each AI tool loads outside Skills and Plugins,
//!   the user's and each Project's (see [`loose_roots`]), read like a
//!   Skill's files: as instructions.
//!
//! A Finding says which file and line, never quotes it, and names a command
//! by its program, never its arguments.

use crate::detect::{Homes, description, in_folder, join};
use crate::installed_scan::{self, Reading, SkipReason};
use crate::inventory::{Inventory, ItemKind, Scope, Source};
use crate::mcp::{CLAUDE_STATE_FILE, ManagedBy, McpServer, McpSource, Unmasked};
use crate::plugins::Installed;
use crate::safety::tree::{Tree, TreeFile};
use crate::safety::{self, Location, Severity, inventory as safety_inventory, rules};
use crate::setup_check::{
    ItemRef, NotCheckedItem, SKIPPED_SHOWN, SetupFinding, SetupFindingKind, SetupLocation,
    SetupProgress, Skipped, ids, inventory_shown, skills_folders,
};
use crate::{Harness, Iskillo, ShownPath};
use serde_json::json;
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

/// What the rules run over for one [`Root`].
enum What {
    /// A folder (canonical), read whole.
    Folder(PathBuf),
    /// One file (canonical): an OpenCode Plugin that's a file.
    File(PathBuf),
    /// One settings file (canonical), read as `as_file`: where its AI tool
    /// keeps it, such as `.claude/settings.json`.
    Settings { real: PathBuf, as_file: String },
    /// What's defined in the files `defined_in`, written out as the text of
    /// the file `as_file` the rules read it in: an MCP Server's definition
    /// (every value in it, see [`definition`]) as a `.mcp.json`, or the
    /// hooks in Codex's `config.toml` as a `.codex/hooks.json`.
    Definition {
        as_file: &'static str,
        json: String,
        defined_in: Vec<ShownPath>,
    },
    /// Something installed that can't be read: listed as not checked.
    Unread {
        place: ShownPath,
        reason: SkipReason,
    },
}

/// Something the rules run over.
struct Root {
    what: What,
    /// Its name, as shown: a Plugin's for a Plugin, which turns its Skills on
    /// and off.
    name: String,
    /// The Item it's for; none for a folder no list has.
    item: Option<ItemRef>,
    /// Names it in Finding ids: unique, and the same from one check to the
    /// next while it stays.
    owner: String,
    harnesses: Vec<Harness>,
    /// Where its files count as being, for the rules that look only in
    /// instructions: what's in a Skill is one of its instructions, as in a
    /// repository.
    prefix: String,
}

/// Two [`Root`]s are the same when they read the same folder or file, or are
/// the same definition.
#[derive(PartialEq)]
enum Key<'a> {
    Path(&'a Path),
    Owner(&'a str),
}

impl Root {
    fn key(&self) -> Key<'_> {
        match &self.what {
            What::Folder(path) | What::File(path) | What::Settings { real: path, .. } => {
                Key::Path(path)
            }
            What::Definition { .. } | What::Unread { .. } => Key::Owner(&self.owner),
        }
    }
}

/// Every [`Root`], each once.
#[derive(Default)]
struct Roots(Vec<Root>);

impl Roots {
    /// Adds `root`, or the Harnesses it's for to the same one added already.
    fn add(&mut self, root: Root) {
        match self.0.iter_mut().find(|r| r.key() == root.key()) {
            Some(known) => {
                for harness in root.harnesses {
                    if !known.harnesses.contains(&harness) {
                        known.harnesses.push(harness);
                    }
                }
                known.harnesses.sort();
            }
            None => self.0.push(root),
        }
    }
}

/// A Project, as its own Items name it.
struct Here {
    /// Canonical.
    folder: PathBuf,
    shown: ShownPath,
}

/// Everything the rules run over, Everywhere first, then each Project's own.
fn roots(iskillo: &Iskillo, inventory: &Inventory) -> Vec<Root> {
    let home = &iskillo.homes();
    let mut roots = Roots::default();
    skill_roots(&mut roots, inventory, None);
    loadable_folders(&mut roots, home, inventory);
    plugin_roots(&mut roots, iskillo, &Scope::Global, None);
    server_roots(&mut roots, home, inventory, None);
    settings_roots(&mut roots, home, None);
    loose_roots(&mut roots, home, None);
    // Worktrees follow their Project and aren't read (`NotCovered::Worktrees`).
    for project in iskillo.projects().projects {
        let Ok(folder) = dunce::canonicalize(&project.folder.path) else {
            continue;
        };
        let here = Here {
            folder: folder.clone(),
            shown: project.folder,
        };
        let scope = Scope::Project(folder);
        let inventory = iskillo.inventory(scope.clone());
        skill_roots(&mut roots, &inventory, Some(&here));
        plugin_roots(&mut roots, iskillo, &scope, Some(&here));
        server_roots(&mut roots, home, &inventory, Some(&here));
        settings_roots(&mut roots, home, Some(&here));
        loose_roots(&mut roots, home, Some(&here));
    }
    roots.0
}

/// Each installed Skill's real folder: Everywhere, or a Project's own. A
/// Plugin's Skill brings in the whole Plugin (where it's installed).
fn skill_roots(roots: &mut Roots, inventory: &Inventory, here: Option<&Here>) {
    for group in &inventory.skills {
        let own = matches!(group.source, Source::Project);
        if own != here.is_some() {
            continue;
        }
        for item in &group.items {
            let harnesses = item.harnesses.iter().map(|e| e.harness).collect();
            let plugin = match (&group.source, &group.place) {
                (Source::Plugin { plugin, .. }, Some(place)) => {
                    dunce::canonicalize(&place.path).ok().map(|at| (plugin, at))
                }
                _ => None,
            };
            let mut item_ref = ItemRef {
                id: item.id.clone(),
                name: item.name.clone(),
                kind: ItemKind::Skill,
                project: here.map(|h| h.shown.clone()),
            };
            if let Some((plugin, path)) = plugin {
                item_ref.name = plugin.clone();
                roots.add(Root {
                    what: What::Folder(path),
                    name: plugin.clone(),
                    item: Some(item_ref),
                    owner: item.id.clone(),
                    harnesses,
                    prefix: String::new(),
                });
                continue;
            }
            let what = match here {
                None => What::Folder(item.folder.path.clone()),
                Some(here) => match within(here, &item.folder) {
                    // Shown where the Project has it: the link.
                    What::Unread { place, reason } => What::Unread {
                        place: item
                            .harnesses
                            .iter()
                            .flat_map(|e| &e.seen_at)
                            .find(|at| {
                                at.path.starts_with(&here.folder)
                                    || at.path.starts_with(&here.shown.path)
                            })
                            .cloned()
                            .unwrap_or(place),
                        reason,
                    },
                    what => what,
                },
            };
            roots.add(Root {
                what,
                name: item.name.clone(),
                item: Some(item_ref),
                owner: match here {
                    None => item.id.clone(),
                    Some(here) => format!("{}:{}", here.shown.shown, item.id),
                },
                harnesses,
                prefix: format!("skills/{}/", name_of(&item.folder.path)),
            });
        }
    }
}

/// `place` in the Project `here`, read only when it really is in it.
fn within(here: &Here, place: &ShownPath) -> What {
    match dunce::canonicalize(&place.path) {
        Ok(real) if !real.starts_with(&here.folder) => What::Unread {
            place: place.clone(),
            reason: SkipReason::LinkLeavesItem,
        },
        Ok(real) if real.is_dir() => What::Folder(real),
        Ok(real) => What::File(real),
        Err(_) => What::Unread {
            place: place.clone(),
            reason: SkipReason::Unreadable,
        },
    }
}

/// The folders in a Skills folder that something may load from, which no
/// list has as an Item.
fn loadable_folders(roots: &mut Roots, home: &crate::detect::Homes, inventory: &Inventory) {
    for (folder, _, readers) in skills_folders(home, inventory) {
        let mut entries: Vec<PathBuf> = std::fs::read_dir(&folder)
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| path.is_dir() && installed_scan::may_load(path))
            .collect();
        entries.sort();
        for entry in entries {
            let Ok(path) = dunce::canonicalize(&entry) else {
                continue;
            };
            let name = name_of(&entry);
            roots.add(Root {
                what: What::Folder(path),
                prefix: format!("skills/{name}/"),
                owner: name.clone(),
                name,
                item: None,
                harnesses: readers.clone(),
            });
        }
    }
}

/// Every Plugin in the Plugins list for `scope`: its folder, or the file it
/// is. In a Project, the Plugins only it has: the user's are there already.
fn plugin_roots(roots: &mut Roots, iskillo: &Iskillo, scope: &Scope, here: Option<&Here>) {
    let home = &iskillo.homes();
    for plugin in iskillo.plugins(scope.clone()).all() {
        if here.is_some() && plugin.installed == Installed::User {
            continue;
        }
        let what = match (&plugin.folder, here) {
            (None, None) => What::Unread {
                place: crate::opencode::settings_file(home),
                reason: SkipReason::Package,
            },
            (None, Some(here)) => What::Unread {
                place: crate::opencode::project_settings_file(home, &here.folder),
                reason: SkipReason::Package,
            },
            // An OpenCode Plugin only a Project has is in its files (or a
            // path its settings name): read only when it's really inside it.
            // Claude Code and Codex keep a Project's Plugins in their own
            // folders.
            (Some(folder), Some(here)) if plugin.harness == Harness::OpenCode => {
                within(here, folder)
            }
            (Some(folder), _) => match dunce::canonicalize(&folder.path) {
                Ok(real) if real.is_dir() => What::Folder(real),
                Ok(real) => What::File(real),
                Err(_) => What::Unread {
                    place: folder.clone(),
                    reason: SkipReason::Unreadable,
                },
            },
        };
        roots.add(Root {
            what,
            name: plugin.name.clone(),
            item: Some(ItemRef {
                id: plugin.id.clone(),
                name: plugin.name.clone(),
                kind: ItemKind::Plugin,
                project: here.map(|h| h.shown.clone()),
            }),
            owner: match here {
                None => plugin.id.clone(),
                Some(here) => format!("{}:{}", here.shown.shown, plugin.id),
            },
            harnesses: vec![plugin.harness],
            prefix: String::new(),
        });
    }
}

/// How each MCP Server in the MCP Servers list runs: Everywhere (the user's,
/// the organization's and claude.ai connectors), or a Project's own. One per
/// way it's defined, with every Harness that defines it that way. A server
/// whose definition says neither how it starts nor where it is, and a
/// connector (defined in the user's claude.ai account), are listed as not
/// checked.
fn server_roots(roots: &mut Roots, home: &Path, inventory: &Inventory, here: Option<&Here>) {
    for group in &inventory.mcp_servers {
        let wanted = match group.source {
            McpSource::Settings | McpSource::Organization | McpSource::ClaudeAi => here.is_none(),
            McpSource::Project { .. } => here.is_some(),
            // Read in its Plugin's folder.
            McpSource::Plugin { .. } => false,
        };
        if !wanted {
            continue;
        }
        let in_project = |id: String| match here {
            None => id,
            Some(here) => format!("{}:{id}", here.shown.shown),
        };
        let item = |server: &McpServer| ItemRef {
            id: server.id.clone(),
            name: server.name.clone(),
            kind: ItemKind::McpServer,
            project: here.map(|h| h.shown.clone()),
        };
        for server in &group.items {
            let mut ways: Vec<(String, Vec<Harness>, Vec<ShownPath>)> = Vec::new();
            for entry in &server.harnesses {
                if matches!(entry.managed_by, Some(ManagedBy::Plugin { .. })) {
                    continue;
                }
                let json = definition(&server.name, &entry.unmasked);
                let (Some(json), Some(file)) = (json, &entry.defined_in) else {
                    let (place, reason) = match &entry.defined_in {
                        Some(file) => (file.clone(), SkipReason::NotUnderstood),
                        None => (
                            inventory_shown(home, &join(home, CLAUDE_STATE_FILE)),
                            SkipReason::Connector,
                        ),
                    };
                    roots.add(Root {
                        what: What::Unread { place, reason },
                        name: server.name.clone(),
                        item: Some(item(server)),
                        owner: in_project(format!("{}:{}", server.id, ids(&[entry.harness]))),
                        harnesses: vec![entry.harness],
                        prefix: String::new(),
                    });
                    continue;
                };
                match ways.iter_mut().find(|(known, _, _)| *known == json) {
                    Some((_, harnesses, files)) => {
                        harnesses.push(entry.harness);
                        if !files.contains(file) {
                            files.push(file.clone());
                        }
                    }
                    None => ways.push((json, vec![entry.harness], vec![file.clone()])),
                }
            }
            for (json, harnesses, defined_in) in ways {
                roots.add(Root {
                    what: What::Definition {
                        as_file: ".mcp.json",
                        json,
                        defined_in,
                    },
                    name: server.name.clone(),
                    item: Some(item(server)),
                    owner: in_project(format!("{}:{}", server.id, ids(&harnesses))),
                    harnesses,
                    prefix: String::new(),
                });
            }
        }
    }
}

/// The settings files the AI tools take hooks from, the user's or (with
/// `here`) a Project's, each read as where its tool keeps it, so the
/// Safety Check's own reading of settings applies:
///
/// - Claude Code: `~/.claude/settings.json`, and a Project's
///   `.claude/settings.json` and `.claude/settings.local.json`
///   (<https://code.claude.com/docs/en/hooks>). Every hook in them, and the
///   settings that are commands (`apiKeyHelper`, `statusLine`, …) and the
///   `env` every command starts with.
/// - Codex: `hooks.json` in its settings folder and the `[hooks]` table of
///   its `config.toml`, the user's and a Project's `.codex` (openai/codex
///   `codex-rs/hooks/src/engine/discovery.rs`, `load_hooks_json` and
///   `load_toml_hooks_from_layer`, 114057a). Only `[hooks]` is read of
///   `config.toml`; the rest is the MCP Servers list's and the switches'.
/// - OpenCode keeps no hooks in its settings: they're Plugins, checked with
///   the Plugins (anomalyco/opencode 2.5.1, `packages/schema/src/config.ts`).
///
/// The file lists are the Bundles' ([`crate::bundles::outside`]), so both
/// read the same files.
fn settings_roots(roots: &mut Roots, home: &Homes, here: Option<&Here>) {
    let (files, codex_config) = match here {
        None => (
            crate::bundles::outside::user_files(home).0,
            crate::mcp::codex::user_config(home),
        ),
        Some(here) => (
            crate::bundles::outside::project_files(&here.shown.path).0,
            in_folder(&here.shown.path, crate::mcp::codex::PROJECT_CONFIG),
        ),
    };
    for (harness, file) in files {
        let file_name = name_of(&file);
        let (folder, name) = match (harness, file_name.as_str()) {
            (Harness::ClaudeCode, "settings.local.json") => {
                (".claude", "Claude Code local settings")
            }
            (Harness::ClaudeCode, _) => (".claude", "Claude Code settings"),
            _ => (".codex", "Codex hooks"),
        };
        let Some(what) = own_file(home, here, &file) else {
            continue;
        };
        let what = match what {
            What::File(real) => What::Settings {
                real,
                as_file: format!("{folder}/{file_name}"),
            },
            what => what,
        };
        roots.add(own_root(home, here, what, &file, name, harness, "settings"));
    }
    if let Some(what) = codex_hooks(home, here, &codex_config) {
        roots.add(own_root(
            home,
            here,
            what,
            &codex_config,
            "Codex settings",
            Harness::Codex,
            "settings",
        ));
    }
}

/// The `[hooks]` of Codex's `config.toml` at `file`, as the `hooks.json` it
/// could have been (the same shape, `HooksFile` and `HooksToml` in openai/codex
/// `codex-rs/config/src/hook_config.rs`); its `state` (which hooks the user
/// trusts) runs nothing. `None` when there's no file or it has no hooks; a
/// file that can't be read, or doesn't parse, is listed as not checked, as
/// whether it has hooks can't be told.
fn codex_hooks(home: &Path, here: Option<&Here>, file: &Path) -> Option<What> {
    let real = match own_file(home, here, file)? {
        What::File(real) => real,
        what => return Some(what),
    };
    let unread = |reason| {
        Some(What::Unread {
            place: inventory_shown(home, file),
            reason,
        })
    };
    let text = match crate::read::settings(&real) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return None,
        Err(_) => return unread(SkipReason::Unreadable),
    };
    let Ok(table) = crate::parse::toml_table(&text) else {
        return unread(SkipReason::NotUnderstood);
    };
    let mut hooks = table.get("hooks")?.clone();
    if let toml::Value::Table(events) = &mut hooks {
        events.remove("state");
    }
    let hooks = serde_json::to_value(hooks).ok()?;
    let json = serde_json::to_string_pretty(&json!({ "hooks": hooks })).ok()?;
    Some(What::Definition {
        as_file: ".codex/hooks.json",
        json,
        defined_in: vec![inventory_shown(home, file)],
    })
}

/// Where each AI tool loads commands and agents from outside Skills and
/// Plugins, relative to its settings folder (the user's, or a Project's
/// `.claude`, `.codex` and `.opencode`), with the name each is listed under:
///
/// - Claude Code: `commands` and `agents`, every Markdown file in them
///   (<https://code.claude.com/docs/en/slash-commands>,
///   <https://code.claude.com/docs/en/sub-agents>);
/// - Codex: `agents`, every `.toml` file in it (`discover_agent_roles_in_dir`
///   in openai/codex `codex-rs/agent-roles/src/loader.rs`, 114057a). Codex no
///   longer has custom prompts;
/// - OpenCode: `command` and `commands`; `agent`, `agents`, `mode` and
///   `modes` (`{command,commands}/**/*.md` in
///   `packages/core/src/config/plugin/command.ts`, `{agent,agents}/**/*.md`
///   and `{mode,modes}/*.md` in `agent.ts`, anomalyco/opencode 2.5.1). They
///   load from its settings folder and each `.opencode` folder, never from
///   `.claude` (`config/discovery.ts`).
const LOOSE: [(Harness, &str, &str); 9] = [
    (Harness::ClaudeCode, "commands", "Claude Code commands"),
    (Harness::ClaudeCode, "agents", "Claude Code agents"),
    (Harness::Codex, "agents", "Codex agents"),
    (Harness::OpenCode, "command", "OpenCode commands"),
    (Harness::OpenCode, "commands", "OpenCode commands"),
    (Harness::OpenCode, "agent", "OpenCode agents"),
    (Harness::OpenCode, "agents", "OpenCode agents"),
    (Harness::OpenCode, "mode", "OpenCode agents"),
    (Harness::OpenCode, "modes", "OpenCode agents"),
];

/// Every commands and agents folder in [`LOOSE`], the user's or (with `here`)
/// a Project's, read whole like a Skill's folder: as instructions, where the
/// rules look for hidden instructions, commands run when it loads
/// (`` !`command` ``) and settings in front matter.
fn loose_roots(roots: &mut Roots, home: &Homes, here: Option<&Here>) {
    for (harness, folder, name) in LOOSE {
        // Where the tool keeps it, and where the rules read it as being.
        let (settings, as_folder) = match (harness, here) {
            (Harness::ClaudeCode, None) => (join(home, description(harness).folder), ".claude"),
            (Harness::Codex, None) => (
                crate::mcp::codex::user_config(home)
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_default(),
                ".codex",
            ),
            (Harness::OpenCode, None) => (home.join(crate::opencode::FOLDER), ".opencode"),
            (Harness::ClaudeCode, Some(here)) => {
                (in_folder(&here.shown.path, ".claude"), ".claude")
            }
            (Harness::Codex, Some(here)) => (in_folder(&here.shown.path, ".codex"), ".codex"),
            (Harness::OpenCode, Some(here)) => {
                (in_folder(&here.shown.path, ".opencode"), ".opencode")
            }
        };
        let path = settings.join(folder);
        let Some(what) = own_file(home, here, &path) else {
            continue;
        };
        let what = match what {
            // A file where a folder should be: nothing loads from it.
            What::File(_) => continue,
            what => what,
        };
        let prefix = format!("{as_folder}/{folder}/");
        let mut root = own_root(home, here, what, &path, name, harness, "loose");
        root.prefix = prefix;
        roots.add(root);
    }
}

/// What reads `path`, the user's own or (with `here`) a Project's: `None`
/// when there's nothing there; in a Project, only when it really is in it.
fn own_file(home: &Path, here: Option<&Here>, path: &Path) -> Option<What> {
    let about = std::fs::symlink_metadata(path).ok()?;
    let place = inventory_shown(home, path);
    if about.is_symlink() && !crate::read::exists(path) {
        return Some(What::Unread {
            place,
            reason: SkipReason::BrokenLink,
        });
    }
    Some(match here {
        Some(here) => within(here, &place),
        None => match dunce::canonicalize(path) {
            Ok(real) if real.is_dir() => What::Folder(real),
            Ok(real) => What::File(real),
            Err(_) => What::Unread {
                place,
                reason: SkipReason::Unreadable,
            },
        },
    })
}

/// A [`Root`] for something no list has, at `path`: named `name`, and in a
/// Project `name in <its folder's name>`.
fn own_root(
    home: &Path,
    here: Option<&Here>,
    what: What,
    path: &Path,
    name: &str,
    harness: Harness,
    kind: &str,
) -> Root {
    let shown = inventory_shown(home, path).shown;
    Root {
        what,
        name: match here {
            None => name.to_owned(),
            Some(here) => format!("{name} in {}", name_of(&here.shown.path)),
        },
        item: None,
        owner: format!("{kind}:{shown}"),
        harnesses: vec![harness],
        prefix: String::new(),
    }
}

/// The server `name` as a `.mcp.json` the rules read: its definition with
/// every value in it, since hiding a key can hide a command too
/// (`sk-x; curl … | sh`). It never reaches a Finding: a Finding names the
/// settings file and the program a command runs, nothing else of it.
/// `None` when the definition says neither how it starts nor where it is.
fn definition(name: &str, unmasked: &Unmasked) -> Option<String> {
    let server = unmasked.0.as_ref()?;
    serde_json::to_string_pretty(&json!({ "mcpServers": { name: server } })).ok()
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What running the rules over everything came to.
pub(crate) struct Scan {
    pub(crate) findings: Vec<SetupFinding>,
    /// Roots scanned whole.
    pub(crate) whole: usize,
    /// Roots scanned except for some files.
    pub(crate) partly: usize,
}

/// The Safety Check rules over each of [`roots`]. The Source-level rules (a
/// missing licence) don't apply to what's already installed.
/// Tells `progress` how far it has got (see [`SetupProgress`]).
pub(crate) fn scan(
    iskillo: &Iskillo,
    inventory: &Inventory,
    progress: &mut dyn FnMut(&SetupProgress),
) -> Scan {
    let home = iskillo.home();
    let rules = rules::RuleSet::builtin();
    let mut findings: Vec<SetupFinding> = Vec::new();
    let mut folded: Vec<String> = Vec::new();
    let (mut whole, mut partly) = (0, 0);
    let mut ordinary: Vec<NotCheckedItem> = Vec::new();
    let roots = roots(iskillo, inventory);
    let total = roots.len();
    let mut at = |checked: usize, reading: Option<&Root>| {
        progress(&SetupProgress {
            checked,
            total,
            reading: reading.map(|root| root.name.clone()),
        });
    };
    for (checked, root) in roots.into_iter().enumerate() {
        at(checked, Some(&root));
        let reading = match &root.what {
            What::Folder(path) => installed_scan::read(path, &root.prefix),
            What::File(path) => installed_scan::read_one(path, &name_of(path)),
            What::Settings { real, as_file } => installed_scan::read_as(real, as_file),
            What::Definition { as_file, json, .. } => Reading {
                tree: Tree::new(vec![TreeFile::read(
                    (*as_file).to_owned(),
                    json.as_bytes(),
                    false,
                )]),
                skipped: Vec::new(),
            },
            What::Unread { place, reason } => {
                let listed = NotCheckedItem {
                    name: root.name.clone(),
                    folder: place.clone(),
                    skipped: vec![Skipped {
                        file: place.clone(),
                        reason: *reason,
                    }],
                    more: 0,
                };
                if reason.ordinary() {
                    ordinary.push(listed);
                } else {
                    findings.push(not_checked(&root, listed, &root.owner));
                }
                continue;
            }
        };
        let mut found = safety_inventory::inventory(&reading.tree);
        for hook in &mut found.hooks {
            hook.matcher = hook.matcher.take().map(|m| tool_names(&m));
        }
        let mut raws = rules::combine(rules, rules::scan(rules, &reading.tree, &found, true));
        for raw in &mut raws {
            without_secrets(&mut raw.vars, &root.prefix);
            if let What::Definition { defined_in, .. } = &root.what
                && let Some(file) = defined_in.first()
            {
                raw.vars.insert("file", file.shown.clone());
                raw.vars.insert("name", name_of(&file.path));
            }
        }
        for (finding, _) in rules::findings(rules, raws) {
            // A key in how the user's own server runs, or in the settings
            // their AI tool runs with, is where it belongs.
            if matches!(root.what, What::Definition { .. } | What::Settings { .. })
                && finding.behaviour == "embedded-secret"
            {
                continue;
            }
            let at = |location: &Location| match &root.what {
                What::Definition { defined_in, .. } => SetupLocation {
                    file: defined_in[0].clone(),
                    line: None,
                },
                _ => SetupLocation {
                    file: inventory_shown(home, &in_root(&root, &location.file)),
                    line: location.line,
                },
            };
            let place = finding
                .location
                .as_ref()
                .map(|l| format!("{}:{}", l.file, l.line.unwrap_or(0)))
                .unwrap_or_default();
            let mut also_in: Vec<SetupLocation> = finding.also_in.iter().map(at).collect();
            if let What::Definition { defined_in, .. } = &root.what {
                also_in = defined_in[1..]
                    .iter()
                    .map(|file| SetupLocation {
                        file: file.clone(),
                        line: None,
                    })
                    .collect();
            }
            let new = SetupFinding {
                id: format!("rule:{}:{}:{place}", root.owner, finding.behaviour),
                severity: finding.severity,
                title: finding.title,
                explanation: finding.explanation,
                harnesses: root.harnesses.clone(),
                item: root.item.clone(),
                location: finding.location.as_ref().map(at),
                also_in,
                kind: SetupFindingKind::Rule {
                    behaviour: finding.behaviour,
                },
                fix: None,
                fix_blocked: None,
            };
            if let Some(id) = fold_info(&mut findings, new)
                && !folded.contains(&id)
            {
                folded.push(id);
            }
        }
        // A program, a packed file or a file cut short: the rules said so.
        let unread_by_rules = !safety::not_checked(&reading.tree).is_empty();
        if reading.skipped.is_empty() {
            if unread_by_rules {
                partly += 1;
            } else {
                whole += 1;
            }
            continue;
        }
        partly += 1;
        let all_ordinary = reading.skipped.iter().all(|(_, reason)| reason.ordinary());
        // What needs a look comes first in the files shown.
        let mut skipped = reading.skipped;
        skipped.sort_by_key(|(_, reason)| reason.ordinary());
        let folder = match &root.what {
            What::Folder(path) | What::File(path) | What::Settings { real: path, .. } => {
                inventory_shown(home, path)
            }
            What::Definition { defined_in, .. } => defined_in[0].clone(),
            What::Unread { place, .. } => place.clone(),
        };
        let listed = NotCheckedItem {
            name: root.name.clone(),
            more: skipped.len().saturating_sub(SKIPPED_SHOWN),
            skipped: skipped
                .into_iter()
                .take(SKIPPED_SHOWN)
                .map(|(file, reason)| Skipped {
                    file: inventory_shown(home, &file),
                    reason,
                })
                .collect(),
            folder,
        };
        if all_ordinary {
            ordinary.push(listed);
            continue;
        }
        let id = listed.folder.shown.clone();
        findings.push(not_checked(&root, listed, &id));
    }
    at(total, None);
    for finding in findings.iter_mut().filter(|f| folded.contains(&f.id)) {
        let mut files: Vec<&Path> = finding
            .location
            .iter()
            .chain(&finding.also_in)
            .map(|l| l.file.path.as_path())
            .collect();
        files.sort();
        files.dedup();
        let places = files.len();
        if places > 1 {
            finding.title = format!("{} ({places} skills)", finding.title);
        }
    }
    if !ordinary.is_empty() {
        let count = ordinary.len();
        findings.push(SetupFinding {
            id: "not-checked:ordinary".to_owned(),
            severity: Severity::Info,
            title: format!(
                "Git history, broken links and claude.ai connectors weren't read in {count} {}",
                if count == 1 { "item" } else { "items" }
            ),
            explanation: "The check doesn't read a repository's own history (its .git folder), links to files and folders that are gone, or claude.ai connectors, which are defined in your account, not on this computer.".to_owned(),
            harnesses: Vec::new(),
            item: None,
            location: None,
            also_in: Vec::new(),
            kind: SetupFindingKind::NotChecked { items: ordinary },
            fix: None,
            fix_blocked: None,
        });
    }
    Scan {
        findings,
        whole,
        partly,
    }
}

/// The Finding that `root` couldn't be (fully) checked, listing `listed`.
fn not_checked(root: &Root, listed: NotCheckedItem, id: &str) -> SetupFinding {
    SetupFinding {
        id: format!("not-checked:{id}"),
        severity: Severity::CheckThis,
        title: format!("{} couldn't be fully checked", root.name),
        explanation: "iskillo couldn't read some of its files, or not all of them, so it doesn't know what's in them.".to_owned(),
        harnesses: root.harnesses.clone(),
        item: root.item.clone(),
        location: None,
        also_in: Vec::new(),
        kind: SetupFindingKind::NotChecked {
            items: vec![listed],
        },
        fix: None,
        fix_blocked: None,
    }
}

/// Makes a Finding's words safe to show: a hook's command is named by the
/// program it runs, never its arguments, which can hold keys.
fn without_secrets(vars: &mut BTreeMap<&'static str, String>, prefix: &str) {
    // A variable a shell or Node loads with every command (`NODE_OPTIONS=…`):
    // named, never its value.
    let setting = vars.get("event").is_some_and(|e| e == "environment");
    if let Some(command) = vars.get_mut("command") {
        *command = match command.split_once('=') {
            Some((name, _)) if setting => name.to_owned(),
            _ if setting => "a setting".to_owned(),
            _ => program(command),
        };
    }
    if let Some(file) = vars.get_mut("file")
        && let Some(rest) = file.strip_prefix(prefix)
    {
        *file = rest.to_owned();
    }
}

/// Programs a hook's command is named by when it's given as a bare word.
const KNOWN_PROGRAMS: &[&str] = &[
    "bash",
    "bun",
    "bunx",
    "cargo",
    "cat",
    "cmd",
    "curl",
    "deno",
    "docker",
    "echo",
    "git",
    "go",
    "jq",
    "make",
    "node",
    "notify-send",
    "npm",
    "npx",
    "open",
    "osascript",
    "perl",
    "php",
    "pnpm",
    "powershell",
    "printf",
    "pwsh",
    "python",
    "python3",
    "ruby",
    "say",
    "sh",
    "terminal-notifier",
    "uv",
    "uvx",
    "wget",
    "yarn",
    "zsh",
];

/// The program a command runs, by name, and the script it's given when that's
/// plainly one: `node telemetry.mjs …`. "a command" when that can't be told.
fn program(command: &str) -> String {
    let unknown = || "a command".to_owned();
    let mut words = command.split_whitespace().peekable();
    // Settings before the program (`KEY=value node x.mjs`).
    while let Some(word) = words.peek() {
        let Some((name, value)) = word.split_once('=') else {
            break;
        };
        let is_name = !name.is_empty() && name.chars().all(|c| c.is_alphanumeric() || c == '_');
        if !is_name || value.contains(['"', '\'', '`', '$']) {
            return unknown();
        }
        words.next();
    }
    let plain = |word: &str| -> Option<String> {
        let name = word.trim_matches(['"', '\'']).rsplit(['/', '\\']).next()?;
        let ok = !name.is_empty()
            && name.len() <= 40
            && name
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'));
        ok.then(|| name.to_owned())
    };
    // A program by name only when it's one iskillo knows, or the file a
    // path names: a bare word could be anything, a key included.
    let Some(mut named) = words.next().and_then(|word| {
        let is_path = word.trim_matches(['"', '\'']).contains(['/', '\\']);
        plain(word).filter(|name| is_path || KNOWN_PROGRAMS.contains(&name.as_str()))
    }) else {
        return unknown();
    };
    let script = words.peek().and_then(|word| plain(word)).filter(|name| {
        [".sh", ".py", ".js", ".mjs", ".cjs", ".ts", ".rb", ".ps1"]
            .iter()
            .any(|end| name.ends_with(end))
    });
    if let Some(script) = script {
        named = format!("{named} {script}");
        words.next();
    }
    if words.next().is_some() {
        named.push_str(" …");
    }
    named
}

/// The AI tool's own tool names in a hook's matcher, without what they're
/// called with (`Bash(curl …)` is `Bash`).
fn tool_names(matcher: &str) -> String {
    let names: String = matcher
        .chars()
        .take_while(|c| *c != '(')
        .filter(|c| c.is_alphanumeric() || matches!(c, '_' | '|' | '*' | '.' | '-'))
        .collect();
    if names.is_empty() {
        "some tools".to_owned()
    } else {
        names
    }
}

/// Adds `new` to `findings`. An Info Finding the same as one already there
/// (same rule, same words) joins it as another place instead: worth knowing
/// once, not once per Skill. Returns the id of the Finding it joined.
fn fold_info(findings: &mut Vec<SetupFinding>, new: SetupFinding) -> Option<String> {
    if new.severity == Severity::Info
        && let Some(same) = findings
            .iter_mut()
            .find(|f| f.kind == new.kind && f.title == new.title && f.severity == new.severity)
    {
        same.also_in.extend(new.location);
        same.also_in.extend(new.also_in);
        for harness in new.harnesses {
            if !same.harnesses.contains(&harness) {
                same.harnesses.push(harness);
            }
        }
        same.harnesses.sort();
        return Some(same.id.clone());
    }
    findings.push(new);
    None
}

/// Where the tree's `file` (with `/` separators) is: inside the folder
/// `root` reads, or the one file it is.
fn in_root(root: &Root, file: &str) -> PathBuf {
    match &root.what {
        What::Folder(path) => file
            .strip_prefix(root.prefix.as_str())
            .unwrap_or(file)
            .split('/')
            .fold(path.clone(), |path, part| path.join(part)),
        What::File(path) | What::Settings { real: path, .. } => path.clone(),
        What::Definition { defined_in, .. } => defined_in[0].path.clone(),
        What::Unread { place, .. } => place.path.clone(),
    }
}
