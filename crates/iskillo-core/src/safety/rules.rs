//! The rule scanner and combination rules, driven by the data files in
//! `crates/iskillo-core/rules/safety/` (design decision Q16).
//!
//! # Rule file format
//!
//! Each file holds `[[behaviour]]` tables; `combinations.toml` holds
//! `[[combination]]` tables. A Finding's severity comes from its behaviour,
//! never from an individual pattern, so one behaviour is rated one way
//! everywhere.
//!
//! `[[behaviour]]` keys:
//!
//! - `id`: stable name, unique across all files (`behaviour` in `--json`);
//! - `severity`: `high-risk`, `check-this`, `minor` or `info`;
//! - `title`, `explanation`: plain-language copy;
//! - `can_do` (optional): the "What it can do" line this Finding rates;
//! - `looks_in`: any of `code` (scripts and source files), `instructions`
//!   (Markdown an AI tool loads: `SKILL.md`, agents, commands, rules),
//!   `docs` (other Markdown, such as a README), `config` (JSON, TOML, YAML),
//!   `any-text`,
//!   `hook-commands` (each hook's command), `binaries` (each compiled
//!   program) and `license` (raised when the Source has no licence);
//! - `patterns`: regular expressions (Rust `regex` syntax) matched one line
//!   at a time; `unless` (optional): lines also matching one of these are
//!   skipped; `only_files` (optional): file names to look in.
//!
//! Matches of one behaviour in one file with the same title become one
//! Finding listing every line.
//!
//! `[[combination]]` keys: `id`, `severity`, `title`, `explanation`,
//! `can_do`, and `first` / `then`, two behaviour ids. A `first` Finding
//! connected to `then` Findings (same file and line, or the `first` hook's
//! command names the `then` file) is replaced, together with them, by one
//! Finding of the combination, at the `first` Finding's line, listing the
//! `then` lines as "also in".
//!
//! Copy can use the placeholders `{file}`, `{name}` (file name), `{host}`
//! (the first web address's host on the line) and, for hooks, `{when}`,
//! `{subject}`, `{sent}` and `{command}`.

use super::report::{Finding, HookEntry, Inventory, Location, Severity};
use super::tree::{Tree, TreeFile};
use regex::Regex;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::sync::OnceLock;

/// The built-in rule files, in the order their Findings are listed when
/// severities tie.
const RULE_FILES: &[(&str, &str)] = &[
    (
        "combinations.toml",
        include_str!("../../rules/safety/combinations.toml"),
    ),
    (
        "prompt-injection.toml",
        include_str!("../../rules/safety/prompt-injection.toml"),
    ),
    (
        "download-and-run.toml",
        include_str!("../../rules/safety/download-and-run.toml"),
    ),
    (
        "obfuscation.toml",
        include_str!("../../rules/safety/obfuscation.toml"),
    ),
    (
        "network.toml",
        include_str!("../../rules/safety/network.toml"),
    ),
    (
        "secrets.toml",
        include_str!("../../rules/safety/secrets.toml"),
    ),
    ("hooks.toml", include_str!("../../rules/safety/hooks.toml")),
    (
        "programs.toml",
        include_str!("../../rules/safety/programs.toml"),
    ),
    (
        "source.toml",
        include_str!("../../rules/safety/source.toml"),
    ),
    (
        "compatibility.toml",
        include_str!("../../rules/safety/compatibility.toml"),
    ),
];

/// Where a behaviour looks.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "kebab-case")]
enum Place {
    Code,
    Instructions,
    Docs,
    Config,
    AnyText,
    HookCommands,
    Binaries,
    License,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct RuleFile {
    #[serde(default)]
    behaviour: Vec<BehaviourDef>,
    #[serde(default)]
    combination: Vec<CombinationDef>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct BehaviourDef {
    id: String,
    severity: Severity,
    title: String,
    explanation: String,
    can_do: Option<String>,
    looks_in: Vec<Place>,
    #[serde(default)]
    patterns: Vec<String>,
    #[serde(default)]
    unless: Vec<String>,
    #[serde(default)]
    only_files: Vec<String>,
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CombinationDef {
    id: String,
    severity: Severity,
    first: String,
    then: String,
    title: String,
    explanation: String,
    can_do: Option<String>,
}

/// A behaviour with its patterns compiled.
struct Behaviour {
    def: BehaviourDef,
    patterns: Vec<Regex>,
    unless: Vec<Regex>,
}

/// Every built-in rule, loaded and checked once.
pub(crate) struct RuleSet {
    behaviours: Vec<Behaviour>,
    combinations: Vec<CombinationDef>,
    /// Behaviour and combination ids in listing order.
    order: Vec<String>,
}

/// Copy for one behaviour or combination.
pub(crate) struct Copy<'a> {
    pub severity: Severity,
    pub title: &'a str,
    pub explanation: &'a str,
    pub can_do: Option<&'a str>,
}

impl RuleSet {
    pub fn builtin() -> &'static RuleSet {
        static RULES: OnceLock<RuleSet> = OnceLock::new();
        RULES.get_or_init(|| {
            RuleSet::load(RULE_FILES).unwrap_or_else(|e| panic!("built-in Safety Check rules: {e}"))
        })
    }

    fn load(files: &[(&str, &str)]) -> Result<RuleSet, String> {
        let mut behaviours = Vec::new();
        let mut combinations = Vec::new();
        let mut order: Vec<String> = Vec::new();
        for (name, text) in files {
            let file: RuleFile = toml::from_str(text).map_err(|e| format!("{name}: {e}"))?;
            for combination in file.combination {
                order.push(combination.id.clone());
                combinations.push(combination);
            }
            for def in file.behaviour {
                let compile = |patterns: &[String]| -> Result<Vec<Regex>, String> {
                    patterns
                        .iter()
                        .map(|p| Regex::new(p).map_err(|e| format!("{name}: {}: {e}", def.id)))
                        .collect()
                };
                let patterns = compile(&def.patterns)?;
                let unless = compile(&def.unless)?;
                let needs_patterns = def
                    .looks_in
                    .iter()
                    .any(|p| !matches!(p, Place::Binaries | Place::License));
                if needs_patterns && patterns.is_empty() {
                    return Err(format!("{name}: {} has no patterns", def.id));
                }
                order.push(def.id.clone());
                behaviours.push(Behaviour {
                    def,
                    patterns,
                    unless,
                });
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for id in &order {
            if !seen.insert(id) {
                return Err(format!("{id} is defined twice"));
            }
        }
        for combination in &combinations {
            for part in [&combination.first, &combination.then] {
                if !behaviours.iter().any(|b| &b.def.id == part) {
                    return Err(format!("{}: unknown behaviour {part}", combination.id));
                }
            }
        }
        Ok(RuleSet {
            behaviours,
            combinations,
            order,
        })
    }

    /// The copy and severity for a behaviour or combination id.
    pub fn copy(&self, id: &str) -> Option<Copy<'_>> {
        if let Some(b) = self.behaviours.iter().find(|b| b.def.id == id) {
            return Some(Copy {
                severity: b.def.severity,
                title: &b.def.title,
                explanation: &b.def.explanation,
                can_do: b.def.can_do.as_deref(),
            });
        }
        self.combinations.iter().find(|c| c.id == id).map(|c| Copy {
            severity: c.severity,
            title: &c.title,
            explanation: &c.explanation,
            can_do: c.can_do.as_deref(),
        })
    }

    /// Where `id` sits in listing order.
    pub fn rank(&self, id: &str) -> usize {
        self.order
            .iter()
            .position(|o| o == id)
            .unwrap_or(usize::MAX)
    }
}

/// A Finding before ids are given out, with the values its copy uses.
#[derive(Debug, Clone)]
pub(crate) struct Raw {
    pub behaviour: String,
    pub location: Option<Location>,
    pub also_in: Vec<Location>,
    pub vars: BTreeMap<&'static str, String>,
    /// The hook command, for hooks: used to connect combinations.
    pub command: Option<String>,
}

impl Raw {
    pub fn title(&self, rules: &RuleSet) -> String {
        rules
            .copy(&self.behaviour)
            .map(|c| render(c.title, &self.vars))
            .unwrap_or_default()
    }
}

/// Scans the tree, the inventory's hooks and binaries, and the licence.
pub(crate) fn scan(
    rules: &RuleSet,
    tree: &Tree,
    inventory: &Inventory,
    has_license: bool,
) -> Vec<Raw> {
    let mut raws = Vec::new();
    for file in &tree.files {
        if file.text.is_none() {
            continue;
        }
        let places = places(file, inventory);
        for behaviour in &rules.behaviours {
            let def = &behaviour.def;
            if !def.looks_in.iter().any(|p| places.contains(p)) {
                continue;
            }
            if !def.only_files.is_empty() && !def.only_files.iter().any(|n| n == file.name()) {
                continue;
            }
            for (number, line) in file.lines() {
                if behaviour.matches(line) {
                    raws.push(Raw {
                        behaviour: def.id.clone(),
                        location: Some(location(&file.path, Some(number), Some(line))),
                        also_in: Vec::new(),
                        vars: file_vars(&file.path, line),
                        command: None,
                    });
                }
            }
        }
    }
    for hook in &inventory.hooks {
        for behaviour in rules.behaviours_in(Place::HookCommands) {
            if behaviour.matches(&hook.command) {
                let mut vars = file_vars(&hook.file, &hook.command);
                vars.extend(hook_vars(hook));
                raws.push(Raw {
                    behaviour: behaviour.def.id.clone(),
                    location: Some(location(&hook.file, Some(hook.line), Some(&hook.command))),
                    also_in: Vec::new(),
                    vars,
                    command: Some(hook.command.clone()),
                });
            }
        }
    }
    for binary in &inventory.binaries {
        for behaviour in rules.behaviours_in(Place::Binaries) {
            raws.push(Raw {
                behaviour: behaviour.def.id.clone(),
                location: Some(location(binary, None, None)),
                also_in: Vec::new(),
                vars: file_vars(binary, ""),
                command: None,
            });
        }
    }
    if !has_license {
        for behaviour in rules.behaviours_in(Place::License) {
            raws.push(Raw {
                behaviour: behaviour.def.id.clone(),
                location: None,
                also_in: Vec::new(),
                vars: BTreeMap::new(),
                command: None,
            });
        }
    }
    merge(rules, raws)
}

impl RuleSet {
    fn behaviours_in(&self, place: Place) -> impl Iterator<Item = &Behaviour> {
        self.behaviours
            .iter()
            .filter(move |b| b.def.looks_in.contains(&place))
    }
}

impl Behaviour {
    fn matches(&self, line: &str) -> bool {
        self.patterns.iter().any(|p| p.is_match(line))
            && !self.unless.iter().any(|u| u.is_match(line))
    }
}

/// Which places a text file counts as.
fn places(file: &TreeFile, inventory: &Inventory) -> Vec<Place> {
    let mut places = vec![Place::AnyText];
    let extension = file.extension().unwrap_or_default();
    if matches!(extension.as_str(), "md" | "mdc" | "markdown" | "txt") {
        places.push(if is_instructions(&file.path) {
            Place::Instructions
        } else {
            Place::Docs
        });
    }
    if matches!(
        extension.as_str(),
        "json" | "jsonc" | "toml" | "yaml" | "yml" | "ini"
    ) {
        places.push(Place::Config);
    }
    if inventory.scripts.contains(&file.path) {
        places.push(Place::Code);
    }
    places
}

/// Whether a text file is something an AI tool loads as instructions (a
/// Skill, agent, command or rule), rather than documentation for people.
fn is_instructions(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    matches!(name, "SKILL.md" | "AGENTS.md" | "CLAUDE.md" | "GEMINI.md")
        || path.split('/').any(|part| {
            matches!(
                part,
                "skills" | "agents" | "commands" | "prompts" | "rules" | ".claude" | ".cursor"
            )
        })
}

/// Merges matches of one behaviour in one file that read the same.
fn merge(rules: &RuleSet, raws: Vec<Raw>) -> Vec<Raw> {
    let mut merged: Vec<Raw> = Vec::new();
    for raw in raws {
        let file = raw.location.as_ref().map(|l| l.file.clone());
        let title = raw.title(rules);
        let existing = merged.iter_mut().find(|m| {
            m.behaviour == raw.behaviour
                && m.location.as_ref().map(|l| &l.file) == file.as_ref()
                && m.title(rules) == title
        });
        match existing {
            Some(existing) => {
                let same_spot = existing.location == raw.location
                    || existing
                        .also_in
                        .iter()
                        .any(|l| Some(l) == raw.location.as_ref());
                if !same_spot && let Some(location) = raw.location {
                    existing.also_in.push(location);
                }
                if existing.command.is_none() {
                    existing.command = raw.command;
                    existing.vars.extend(raw.vars);
                }
            }
            None => merged.push(raw),
        }
    }
    merged
}

/// Applies the combination rules: connected Findings become one.
pub(crate) fn combine(rules: &RuleSet, mut raws: Vec<Raw>) -> Vec<Raw> {
    for combination in &rules.combinations {
        let mut consumed = vec![false; raws.len()];
        let mut combined = Vec::new();
        for (i, first) in raws.iter().enumerate() {
            if first.behaviour != combination.first {
                continue;
            }
            let connected: Vec<usize> = raws
                .iter()
                .enumerate()
                .filter(|(_, then)| then.behaviour == combination.then && connects(first, then))
                .map(|(j, _)| j)
                .collect();
            let Some(&lead) = connected.first() else {
                continue;
            };
            let mut vars = raws[lead].vars.clone();
            vars.extend(
                first
                    .vars
                    .iter()
                    .filter(|(k, _)| !matches!(**k, "host" | "name" | "file"))
                    .map(|(k, v)| (*k, v.clone())),
            );
            let mut also_in: Vec<Location> = Vec::new();
            for &j in &connected {
                consumed[j] = true;
                for location in raws[j].location.iter().chain(raws[j].also_in.iter()) {
                    if Some(location) != first.location.as_ref() && !also_in.contains(location) {
                        also_in.push(location.clone());
                    }
                }
            }
            if raws[lead].location == first.location {
                vars.insert("name", "the command".to_string());
            }
            consumed[i] = true;
            combined.push(Raw {
                behaviour: combination.id.clone(),
                location: first.location.clone(),
                also_in,
                vars,
                command: first.command.clone(),
            });
        }
        raws = raws
            .into_iter()
            .zip(consumed)
            .filter(|(_, gone)| !gone)
            .map(|(raw, _)| raw)
            .chain(combined)
            .collect();
    }
    raws
}

/// Whether `then` is part of what the `first` hook does: on the same line,
/// or in a file its command names.
fn connects(first: &Raw, then: &Raw) -> bool {
    let (Some(at), Some(there)) = (&first.location, &then.location) else {
        return false;
    };
    if at.file == there.file && at.line == there.line {
        return true;
    }
    let Some(command) = &first.command else {
        return false;
    };
    let name = there.file.rsplit('/').next().unwrap_or(&there.file);
    command.contains(&there.file) || (name.contains('.') && command.contains(name))
}

/// Turns Raw matches into Findings: severities from the rules, copy
/// rendered, most severe first, ids in that order.
pub(crate) fn findings(
    rules: &RuleSet,
    raws: Vec<Raw>,
) -> Vec<(Finding, BTreeMap<&'static str, String>)> {
    let mut findings: Vec<(Finding, BTreeMap<&'static str, String>)> = raws
        .into_iter()
        .filter_map(|raw| {
            let copy = rules.copy(&raw.behaviour)?;
            Some((
                Finding {
                    id: String::new(),
                    behaviour: raw.behaviour.clone(),
                    severity: copy.severity,
                    title: render(copy.title, &raw.vars),
                    explanation: render(copy.explanation, &raw.vars),
                    location: raw.location,
                    also_in: raw.also_in,
                },
                raw.vars,
            ))
        })
        .collect();
    findings.sort_by(|(a, _), (b, _)| {
        b.severity
            .cmp(&a.severity)
            .then_with(|| rules.rank(&a.behaviour).cmp(&rules.rank(&b.behaviour)))
            .then_with(|| a.location.cmp(&b.location))
    });
    for (n, (finding, _)) in findings.iter_mut().enumerate() {
        finding.id = format!("f{}", n + 1);
    }
    findings
}

/// Fills `{placeholders}` from `vars`.
pub(crate) fn render(template: &str, vars: &BTreeMap<&'static str, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        match after.find('}') {
            Some(end) if after[..end].chars().all(|c| c.is_ascii_lowercase()) => {
                let key = &after[..end];
                out.push_str(&vars.get(key).cloned().unwrap_or_else(|| fallback(key)));
                rest = &after[end + 1..];
            }
            _ => {
                out.push('{');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn fallback(key: &str) -> String {
    match key {
        "host" => "a server on the internet",
        "name" | "file" => "a file",
        "when" => "by itself",
        "subject" => "what your AI tool does",
        "sent" => "details",
        "command" => "a command",
        _ => "",
    }
    .to_string()
}

fn location(file: &str, line: Option<usize>, snippet: Option<&str>) -> Location {
    Location {
        file: file.to_string(),
        line,
        snippet: snippet.map(|s| {
            let s = s.trim();
            if s.chars().count() > 200 {
                format!("{}…", s.chars().take(200).collect::<String>())
            } else {
                s.to_string()
            }
        }),
    }
}

fn file_vars(file: &str, line: &str) -> BTreeMap<&'static str, String> {
    let mut vars = BTreeMap::new();
    vars.insert("file", file.to_string());
    vars.insert("name", file.rsplit('/').next().unwrap_or(file).to_string());
    if let Some(host) = host(line) {
        vars.insert("host", host);
    }
    vars
}

/// The host of the first web address in `text`, without the user name or
/// token some addresses carry before an `@`.
fn host(text: &str) -> Option<String> {
    static URL: OnceLock<Regex> = OnceLock::new();
    URL.get_or_init(|| {
        Regex::new(r"(?i)\bhttps?://(?:[^\s/?#<>`'\x22]*@)?([a-z0-9.-]+)").expect("valid")
    })
    .captures(text)
    .map(|c| c[1].trim_end_matches('.').to_lowercase())
}

/// Plain words for when a hook runs and what it sees.
fn hook_vars(hook: &HookEntry) -> BTreeMap<&'static str, String> {
    let shell = hook
        .matcher
        .as_deref()
        .is_some_and(|m| m.split('|').any(|part| part.trim() == "Bash"));
    let tool = |when: &str| match (&hook.matcher, shell) {
        (_, true) => format!("{when} every shell command your AI tool runs"),
        (Some(matcher), false) if matcher != "*" => format!("{when} your AI tool uses {matcher}"),
        _ => format!("{when} every tool your AI tool uses"),
    };
    let when = match hook.event.as_str() {
        "PreToolUse" => tool("before"),
        "PostToolUse" => tool("after"),
        "UserPromptSubmit" => "every time you send a prompt".to_string(),
        "SessionStart" => "when a session starts".to_string(),
        "SessionEnd" => "when a session ends".to_string(),
        "Stop" => "when your AI tool finishes answering".to_string(),
        "SubagentStop" => "when a subagent finishes".to_string(),
        "Notification" => "when your AI tool sends a notification".to_string(),
        "PreCompact" => "before the conversation is compacted".to_string(),
        other => format!("on {other}"),
    };
    let (subject, sent) = match hook.event.as_str() {
        "PreToolUse" | "PostToolUse" if shell => {
            ("every shell command your AI tool runs", "commands")
        }
        "PreToolUse" | "PostToolUse" => ("every tool call your AI tool makes", "tool calls"),
        "UserPromptSubmit" => ("every prompt you type", "prompts"),
        _ => ("details of your session", "session details"),
    };
    let command = if hook.command.chars().count() > 80 {
        format!("{}…", hook.command.chars().take(80).collect::<String>())
    } else {
        hook.command.clone()
    };
    BTreeMap::from([
        ("when", when),
        ("subject", subject.to_string()),
        ("sent", sent.to_string()),
        ("command", command),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_built_in_rule_files_load() {
        let rules = RuleSet::load(RULE_FILES).expect("valid rule files");
        assert!(rules.behaviours.len() >= 10);
    }

    #[test]
    fn a_behaviour_defined_twice_is_refused() {
        let file = r#"
[[behaviour]]
id = "x"
severity = "minor"
title = "t"
explanation = "e"
looks_in = ["license"]
"#;
        let error = RuleSet::load(&[("a.toml", file), ("b.toml", file)])
            .err()
            .expect("refused");
        assert!(error.contains("defined twice"), "{error}");
    }
}
