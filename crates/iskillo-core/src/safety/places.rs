//! What a file counts as for the rules: a script, instructions an AI tool
//! loads, documentation, settings, or anything else.
//!
//! What a file is called isn't enough. Everything in a Skill's folder is
//! installed and its AI tool can load it, and a Skill can point to any file,
//! so those count as instructions too.

use super::bytes::Kind;
use super::report::Inventory;
use super::tree::{Tree, TreeFile};
use regex::Regex;
use serde::Deserialize;
use std::collections::HashSet;
use std::sync::OnceLock;

/// Where a behaviour looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub(crate) enum Place {
    Code,
    Instructions,
    Docs,
    Config,
    AnyText,
    HookCommands,
    License,
    NotChecked,
    UnusualBytes,
    Mislabelled,
    LeftOut,
    Overflow,
    /// Text that's none of the above, such as a `Makefile` or an SVG.
    #[serde(skip)]
    Loose,
    /// What can be read of a file that isn't text.
    #[serde(skip)]
    Strings,
}

impl Place {
    /// Whether a behaviour that looks here needs patterns.
    pub fn is_text(self) -> bool {
        matches!(
            self,
            Place::Code
                | Place::Instructions
                | Place::Docs
                | Place::Config
                | Place::AnyText
                | Place::HookCommands
        )
    }
}

/// What each file of a tree counts as.
pub(crate) struct Places<'a> {
    scripts: HashSet<&'a str>,
    /// Folders with a `SKILL.md`, `""` for the top one.
    skill_folders: HashSet<&'a str>,
    /// Paths an instruction file points to.
    pointed_to: HashSet<&'a str>,
    /// Names in the commands hooks and MCP Servers run, lower case.
    run: HashSet<String>,
}

impl<'a> Places<'a> {
    pub fn new(tree: &'a Tree, inventory: &'a Inventory) -> Places<'a> {
        let mut places = Places {
            scripts: inventory.scripts.iter().map(String::as_str).collect(),
            skill_folders: tree
                .files
                .iter()
                .filter(|f| f.name().eq_ignore_ascii_case("SKILL.md"))
                .map(|f| folder(&f.path))
                .collect(),
            pointed_to: HashSet::new(),
            run: inventory
                .hooks
                .iter()
                .map(|hook| hook.command.as_str())
                .chain(
                    inventory
                        .mcp_servers
                        .iter()
                        .filter_map(|server| server.command.as_deref()),
                )
                .flat_map(|command| {
                    command.split(|c: char| c.is_whitespace() || "\"'`;|&()<>=/\\".contains(c))
                })
                .filter(|name| !name.is_empty())
                .map(str::to_lowercase)
                .collect(),
        };
        places.pointed_to = places.follow(tree);
        places
    }

    pub fn of(&self, file: &TreeFile) -> Vec<Place> {
        if file.text.is_none() {
            return vec![Place::Strings];
        }
        let mut places = vec![Place::AnyText];
        let extension = file.extension().unwrap_or_default();
        let is_script = self.scripts.contains(file.path.as_str())
            || file.mislabelled
            || self.run.contains(&file.name().to_lowercase());
        let instructions = self.is_instructions(file);
        if instructions {
            places.push(Place::Instructions);
        }
        if is_script {
            places.push(Place::Code);
        } else if is_config(&extension) {
            places.push(Place::Config);
        } else if is_document(&extension) {
            if !instructions {
                places.push(Place::Docs);
            }
        } else {
            places.push(Place::Loose);
        }
        // Its text is a document's, so nobody meant it to be read as it is.
        if file.kind != Kind::Text {
            places.push(Place::Strings);
        }
        places
    }

    fn is_instructions(&self, file: &TreeFile) -> bool {
        let path = file.path.as_str();
        if self.pointed_to.contains(path) {
            return true;
        }
        let written_for_ai = is_instruction_path(path)
            || (self.in_a_skill_folder(path) && !is_for_people(file.name()));
        let extension = file.extension();
        written_for_ai
            && !self.scripts.contains(path)
            && extension.is_none_or(|ext| is_document(&ext))
    }

    fn in_a_skill_folder(&self, path: &str) -> bool {
        let mut at = folder(path);
        loop {
            if self.skill_folders.contains(at) {
                return true;
            }
            if at.is_empty() {
                return false;
            }
            at = folder(at);
        }
    }

    /// Every file that instructions point to, the ones those point to, and so
    /// on: "Read references/steps.md" makes `references/steps.md` one.
    fn follow(&self, tree: &'a Tree) -> HashSet<&'a str> {
        // Files by name, as that's how they're pointed to.
        let mut named: std::collections::HashMap<String, Vec<&'a TreeFile>> =
            std::collections::HashMap::new();
        for file in tree.files.iter().filter(|f| f.text.is_some()) {
            if !self.scripts.contains(file.path.as_str()) {
                named
                    .entry(file.name().to_lowercase())
                    .or_default()
                    .push(file);
            }
        }
        let mut pointed_to = HashSet::new();
        let mut queue: Vec<&'a TreeFile> = tree
            .files
            .iter()
            .filter(|f| f.text.is_some() && self.is_instructions(f))
            .collect();
        while let Some(from) = queue.pop() {
            for name in names_in(from.text.as_deref().unwrap_or_default()) {
                // Taken out once found, so this ends.
                let Some(files) = named.remove(&name) else {
                    continue;
                };
                let (found, rest): (Vec<&TreeFile>, Vec<&TreeFile>) =
                    files.into_iter().partition(|file| {
                        // A README or licence is mentioned all the time. It
                        // counts when it's part of what's installed.
                        let near = folder(&from.path);
                        !is_for_people(file.name())
                            || near.is_empty()
                            || file.path.starts_with(&format!("{near}/"))
                    });
                if !rest.is_empty() {
                    named.insert(name, rest);
                }
                for file in found {
                    if pointed_to.insert(file.path.as_str()) {
                        queue.push(file);
                    }
                }
            }
        }
        pointed_to
    }
}

/// Words in `text` that could be file names, lower case, once each.
fn names_in(text: &str) -> HashSet<String> {
    static NAME: OnceLock<Regex> = OnceLock::new();
    NAME.get_or_init(|| Regex::new(r"[\w.-]*\.[\w-]+|\b[A-Z][A-Z_-]{2,}\b").expect("valid"))
        .find_iter(text)
        .map(|m| m.as_str().to_lowercase())
        .collect()
}

fn folder(path: &str) -> &str {
    path.rsplit_once('/').map_or("", |(folder, _)| folder)
}

/// Text formats people write documents in.
fn is_document(extension: &str) -> bool {
    matches!(
        extension,
        "md" | "mdc" | "mdx" | "markdown" | "txt" | "rst" | "adoc" | "org" | "html" | "htm"
    )
}

fn is_config(extension: &str) -> bool {
    matches!(
        extension,
        "json" | "jsonc" | "toml" | "yaml" | "yml" | "ini"
    )
}

/// Files in every repository, written for people.
fn is_for_people(name: &str) -> bool {
    let name = name.to_ascii_lowercase();
    let stem = name.split('.').next().unwrap_or(&name);
    matches!(
        stem,
        "readme"
            | "changelog"
            | "license"
            | "licence"
            | "copying"
            | "contributing"
            | "code_of_conduct"
            | "security"
            | "authors"
            | "notice"
    )
}

/// Whether a text file is something an AI tool loads as instructions (a
/// Skill, agent, command or rule), rather than documentation for people.
fn is_instruction_path(path: &str) -> bool {
    // Some file systems ignore case, so `skill.md` can be the Skill.
    let path = path.to_ascii_lowercase();
    let name = path.rsplit('/').next().unwrap_or(&path);
    matches!(name, "skill.md" | "agents.md" | "claude.md" | "gemini.md")
        || path.split('/').any(|part| {
            matches!(
                part,
                "skills"
                    | "agents"
                    | "commands"
                    | "prompts"
                    | "rules"
                    | "output-styles"
                    | ".claude"
                    | ".codex"
                    | ".opencode"
                    | ".agents"
                    | ".cursor"
            )
        })
}
