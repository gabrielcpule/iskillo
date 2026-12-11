//! Bundles: the Items and outside parts (programs, hooks, instruction-file
//! lines) that together make up one tool the user installed, such as
//! headroom or RTK, shown as one card (#27).
//!
//! Recognised two ways, over a fresh read of the setup (ADR 0004: nothing is
//! stored):
//!
//! - **Known tools**: the built-in definitions in `rules/bundles/` (see
//!   [`definitions`] for the format), each naming the tool's programs,
//!   marketplaces, repositories, Plugins, Skills, MCP servers, hook commands
//!   and instruction lines. A tool is shown when something besides a
//!   program is found: a program alone could be anything of that name.
//! - **Heuristics**, over what no known tool claimed:
//!   - a Plugin with hooks and a program in its `bin/` folder is a tool: the
//!     Bundle gathers the Plugin, its hooks and programs, the program of the
//!     same name in the program folders, the Skills and MCP servers that come
//!     with it, other Plugins from its marketplace when that marketplace is
//!     its own (named after it), Skills `npx skills` installed from its
//!     marketplace's repository, `@<NAME>.md` lines and hooks that run its
//!     program;
//!   - an instruction file's `@<NAME>.md` line whose name matches a program
//!     in the program folders: the Bundle gathers the program, those lines,
//!     the hooks that run it, and Items of the same name.
//!
//! Skill, MCP server and Plugin parts are the inventory's own entries, so
//! they carry their states, and switch with [`Iskillo::plan_turn`],
//! [`Iskillo::plan_mcp_turn`] and [`Iskillo::plan_turn_plugin`] (or a bulk
//! change): no Bundle writes anything. Hooks, programs and instruction lines
//! are only shown, managed outside iskillo. A hook command or an
//! instruction file's text never reaches a front end: a hook is shown by its
//! event and file, a line by the file name it includes or its heading.

mod definitions;
pub(crate) mod outside;

use crate::inventory::folder::shown;
use crate::inventory::{Inventory, Item, Problem, Scope, Source};
use crate::mcp::{McpServer, McpSource};
use crate::plugins::{Plugin, Plugins};
use crate::{Harness, Iskillo, ShownPath};
use definitions::Definition;
use outside::{Outside, Programs};
use regex::Regex;
use serde::Serialize;
use std::collections::BTreeSet;

/// The Bundles found in one Scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundles {
    pub scope: Scope,
    /// The Harnesses on this machine, in [`Harness`] order.
    pub harnesses: Vec<Harness>,
    /// Known tools by name, then the ones heuristics found, by name.
    pub bundles: Vec<Bundle>,
    /// Files that couldn't be read (besides the inventory's own). Reported,
    /// never fatal.
    pub problems: Vec<Problem>,
}

/// One tool, with its parts.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Bundle {
    /// Stable: a known tool's id, like `rtk`, or `guess:<name>`.
    pub id: String,
    pub name: String,
    pub description: Option<String>,
    pub recognised: Recognised,
    /// Programs, Plugins, Skills, MCP servers, hooks, then instruction
    /// lines.
    pub parts: Vec<BundlePart>,
}

/// How iskillo knows these parts belong together.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Recognised {
    /// A built-in definition, for the tool from `repository`.
    #[serde(rename_all = "camelCase")]
    Known { repository: String },
    /// A heuristic, by `clue`.
    #[serde(rename_all = "camelCase")]
    Guessed { clue: Clue },
}

/// What a heuristic went by. The UI words each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Clue {
    /// A Plugin with hooks and a program of its own.
    PluginWithProgramAndHooks,
    /// An instruction file includes a file named like a program on this
    /// computer.
    IncludeAndProgram,
}

/// One part of a Bundle.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum BundlePart {
    /// A program on this computer. Managed outside iskillo.
    #[serde(rename_all = "camelCase")]
    Program { name: String, at: ShownPath },
    /// A Plugin, as the Plugins list has it; switchable.
    #[serde(rename_all = "camelCase")]
    Plugin { plugin: Plugin },
    /// A Skill, as the Skills list has it; switchable.
    #[serde(rename_all = "camelCase")]
    Skill { item: Item },
    /// An MCP server, as the MCP servers list has it; switchable.
    #[serde(rename_all = "camelCase")]
    McpServer { server: McpServer },
    /// A hook the Harness runs on `event`. Managed outside iskillo.
    #[serde(rename_all = "camelCase")]
    Hook {
        harness: Harness,
        /// The event, when it's one Claude Code or Codex documents; `None`
        /// otherwise, since a settings key can hold anything (even a secret).
        event: Option<String>,
        from: HookFrom,
    },
    /// A line in an instruction file. Managed outside iskillo.
    #[serde(rename_all = "camelCase")]
    Instructions {
        harness: Harness,
        line: InstructionLine,
        file: ShownPath,
    },
}

impl BundlePart {
    /// Whether iskillo can switch it (a Skill, MCP server or Plugin), as
    /// opposed to managed outside iskillo.
    pub fn managed_here(&self) -> bool {
        matches!(
            self,
            BundlePart::Plugin { .. } | BundlePart::Skill { .. } | BundlePart::McpServer { .. }
        )
    }

    fn order(&self) -> u8 {
        match self {
            BundlePart::Program { .. } => 0,
            BundlePart::Plugin { .. } => 1,
            BundlePart::Skill { .. } => 2,
            BundlePart::McpServer { .. } => 3,
            BundlePart::Hook { .. } => 4,
            BundlePart::Instructions { .. } => 5,
        }
    }

    /// What it's sorted by within its kind.
    fn sort_key(&self) -> (String, String, String) {
        match self {
            BundlePart::Program { name, at } => (name.clone(), at.shown.clone(), String::new()),
            BundlePart::Plugin { plugin } => (plugin.id.clone(), String::new(), String::new()),
            BundlePart::Skill { item } => (item.name.clone(), item.id.clone(), String::new()),
            BundlePart::McpServer { server } => {
                (server.name.clone(), server.id.clone(), String::new())
            }
            BundlePart::Hook {
                harness,
                event,
                from,
            } => (
                format!("{harness:?}"),
                match from {
                    HookFrom::Plugin { plugin } => format!("0{plugin}"),
                    HookFrom::Settings { file } => format!("1{}", file.shown),
                },
                event.clone().unwrap_or_default(),
            ),
            BundlePart::Instructions { harness, file, .. } => {
                (format!("{harness:?}"), file.shown.clone(), String::new())
            }
        }
    }

    /// Identifies a part, so the same one is listed once.
    fn identity(&self) -> String {
        let (a, b, c) = self.sort_key();
        let extra = match self {
            BundlePart::Instructions { line, .. } => format!("{line:?}"),
            _ => String::new(),
        };
        format!("{}|{a}|{b}|{c}|{extra}", self.order())
    }
}

/// Where a hook is defined.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum HookFrom {
    /// It comes with the Plugin `plugin`, which turns it on and off.
    #[serde(rename_all = "camelCase")]
    Plugin { plugin: String },
    /// It's in an AI tool's settings file.
    #[serde(rename_all = "camelCase")]
    Settings { file: ShownPath },
}

/// A line in an instruction file (`CLAUDE.md`, `AGENTS.md`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum InstructionLine {
    /// An `@` line including the file `file` (its name only).
    #[serde(rename_all = "camelCase")]
    Include { file: String },
    /// A section with the heading `heading`.
    #[serde(rename_all = "camelCase")]
    Section { heading: String },
}

impl Iskillo {
    /// The Bundles in `scope`: each known tool found on this machine, and the
    /// ones heuristics found, with their parts. Skill, MCP server and Plugin
    /// parts carry their state in `scope` and switch with the usual
    /// planners. Reads only; looks for programs without running them;
    /// changes nothing.
    pub fn bundles(&self, scope: Scope) -> Bundles {
        let inventory = self.inventory(scope.clone());
        let plugins = self.plugins(scope.clone());
        let project = match &scope {
            Scope::Project(folder) => {
                Some(crate::inventory::folder::canonical(folder).unwrap_or_else(|_| folder.clone()))
            }
            Scope::Global => None,
        };
        let mut problems = Vec::new();
        let outside = outside::read_outside(&self.homes(), project.as_deref(), &mut problems);
        let programs = Programs::new(
            self.home(),
            &self.environment.program_folders,
            self.platform(),
        );
        let mut harnesses: Vec<Harness> = inventory
            .harnesses
            .iter()
            .chain(&plugins.harnesses)
            .copied()
            .collect::<BTreeSet<_>>()
            .into_iter()
            .collect();
        harnesses.sort();
        let found = Found {
            home: self.home(),
            inventory: &inventory,
            plugins: &plugins,
            outside: &outside,
            programs: &programs,
        };
        let mut claimed = Claimed::default();
        let mut bundles: Vec<Bundle> = definitions::built_in()
            .iter()
            .filter_map(|definition| found.known(definition, &mut claimed))
            .collect();
        let mut guessed = found.guessed(&mut claimed);
        guessed.sort_by_key(|b| b.name.to_lowercase());
        bundles.extend(guessed);
        Bundles {
            scope,
            harnesses,
            bundles,
            problems,
        }
    }
}

/// The files Bundles read besides the inventory's: hook and instruction
/// files, the user's or, with `project`, that Project's. For the watcher.
pub(crate) fn watched_files(
    home: &crate::detect::Homes,
    project: Option<&std::path::Path>,
) -> Vec<std::path::PathBuf> {
    let (hooks, lines) = match project {
        Some(project) => outside::project_files(project),
        None => outside::user_files(home),
    };
    hooks
        .into_iter()
        .chain(lines)
        .map(|(_, file)| file)
        .collect()
}

/// Parts a Bundle already took, by identity, so a heuristic doesn't list
/// them again.
#[derive(Default)]
struct Claimed(BTreeSet<String>);

impl Claimed {
    fn has(&self, part: &BundlePart) -> bool {
        self.0.contains(&part.identity())
    }

    fn take(&mut self, parts: &[BundlePart]) {
        self.0.extend(parts.iter().map(BundlePart::identity));
    }
}

/// Everything read once, for matching.
struct Found<'a> {
    home: &'a std::path::Path,
    inventory: &'a Inventory,
    plugins: &'a Plugins,
    outside: &'a Outside,
    programs: &'a Programs,
}

impl Found<'_> {
    fn skills(&self) -> impl Iterator<Item = (&Item, &Source)> {
        self.inventory
            .skills
            .iter()
            .flat_map(|group| group.items.iter().map(move |item| (item, &group.source)))
    }

    fn mcp_servers(&self) -> impl Iterator<Item = (&McpServer, &McpSource)> {
        self.inventory
            .mcp_servers
            .iter()
            .flat_map(|group| group.items.iter().map(move |s| (s, &group.source)))
    }

    /// Each Plugin with its marketplace's repository, when known.
    fn plugins(&self) -> impl Iterator<Item = (&Plugin, Option<&str>)> {
        self.plugins.groups.iter().flat_map(|group| {
            group
                .plugins
                .iter()
                .map(move |p| (p, group.repository.as_deref()))
        })
    }

    fn program(&self, name: &str) -> Option<BundlePart> {
        self.programs.find(name).map(|at| BundlePart::Program {
            name: name.to_string(),
            at: shown(self.home, &at),
        })
    }

    /// The Bundle of a known tool, when something besides a program of it
    /// is found.
    fn known(&self, definition: &Definition, claimed: &mut Claimed) -> Option<Bundle> {
        let mut parts = Vec::new();
        let mut plugin_names = Vec::new();
        for (plugin, repository) in self.plugins() {
            let listed = definition.lists_plugin(&plugin.key, &plugin.name)
                || (!plugin.marketplace.is_empty()
                    && definition.owns_marketplace(&plugin.marketplace))
                || repository.is_some_and(|r| definition.owns_repository(r));
            if listed {
                plugin_names.push((plugin.name.clone(), plugin.marketplace.clone()));
                parts.extend(plugin_parts(plugin));
            }
        }
        let from_plugin = |plugin: &str, marketplace: &str| {
            plugin_names
                .iter()
                .any(|(p, m)| p == plugin && m == marketplace)
                || definition.owns_marketplace(marketplace)
                || definition.lists_plugin(&format!("{plugin}@{marketplace}"), plugin)
        };
        for (item, source) in self.skills() {
            let listed = definition.skills.contains(&item.name)
                || match source {
                    Source::NpxSkills { repository, .. } => definition.owns_repository(repository),
                    Source::Plugin {
                        plugin,
                        marketplace,
                    } => from_plugin(plugin, marketplace),
                    _ => false,
                };
            if listed {
                parts.push(BundlePart::Skill { item: item.clone() });
            }
        }
        for (server, source) in self.mcp_servers() {
            let listed = definition.mcp_servers.contains(&server.name)
                || match source {
                    McpSource::Plugin {
                        plugin,
                        marketplace,
                    } => from_plugin(plugin, marketplace),
                    _ => false,
                };
            if listed {
                parts.push(BundlePart::McpServer {
                    server: server.clone(),
                });
            }
        }
        for hook in &self.outside.hooks {
            if definition.runs_hook(&hook.command) {
                parts.push(BundlePart::Hook {
                    harness: hook.harness,
                    event: hook.event.clone(),
                    from: hook.from(),
                });
            }
        }
        for line in &self.outside.lines {
            let listed = match &line.line {
                InstructionLine::Include { file } => definition
                    .instruction_includes
                    .iter()
                    .any(|i| i.eq_ignore_ascii_case(file)),
                InstructionLine::Section { heading } => definition
                    .instruction_headings
                    .iter()
                    .any(|h| h.eq_ignore_ascii_case(heading)),
            };
            if listed {
                parts.push(line_part(line));
            }
        }
        if parts.is_empty() {
            return None;
        }
        parts.extend(
            definition
                .programs
                .iter()
                .filter_map(|name| self.program(name)),
        );
        let parts = tidy(parts);
        claimed.take(&parts);
        Some(Bundle {
            id: definition.id.clone(),
            name: definition.name.clone(),
            description: definition.description.clone(),
            recognised: Recognised::Known {
                repository: definition.repository.clone(),
            },
            parts,
        })
    }

    /// The Bundles the heuristics find in what no Bundle claimed.
    fn guessed(&self, claimed: &mut Claimed) -> Vec<Bundle> {
        let mut bundles = Vec::new();
        for (plugin, repository) in self.plugins() {
            let part = BundlePart::Plugin {
                plugin: plugin.clone(),
            };
            if claimed.has(&part) || plugin.hook_events.is_empty() {
                continue;
            }
            let Some(folder) = &plugin.folder else {
                continue;
            };
            let bin = outside::bin_programs(&folder.path);
            if bin.is_empty() {
                continue;
            }
            let mut names: Vec<String> = vec![plugin.name.clone()];
            names.extend(
                bin.iter()
                    .map(|(name, _)| outside::program_stem(name).to_string()),
            );
            let mut parts: Vec<BundlePart> = bin
                .iter()
                .map(|(name, at)| BundlePart::Program {
                    name: outside::program_stem(name).to_string(),
                    at: shown(self.home, at),
                })
                .collect();
            parts.extend(self.program(&plugin.name));
            parts.extend(plugin_parts(plugin));
            let own_marketplace = !plugin.marketplace.is_empty()
                && plugin
                    .marketplace
                    .to_lowercase()
                    .starts_with(&plugin.name.to_lowercase());
            if own_marketplace {
                for (other, _) in self.plugins() {
                    if other.id != plugin.id
                        && other.harness == plugin.harness
                        && other.marketplace == plugin.marketplace
                    {
                        parts.extend(plugin_parts(other));
                    }
                }
            }
            let marketplaces: Vec<(&str, &str)> = parts
                .iter()
                .filter_map(|p| match p {
                    BundlePart::Plugin { plugin } => {
                        Some((plugin.name.as_str(), plugin.marketplace.as_str()))
                    }
                    _ => None,
                })
                .collect();
            let comes_with = |p: &str, m: &str| marketplaces.contains(&(p, m));
            let mut items = Vec::new();
            for (item, source) in self.skills() {
                let listed = match source {
                    Source::Plugin {
                        plugin,
                        marketplace,
                    } => comes_with(plugin, marketplace),
                    Source::NpxSkills { repository: r, .. } => {
                        repository.is_some_and(|own| own.eq_ignore_ascii_case(r))
                    }
                    _ => false,
                };
                if listed {
                    items.push(BundlePart::Skill { item: item.clone() });
                }
            }
            for (server, source) in self.mcp_servers() {
                if let McpSource::Plugin {
                    plugin,
                    marketplace,
                } = source
                    && comes_with(plugin, marketplace)
                {
                    items.push(BundlePart::McpServer {
                        server: server.clone(),
                    });
                }
            }
            parts.extend(items);
            parts.extend(self.outside_parts_of(&names));
            let parts: Vec<BundlePart> = tidy(parts)
                .into_iter()
                .filter(|p| !claimed.has(p))
                .collect();
            claimed.take(&parts);
            bundles.push(Bundle {
                id: format!("guess:{}", plugin.name),
                name: plugin.name.clone(),
                description: plugin.description.clone(),
                recognised: Recognised::Guessed {
                    clue: Clue::PluginWithProgramAndHooks,
                },
                parts,
            });
        }
        let mut stems: Vec<String> = self
            .outside
            .lines
            .iter()
            .filter(|line| !claimed.has(&line_part(line)))
            .filter_map(|line| match &line.line {
                InstructionLine::Include { file } => {
                    let stem = file.get(..file.len() - 3)?.to_lowercase();
                    (!NOT_A_TOOL.contains(&stem.as_str())).then_some(stem)
                }
                InstructionLine::Section { .. } => None,
            })
            .collect();
        stems.sort();
        stems.dedup();
        for stem in stems {
            let Some(program) = self.program(&stem) else {
                continue;
            };
            if claimed.has(&program) {
                continue;
            }
            let mut parts = vec![program];
            parts.extend(self.outside_parts_of(std::slice::from_ref(&stem)));
            for (plugin, _) in self.plugins() {
                if plugin.name == stem {
                    parts.extend(plugin_parts(plugin));
                }
            }
            for (item, _) in self.skills() {
                if item.name == stem {
                    parts.push(BundlePart::Skill { item: item.clone() });
                }
            }
            for (server, _) in self.mcp_servers() {
                if server.name == stem {
                    parts.push(BundlePart::McpServer {
                        server: server.clone(),
                    });
                }
            }
            let parts: Vec<BundlePart> = tidy(parts)
                .into_iter()
                .filter(|p| !claimed.has(p))
                .collect();
            if parts.len() < 2 {
                continue;
            }
            claimed.take(&parts);
            bundles.push(Bundle {
                id: format!("guess:{stem}"),
                name: stem,
                description: None,
                recognised: Recognised::Guessed {
                    clue: Clue::IncludeAndProgram,
                },
                parts,
            });
        }
        bundles
    }

    /// The settings hooks that run one of the programs `names` (as a word),
    /// and the `@<NAME>.md` lines named after one.
    fn outside_parts_of(&self, names: &[String]) -> Vec<BundlePart> {
        let words: Vec<Regex> = names
            .iter()
            .filter_map(|name| Regex::new(&format!(r"(^|[\s/\\]){}\b", regex::escape(name))).ok())
            .collect();
        let mut parts = Vec::new();
        for hook in &self.outside.hooks {
            if words.iter().any(|w| w.is_match(&hook.command)) {
                parts.push(BundlePart::Hook {
                    harness: hook.harness,
                    event: hook.event.clone(),
                    from: hook.from(),
                });
            }
        }
        for line in &self.outside.lines {
            if let InstructionLine::Include { file } = &line.line
                && names
                    .iter()
                    .any(|name| file.eq_ignore_ascii_case(&format!("{name}.md")))
            {
                parts.push(line_part(line));
            }
        }
        parts
    }
}

/// Include stems that never name a tool: the instruction files the AI tools
/// read themselves (`@CLAUDE.md` in an `AGENTS.md` is common) and the AI
/// tools' own programs, which are on `PATH` wherever they're installed.
const NOT_A_TOOL: &[&str] = &[
    "claude",
    "claude.local",
    "agents",
    "agents.override",
    "gemini",
    "codex",
    "opencode",
];

/// A Plugin and the hooks that come with it.
fn plugin_parts(plugin: &Plugin) -> Vec<BundlePart> {
    let mut parts = vec![BundlePart::Plugin {
        plugin: plugin.clone(),
    }];
    parts.extend(plugin.hook_events.iter().map(|event| BundlePart::Hook {
        harness: plugin.harness,
        event: outside::hook_event(event),
        from: HookFrom::Plugin {
            plugin: plugin.name.clone(),
        },
    }));
    parts
}

fn line_part(line: &outside::Line) -> BundlePart {
    BundlePart::Instructions {
        harness: line.harness,
        line: line.line.clone(),
        file: line.file.clone(),
    }
}

/// `parts` sorted the way a card lists them, each once.
fn tidy(mut parts: Vec<BundlePart>) -> Vec<BundlePart> {
    parts.sort_by_key(|p| (p.order(), p.sort_key()));
    let mut seen = BTreeSet::new();
    parts.retain(|p| seen.insert(p.identity()));
    parts
}
