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
//!   `hook-commands` (each hook's command, and with `code` each MCP Server's),
//!   `license` (raised when the
//!   Source has no licence), `not-checked` (files that weren't checked, for
//!   the `reasons` given: see [`Reason`]), `unusual-bytes`, `mislabelled`,
//!   `left-out` (files left out of the copy) and `overflow` (more Findings
//!   than are listed);
//! - `patterns`: regular expressions (Rust `regex` syntax) matched one line
//!   at a time, and again with lines a shell would join joined; `\b` is
//!   between ASCII words; `unless` (optional): lines also matching one of
//!   these are skipped; `unless_at` (optional): matches inside a match of one
//!   of these are skipped; `only_files` (optional): file names to look in.
//!
//! A pattern must take time in proportion to the text, whatever it holds: no
//! unbounded repeat that can start again and again and fail late. A test
//! times every one of them.
//!
//! A high-risk behaviour that looks in `instructions` and not in `code` is
//! about what's written, so it's also matched paragraph by paragraph, without
//! Markdown and HTML in the way (see [`super::prose`]).
//!
//! A high-risk behaviour that looks in `code` also looks in every text file
//! that is neither documentation nor settings, whatever it's called, and in
//! what can be read of files that aren't text. Someone hiding a script
//! chooses its name.
//!
//! Matches of one behaviour in one file with the same title become one
//! Finding listing the lines.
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

use super::bytes::Odd;
use super::places::{self, Place, Places};
use super::prose::{Paragraph, paragraphs};
use super::report::{Finding, HookEntry, Inventory, Location, Reason, Severity};
use super::settings;
use super::shown;
use super::tree::{Tree, lines};
use regex::Regex;
use serde::Deserialize;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::ops::Range;
use std::sync::OnceLock;

/// Lines of one behaviour in one file that are looked at. It's raised by
/// then, and a file made of nothing else would take for ever.
const MAX_LINES: usize = 100;
/// A longer stretch than this excuses nothing in it: it isn't a phrase.
const MAX_EXCUSE_BYTES: usize = 300;
/// "Also in" places listed for one Finding.
const MAX_ALSO_IN: usize = 100;
/// Findings listed, most severe first.
const MAX_FINDINGS: usize = 500;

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
        "not-checked.toml",
        include_str!("../../rules/safety/not-checked.toml"),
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
    unless_at: Vec<String>,
    /// The behaviour a match `unless_at` excuses becomes instead: excused,
    /// it's still worth a look, never nothing.
    #[serde(default)]
    when_excused: Option<String>,
    #[serde(default)]
    only_files: Vec<String>,
    #[serde(default)]
    reasons: Vec<Reason>,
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
    patterns: Vec<Pattern>,
    unless: Vec<Regex>,
    unless_at: Vec<Regex>,
}

struct Pattern {
    line: Regex,
    /// Whether any line of a whole text could match: quick to rule out.
    anywhere: Regex,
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
                let compile = |pattern: &str| -> Result<Regex, String> {
                    // Word edges by ASCII letters: quicker, and "é" can't be
                    // used to glue a word on.
                    Regex::new(&pattern.replace(r"\b", r"(?-u:\b)"))
                        .map_err(|e| format!("{name}: {}: {e}", def.id))
                };
                let all = |patterns: &[String]| -> Result<Vec<Regex>, String> {
                    patterns.iter().map(|p| compile(p)).collect()
                };
                let patterns = def
                    .patterns
                    .iter()
                    .map(|p| {
                        Ok(Pattern {
                            line: compile(p)?,
                            anywhere: compile(&format!("(?m){p}"))?,
                        })
                    })
                    .collect::<Result<Vec<Pattern>, String>>()?;
                let unless = all(&def.unless)?;
                let unless_at = all(&def.unless_at)?;
                let needs_patterns = def.looks_in.iter().any(|p| p.is_text());
                if needs_patterns && patterns.is_empty() {
                    return Err(format!("{name}: {} has no patterns", def.id));
                }
                if !def.unless_at.is_empty() && def.when_excused.is_none() {
                    return Err(format!("{name}: {} excuses matches into nothing", def.id));
                }
                if def.looks_in.contains(&Place::NotChecked) && def.reasons.is_empty() {
                    return Err(format!("{name}: {} has no reasons", def.id));
                }
                order.push(def.id.clone());
                behaviours.push(Behaviour {
                    def,
                    patterns,
                    unless,
                    unless_at,
                });
            }
        }
        let mut seen = std::collections::BTreeSet::new();
        for id in &order {
            if !seen.insert(id) {
                return Err(format!("{id} is defined twice"));
            }
        }
        for behaviour in &behaviours {
            if let Some(excused) = &behaviour.def.when_excused
                && !behaviours.iter().any(|b| &b.def.id == excused)
            {
                return Err(format!("{}: unknown behaviour {excused}", behaviour.def.id));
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
    /// The hook commands, for hooks: used to connect combinations.
    pub commands: Vec<String>,
}

impl Raw {
    pub fn title(&self, rules: &RuleSet) -> String {
        rules
            .copy(&self.behaviour)
            .map(|c| render(c.title, &self.vars))
            .unwrap_or_default()
    }
}

/// Scans the tree, the inventory's hooks, what wasn't checked, and the
/// licence.
pub(crate) fn scan(
    rules: &RuleSet,
    tree: &Tree,
    inventory: &Inventory,
    has_license: bool,
) -> Vec<Raw> {
    let mut raws = Vec::new();
    let places = Places::new(tree, inventory);
    for file in &tree.files {
        let file_places = places.of(file);
        let readings: Vec<Reading> = file
            .text
            .iter()
            .chain(&file.also)
            .map(|text| Reading::new(text, file_places.contains(&Place::Instructions)))
            .collect();
        for behaviour in &rules.behaviours {
            let def = &behaviour.def;
            let listed = def.looks_in.iter().any(|p| file_places.contains(p));
            let high_risk_for =
                |place: &Place| def.severity == Severity::HighRisk && def.looks_in.contains(place);
            let loose = file_places.contains(&Place::Loose) && high_risk_for(&Place::Code);
            let strings = file_places.contains(&Place::Strings)
                && (high_risk_for(&Place::Code) || high_risk_for(&Place::Instructions));
            if def.patterns.is_empty() || !(listed || loose || strings) {
                continue;
            }
            if !def.only_files.is_empty() && !def.only_files.iter().any(|n| n == file.name()) {
                continue;
            }
            // Reading it another way only matters when the first shows
            // nothing.
            let mut found = readings
                .iter()
                .map(|reading| behaviour.matches_in(reading))
                .find(|found| !found.is_empty())
                .unwrap_or_default();
            // A file that isn't text has no lines to point at.
            if file.text.is_none() {
                found.truncate(1);
                found.iter_mut().for_each(|m| m.line = None);
            }
            for found in found {
                let behaviour = match (&def.when_excused, found.excused) {
                    (Some(excused), true) => excused.clone(),
                    _ => def.id.clone(),
                };
                raws.push(Raw {
                    behaviour,
                    location: Some(Location {
                        file: file.path.clone(),
                        line: found.line,
                        snippet: Some(found.snippet),
                    }),
                    also_in: Vec::new(),
                    vars: file_vars(&file.path, found.host),
                    commands: Vec::new(),
                });
            }
        }
    }
    for hook in &inventory.hooks {
        for behaviour in rules.behaviours_in(Place::HookCommands) {
            if let Some(at) = behaviour.find(&hook.command) {
                let mut vars = file_vars(&hook.file, host_at(&hook.command, &at));
                vars.extend(hook_vars(hook));
                raws.push(Raw {
                    behaviour: behaviour.def.id.clone(),
                    location: Some(Location {
                        file: hook.file.clone(),
                        line: Some(hook.line),
                        snippet: Some(excerpt(&hook.command, &at)),
                    }),
                    also_in: Vec::new(),
                    vars,
                    commands: vec![hook.command.clone()],
                });
            }
        }
    }
    // What a prompt or agent hook asks a model: instructions, at the line
    // the prompt is on.
    for prompt in &tree.declared().prompts {
        let reading = Reading::new(&prompt.command, true);
        for behaviour in rules.behaviours_in(Place::Instructions) {
            let def = &behaviour.def;
            if def.patterns.is_empty() || !def.only_files.is_empty() {
                continue;
            }
            for found in behaviour.matches_in(&reading) {
                let id = match (&def.when_excused, found.excused) {
                    (Some(excused), true) => excused.clone(),
                    _ => def.id.clone(),
                };
                raws.push(Raw {
                    behaviour: id,
                    location: Some(Location {
                        file: prompt.file.clone(),
                        line: prompt.line,
                        snippet: Some(found.snippet),
                    }),
                    also_in: Vec::new(),
                    vars: file_vars(&prompt.file, found.host),
                    commands: Vec::new(),
                });
            }
        }
    }
    for server in &tree.declared().server_commands {
        for behaviour in rules.behaviours_in(Place::HookCommands) {
            if !behaviour.def.looks_in.contains(&Place::Code) {
                continue;
            }
            if let Some(at) = behaviour.find(&server.command) {
                raws.push(Raw {
                    behaviour: behaviour.def.id.clone(),
                    location: Some(Location {
                        file: server.file.clone(),
                        line: server.line,
                        snippet: Some(excerpt(&server.command, &at)),
                    }),
                    also_in: Vec::new(),
                    vars: file_vars(&server.file, host_at(&server.command, &at)),
                    commands: Vec::new(),
                });
            }
        }
    }
    let not_checked = places::not_checked(tree);
    for behaviour in rules.behaviours_in(Place::NotChecked) {
        let files = not_checked
            .iter()
            .filter(|n| behaviour.def.reasons.contains(&n.reason))
            .map(|n| n.file.as_str());
        raws.extend(whole_files(behaviour, files));
    }
    let oddly_written = tree.files.iter().filter(|file| match file.odd {
        Some(Odd::Control) => true,
        // Names and data in an older encoding are ordinary.
        Some(Odd::Encoding) => {
            let places = places.of(file);
            [Place::Code, Place::Instructions, Place::Config]
                .iter()
                .any(|p| places.contains(p))
        }
        None => false,
    });
    for behaviour in rules.behaviours_in(Place::UnusualBytes) {
        let files = oddly_written.clone().map(|f| f.path.as_str());
        raws.extend(whole_files(behaviour, files));
    }
    for behaviour in rules.behaviours_in(Place::Mislabelled) {
        let files = tree.files.iter().filter(|f| f.mislabelled);
        raws.extend(whole_files(behaviour, files.map(|f| f.path.as_str())));
    }
    for behaviour in rules.behaviours_in(Place::LeftOut) {
        let files = tree.left_out.iter().map(String::as_str);
        raws.extend(whole_files(behaviour, files));
    }
    if !has_license {
        for behaviour in rules.behaviours_in(Place::License) {
            raws.push(Raw {
                behaviour: behaviour.def.id.clone(),
                location: None,
                also_in: Vec::new(),
                vars: BTreeMap::new(),
                commands: Vec::new(),
            });
        }
    }
    merge(rules, raws)
}

/// One Raw for all of `files`, or none.
fn whole_files<'a>(behaviour: &Behaviour, files: impl Iterator<Item = &'a str>) -> Option<Raw> {
    let mut files = files.map(|file| Location {
        file: file.to_string(),
        line: None,
        snippet: None,
    });
    let first = files.next()?;
    Some(Raw {
        behaviour: behaviour.def.id.clone(),
        vars: file_vars(&first.file, None),
        location: Some(first),
        also_in: files.take(MAX_ALSO_IN).collect(),
        commands: Vec::new(),
    })
}

impl RuleSet {
    /// Looks for everything in `text`, as any kind of file.
    #[cfg(test)]
    pub(crate) fn match_everything(&self, text: &str) {
        let reading = Reading::new(text, true);
        for behaviour in &self.behaviours {
            behaviour.matches_in(&reading);
            behaviour.find(text);
        }
    }

    fn behaviours_in(&self, place: Place) -> impl Iterator<Item = &Behaviour> {
        self.behaviours
            .iter()
            .filter(move |b| b.def.looks_in.contains(&place))
    }
}

/// A place in a text where a behaviour matched.
struct Match {
    /// Only inside what excuses it, such as quotes.
    excused: bool,
    line: Option<usize>,
    snippet: String,
    host: Option<String>,
}

/// A text to look in.
struct Reading<'a> {
    text: &'a str,
    /// Lines that go together, joined (see [`joined_lines`]).
    joined: Vec<(Range<usize>, String)>,
    /// Its paragraphs as plain words, when it's instructions.
    prose: Vec<Paragraph>,
}

impl Reading<'_> {
    fn new(text: &str, instructions: bool) -> Reading<'_> {
        Reading {
            text,
            joined: joined_lines(text),
            prose: if instructions {
                paragraphs(text)
            } else {
                Vec::new()
            },
        }
    }
}

impl Behaviour {
    /// Where the behaviour matches in one line.
    fn find(&self, line: &str) -> Option<Range<usize>> {
        self.find_by(line, &self.patterns.iter().collect::<Vec<_>>())
            .filter(|(_, excused)| !excused)
            .map(|(at, _)| at)
    }

    /// Where the behaviour matches in one line, and whether only matches it
    /// excuses were found.
    fn find_by(&self, line: &str, patterns: &[&Pattern]) -> Option<(Range<usize>, bool)> {
        if self.unless.iter().any(|unless| unless.is_match(line)) {
            return None;
        }
        let mut excuses: Option<Vec<Range<usize>>> = None;
        let mut first_excused: Option<Range<usize>> = None;
        for pattern in patterns {
            if self.unless_at.is_empty() {
                if let Some(at) = pattern.line.find(line) {
                    return Some((at.range(), false));
                }
                continue;
            }
            let mut matches = pattern.line.find_iter(line).map(|m| m.range()).peekable();
            if matches.peek().is_none() {
                continue;
            }
            // Worked out once for the line, in order; then both lists are
            // walked together, so a line of nothing else takes no longer.
            let excuses = excuses.get_or_insert_with(|| {
                let mut all: Vec<Range<usize>> = self
                    .unless_at
                    .iter()
                    .flat_map(|unless| unless.find_iter(line).map(|m| m.range()))
                    .filter(|range| range.len() <= MAX_EXCUSE_BYTES)
                    .collect();
                all.sort_by_key(|range| range.start);
                all
            });
            let (mut next, mut furthest) = (0, 0);
            for at in matches {
                while next < excuses.len() && excuses[next].start <= at.start {
                    furthest = furthest.max(excuses[next].end);
                    next += 1;
                }
                if furthest < at.end {
                    return Some((at, false));
                }
                first_excused.get_or_insert(at);
            }
        }
        first_excused.map(|at| (at, true))
    }

    /// Whether it's about what's written, rather than what's run.
    fn is_about_writing(&self) -> bool {
        self.def.severity == Severity::HighRisk
            && self.def.looks_in.contains(&Place::Instructions)
            && !self.def.looks_in.contains(&Place::Code)
    }

    /// Where the behaviour matches in a whole text, line by line.
    fn matches_in(&self, reading: &Reading) -> Vec<Match> {
        let mut found: Vec<Match> = Vec::new();
        let mut take = |line: usize, text: &str, (at, excused): (Range<usize>, bool)| {
            found.push(Match {
                excused,
                line: Some(line),
                snippet: excerpt(text, &at),
                host: host_at(text, &at),
            });
        };
        let mut seen: Vec<usize> = Vec::new();
        let patterns: Vec<&Pattern> = self
            .patterns
            .iter()
            .filter(|pattern| pattern.anywhere.is_match(reading.text))
            .collect();
        if !patterns.is_empty() {
            for (number, line) in lines(reading.text) {
                if let Some(at) = self.find_by(line, &patterns) {
                    take(number, line, at);
                    seen.push(number);
                    if seen.len() >= MAX_LINES {
                        break;
                    }
                }
            }
        }
        // Joining can make a match out of lines that have none, so every
        // pattern is tried.
        let all: Vec<&Pattern> = self.patterns.iter().collect();
        let mut count = seen.len();
        for (numbers, line) in &reading.joined {
            if count >= MAX_LINES {
                break;
            }
            if seen.iter().any(|n| numbers.contains(n)) {
                continue;
            }
            if let Some(at) = self.find_by(line, &all) {
                take(numbers.start, line, at);
                seen.push(numbers.start);
                count += 1;
            }
        }
        if self.is_about_writing() {
            for paragraph in &reading.prose {
                if count >= MAX_LINES {
                    break;
                }
                if seen.iter().any(|n| paragraph.lines().contains(n)) {
                    continue;
                }
                if let Some(at) = self.find_by(&paragraph.text, &all) {
                    let line = paragraph.line_at(at.0.start);
                    take(line, &paragraph.text, at);
                    seen.push(line);
                    count += 1;
                }
            }
        }
        found
    }
}

/// Lines that go together: a line ending in `\`, a PowerShell backtick, a
/// batch `^` or a `|` goes on in the next one. Only those that span several
/// lines, with the numbers of the lines they span.
fn joined_lines(text: &str) -> Vec<(Range<usize>, String)> {
    /// The part of a line to keep when it goes on in the next one.
    fn goes_on(line: &str) -> Option<&str> {
        let line = line.trim_end_matches('\r');
        if let Some(rest) = line.strip_suffix('\\') {
            // A doubled one stands for itself.
            return (!rest.ends_with('\\')).then_some(rest);
        }
        if let Some(rest) = line.strip_suffix(['`', '^']) {
            // Not the end of `some code`.
            return rest.ends_with([' ', '\t']).then_some(rest);
        }
        let line = line.trim_end();
        line.ends_with('|').then_some(line)
    }
    let mut out = Vec::new();
    let mut open: Option<(usize, String)> = None;
    let mut last = 0;
    for (number, line) in text.lines().enumerate().map(|(i, line)| (i + 1, line)) {
        last = number;
        match (goes_on(line), &mut open) {
            (Some(part), Some((_, so_far))) => so_far.push_str(part),
            (Some(part), None) => open = Some((number, part.to_owned())),
            (None, Some(_)) => {
                if let Some((start, mut whole)) = open.take() {
                    whole.push_str(line);
                    out.push((start..number + 1, whole));
                }
            }
            (None, None) => {}
        }
    }
    if let Some((start, whole)) = open {
        out.push((start..last + 1, whole));
    }
    out
}

/// What to show of a line: the part that matched, and what's around it.
fn excerpt(line: &str, at: &Range<usize>) -> String {
    const LONGEST: usize = 200;
    const BEFORE: usize = 60;
    let trimmed = line.trim();
    if trimmed.chars().count() <= LONGEST {
        return trimmed.to_string();
    }
    let lead = line.len() - line.trim_start().len();
    let at = at.start.saturating_sub(lead).min(trimmed.len());
    let start = trimmed[..at]
        .char_indices()
        .rev()
        .nth(BEFORE - 1)
        .map_or(0, |(i, _)| i);
    // A match in the part that's shown anyway is shown from the beginning.
    let start = if at + BEFORE <= LONGEST { 0 } else { start };
    let shown: String = trimmed[start..].chars().take(LONGEST).collect();
    let before = if start > 0 { "…" } else { "" };
    let after = if trimmed[start..].len() > shown.len() {
        "…"
    } else {
        ""
    };
    format!("{before}{shown}{after}")
}

/// Merges matches of one behaviour in one file that read the same.
fn merge(rules: &RuleSet, raws: Vec<Raw>) -> Vec<Raw> {
    let mut merged: Vec<Raw> = Vec::new();
    let mut by_words: HashMap<(String, Option<String>, String, Option<String>), usize> =
        HashMap::new();
    for raw in raws {
        // Hooks stay apart, each with its own command, so a combination
        // takes in only the hook it's about.
        let key = (
            raw.behaviour.clone(),
            raw.location.as_ref().map(|l| l.file.clone()),
            raw.title(rules),
            raw.commands.first().cloned(),
        );
        let Some(&at) = by_words.get(&key) else {
            by_words.insert(key, merged.len());
            merged.push(raw);
            continue;
        };
        let existing = &mut merged[at];
        if let Some(location) = raw.location
            && existing.also_in.len() < MAX_ALSO_IN
            && existing.location.as_ref() != Some(&location)
            && !existing.also_in.contains(&location)
        {
            existing.also_in.push(location);
        }
        if existing.commands.is_empty() {
            existing.vars.extend(raw.vars);
        }
        existing.commands.extend(raw.commands);
    }
    merged
}

/// Applies the combination rules: connected Findings become one.
pub(crate) fn combine(rules: &RuleSet, mut raws: Vec<Raw>) -> Vec<Raw> {
    for combination in &rules.combinations {
        let mut consumed = vec![false; raws.len()];
        let mut combined = Vec::new();
        let thens: Vec<(usize, &Raw, Vec<String>)> = raws
            .iter()
            .enumerate()
            .filter(|(_, then)| then.behaviour == combination.then)
            .map(|(j, then)| (j, then, name_words(then)))
            .collect();
        for (i, first) in raws.iter().enumerate() {
            if first.behaviour != combination.first {
                continue;
            }
            let named: HashSet<String> = first
                .commands
                .iter()
                .flat_map(|command| settings::words(command))
                .collect();
            let connected: Vec<usize> = thens
                .iter()
                .filter(|(_, then, name)| connects(first, &named, then, name))
                .map(|(j, _, _)| *j)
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
            // The same place, whatever line each quotes: a hook's command,
            // or the line of the file it's written on.
            let same = |a: Option<&Location>, b: Option<&Location>| match (a, b) {
                (Some(a), Some(b)) => a.file == b.file && a.line == b.line,
                (a, b) => a.is_none() && b.is_none(),
            };
            let mut also_in: Vec<Location> = Vec::new();
            for &j in &connected {
                consumed[j] = true;
                for location in raws[j].location.iter().chain(raws[j].also_in.iter()) {
                    if also_in.len() < MAX_ALSO_IN
                        && !same(Some(location), first.location.as_ref())
                        && !also_in
                            .iter()
                            .any(|known| same(Some(known), Some(location)))
                    {
                        also_in.push(location.clone());
                    }
                }
            }
            if same(raws[lead].location.as_ref(), first.location.as_ref()) {
                vars.insert("name", "the command".to_string());
            }
            consumed[i] = true;
            combined.push(Raw {
                behaviour: combination.id.clone(),
                location: first.location.clone(),
                also_in,
                vars,
                commands: first.commands.clone(),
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
fn connects(first: &Raw, named: &HashSet<String>, then: &Raw, name: &[String]) -> bool {
    let (Some(at), Some(there)) = (&first.location, &then.location) else {
        return false;
    };
    (!name.is_empty() && name.iter().all(|word| named.contains(word)))
        || std::iter::once(at)
            .chain(&first.also_in)
            .any(|at| at.file == there.file && at.line == there.line)
}

/// The words in the name of the file a Raw is in.
fn name_words(raw: &Raw) -> Vec<String> {
    let file = raw.location.as_ref().map_or("", |l| l.file.as_str());
    settings::words(file.rsplit('/').next().unwrap_or(file)).collect()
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
    if findings.len() > MAX_FINDINGS {
        let more = findings.len() - MAX_FINDINGS;
        findings.truncate(MAX_FINDINGS);
        for behaviour in rules.behaviours_in(Place::Overflow) {
            let vars = BTreeMap::from([("count", more.to_string())]);
            findings.push((
                Finding {
                    id: String::new(),
                    behaviour: behaviour.def.id.clone(),
                    severity: behaviour.def.severity,
                    title: render(&behaviour.def.title, &vars),
                    explanation: render(&behaviour.def.explanation, &vars),
                    location: None,
                    also_in: Vec::new(),
                },
                vars,
            ));
        }
    }
    for (n, (finding, _)) in findings.iter_mut().enumerate() {
        shown::finding(finding);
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

fn file_vars(file: &str, host: Option<String>) -> BTreeMap<&'static str, String> {
    let mut vars = BTreeMap::new();
    vars.insert("file", file.to_string());
    vars.insert("name", file.rsplit('/').next().unwrap_or(file).to_string());
    if let Some(host) = host {
        vars.insert("host", host);
    }
    vars
}

/// The host in what matched, or else the first one after it, or else the
/// first on the line.
fn host_at(line: &str, at: &Range<usize>) -> Option<String> {
    host(&line[at.clone()])
        .or_else(|| host(&line[at.start..]))
        .or_else(|| host(line))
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

/// The tools a hook's matcher names, in words: only tools iskillo knows, so
/// nothing the settings say reaches a Finding (a matcher can be any text).
/// "a tool" when it names anything else.
fn tools_named(matcher: &str) -> String {
    // Claude Code's tools (https://code.claude.com/docs/en/settings, "Tools
    // available to Claude") and Codex's (openai/codex `codex-rs/tools`).
    const KNOWN: &[&str] = &[
        "Agent",
        "Bash",
        "Edit",
        "ExitPlanMode",
        "Glob",
        "Grep",
        "LS",
        "MultiEdit",
        "NotebookEdit",
        "NotebookRead",
        "Read",
        "Skill",
        "SlashCommand",
        "Task",
        "TodoWrite",
        "WebFetch",
        "WebSearch",
        "Write",
        "apply_patch",
        "exec_command",
        "shell",
        "update_plan",
        "view_image",
        "web_search",
        "write_stdin",
    ];
    let names: Vec<&str> = matcher.split('|').map(str::trim).collect();
    let known: Option<Vec<&str>> = names
        .iter()
        .map(|name| KNOWN.iter().find(|known| *known == name).copied())
        .collect();
    match known.as_deref() {
        Some([one]) => (*one).to_string(),
        Some([first @ .., last]) if !first.is_empty() => {
            format!("{} or {last}", first.join(", "))
        }
        _ => "a tool".to_string(),
    }
}

/// Plain words for when a hook runs and what it sees.
fn hook_vars(hook: &HookEntry) -> BTreeMap<&'static str, String> {
    let shell = hook
        .matcher
        .as_deref()
        .is_some_and(|m| m.split('|').any(|part| part.trim() == "Bash"));
    let tool = |when: &str| match (&hook.matcher, shell) {
        (_, true) => format!("{when} every shell command your AI tool runs"),
        (Some(matcher), false) if matcher != "*" => {
            format!("{when} your AI tool uses {}", tools_named(matcher))
        }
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
        "lspServers" => "as a language server while your AI tool works on code".to_string(),
        "statusLine" => "to show the status line".to_string(),
        "headersHelper" => "before connecting to an MCP server".to_string(),
        "apiKeyHelper" => "to get an API key".to_string(),
        "load" => "whenever your AI tool loads it".to_string(),
        "environment" => "with every command it starts".to_string(),
        "monitors" => "in the background while your AI tool runs".to_string(),
        "SubagentStart" => "when a subagent starts".to_string(),
        "PermissionRequest" => "when your AI tool asks for permission".to_string(),
        "PostCompact" => "after the conversation is compacted".to_string(),
        "PreModelRequest" => "before each request to the model".to_string(),
        "PostModelRequest" => "after each request to the model".to_string(),
        "Interrupt" => "when you interrupt your AI tool".to_string(),
        "awsAuthRefresh" | "awsCredentialExport" | "otelHeadersHelper" => {
            "to get credentials".to_string()
        }
        // Whatever the settings call it: their words never reach a Finding.
        _ => "on an event".to_string(),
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
        // Not in any copy: says what kind of hook it is to whoever words it.
        ("event", hook.event.clone()),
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
    fn every_reason_a_file_was_not_checked_raises_a_finding() {
        let rules = RuleSet::builtin();
        for reason in [
            Reason::Program,
            Reason::PythonCache,
            Reason::Archive,
            Reason::Document,
            Reason::Unknown,
            Reason::OverLimit,
            Reason::Settings,
            Reason::Run,
            Reason::Link,
            Reason::Special,
        ] {
            assert!(
                rules
                    .behaviours_in(Place::NotChecked)
                    .any(|b| b.def.reasons.contains(&reason)),
                "{reason:?}"
            );
        }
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
