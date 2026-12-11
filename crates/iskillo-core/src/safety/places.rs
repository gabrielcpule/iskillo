//! What a file counts as for the rules: a script, instructions an AI tool
//! loads, documentation, settings, or anything else.
//!
//! What a file is called isn't enough. Everything in a Skill's folder is
//! installed and its AI tool can load it, and a Skill can point to any file,
//! so those count as instructions too.

use super::bytes::Kind;
use super::report::{Inventory, NotChecked, Reason};
use super::settings;
use super::tree::{Tree, TreeFile};
use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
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
    /// Whether anything runs a command at all.
    runs_commands: bool,
    /// Folders a manifest names for instructions.
    instruction_folders: Vec<String>,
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
            run: run_names(tree.declared()),
            runs_commands: tree.declared().commands().next().is_some(),
            instruction_folders: tree.declared().instruction_folders.clone(),
        };
        places.pointed_to = places.follow(tree);
        places
    }

    pub fn of(&self, file: &TreeFile) -> Vec<Place> {
        let is_run = is_run(&self.run, file);
        if file.text.is_none() {
            // What a hook or server runs is a script, whatever it is; and as
            // a command can name a file by a pattern, so is any file that
            // isn't text, once something runs commands.
            let run = (is_run || self.runs_commands).then_some(Place::Code);
            return [Place::Strings].into_iter().chain(run).collect();
        }
        let mut places = vec![Place::AnyText];
        let extension = file.extension().unwrap_or_default();
        let is_script = self.scripts.contains(file.path.as_str()) || file.mislabelled || is_run;
        let instructions = self.is_instructions(file);
        if instructions {
            places.push(Place::Instructions);
        }
        if is_script {
            places.push(Place::Code);
        }
        if is_config(&extension) {
            places.push(Place::Config);
        } else if is_document(&extension) {
            // Documentation stays that whatever its first line says.
            if !instructions {
                places.push(Place::Docs);
            }
        } else if !is_script {
            places.push(Place::Loose);
        }
        // Its text is a document's or an archive's, so nobody meant it to be
        // read as it is.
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
        let in_named_folder = self
            .instruction_folders
            .iter()
            .any(|folder| path == folder || path.starts_with(&format!("{folder}/")));
        let written_for_ai = is_instruction_path(path)
            || in_named_folder
            || (self.in_a_skill_folder(path) && !is_for_people(file.name()));
        let extension = file.extension();
        (written_for_ai && extension.is_none_or(|ext| is_document(&ext))) || is_codex_agent(path)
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
        // Files by name, as that's how they're pointed to. Ones written for
        // people are mentioned all the time, so they only count when they're
        // part of what's installed: in the same folder, or one in it.
        let mut named: HashMap<String, Vec<&'a TreeFile>> = HashMap::new();
        let mut for_people: HashMap<String, BTreeMap<&'a str, &'a TreeFile>> = HashMap::new();
        for file in tree.files.iter().filter(|f| f.text.is_some()) {
            let name = file.name().to_lowercase();
            if is_for_people(&name) {
                let by_path = for_people.entry(name).or_default();
                by_path.insert(file.path.as_str(), file);
            } else {
                named.entry(name).or_default().push(file);
            }
        }
        let mut pointed_to = HashSet::new();
        let mut queue: Vec<&'a TreeFile> = tree
            .files
            .iter()
            .filter(|f| f.text.is_some() && self.is_instructions(f))
            .collect();
        while let Some(from) = queue.pop() {
            let near = match folder(&from.path) {
                "" => String::new(),
                folder => format!("{folder}/"),
            };
            for name in names_in(from.text.as_deref().unwrap_or_default()) {
                // Taken out once found, so this ends, and takes no longer
                // than there are files.
                let mut found = named.remove(&name).unwrap_or_default();
                if let Some(by_path) = for_people.get_mut(&name) {
                    let paths: Vec<&str> = by_path
                        .range(near.as_str()..)
                        .take_while(|(path, _)| path.starts_with(&near))
                        .map(|(path, _)| *path)
                        .collect();
                    found.extend(paths.into_iter().filter_map(|path| by_path.remove(path)));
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

/// Names in the commands hooks and MCP Servers run, lower case.
fn run_names(declared: &settings::Declared) -> HashSet<String> {
    declared.commands().flat_map(settings::words).collect()
}

/// Whether one of those commands names this file.
fn is_run(run: &HashSet<String>, file: &TreeFile) -> bool {
    let name = file.name();
    let mut words = settings::words(name).peekable();
    words.peek().is_some() && words.all(|word| run.contains(&word))
}

/// Everything in `tree` that wasn't checked, or not for what it does, and
/// why: the files the tree couldn't read, settings that weren't understood,
/// and files that aren't programs and are run as one. Each file once.
pub(crate) fn not_checked(tree: &Tree) -> Vec<NotChecked> {
    let declared = tree.declared();
    let run = run_names(declared);
    let mut reasons: BTreeMap<String, Reason> = tree
        .not_checked()
        .into_iter()
        .map(|n| (n.file, n.reason))
        .collect();
    for file in &tree.files {
        if matches!(file.kind, Kind::Media | Kind::Document | Kind::PythonCache)
            && is_run(&run, file)
        {
            reasons.insert(file.path.clone(), Reason::Run);
        }
    }
    for file in &declared.unread {
        // A file that couldn't be read at all says so already.
        reasons.entry(file.clone()).or_insert(Reason::Settings);
    }
    reasons
        .into_iter()
        .map(|(file, reason)| NotChecked { file, reason })
        .collect()
}

/// Whether a file is writing for people or an AI tool, with nothing in it
/// that runs when it's loaded.
pub(crate) fn is_plain_writing(file: &TreeFile) -> bool {
    let is_writing = match file.extension() {
        Some(ext) => matches!(ext.as_str(), "md" | "mdc" | "markdown" | "txt"),
        None => is_for_people(file.name()),
    };
    // Claude Code runs !`command` when it loads a Skill or command.
    let runs = |text: &str| text.contains("!`") || text.contains("```!");
    is_writing && file.kind == Kind::Text && file.text.as_deref().is_some_and(|t| !runs(t))
}

/// Words in `text` that could be file names, lower case, once each.
pub(crate) fn names_in(text: &str) -> HashSet<String> {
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
pub(crate) fn is_instruction_path(path: &str) -> bool {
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

/// Whether a file is a Codex agent: a `.toml` file anywhere in a `.codex`
/// folder's `agents` folder, whose `developer_instructions` Codex loads
/// (`discover_agent_roles_in_dir` and `collect_agent_role_files` in
/// openai/codex `codex-rs/agent-roles/src/`, 114057a).
pub(crate) fn is_codex_agent(path: &str) -> bool {
    let path = path.to_ascii_lowercase();
    path.ends_with(".toml")
        && (path.starts_with(".codex/agents/") || path.contains("/.codex/agents/"))
}
