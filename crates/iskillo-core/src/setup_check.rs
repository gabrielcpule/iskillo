//! Check my setup: a Safety Check run over Items that are already installed
//! (design decision Q7), plus the Findings only a whole setup shows.
//!
//! - **Mismatch**: Skills that are off in one Harness but still on in others
//!   that see them, usually because those read the Library natively. Offered
//!   with a fix that turns them off in the others too, one undoable change.
//! - **Seen twice**: Skills a Harness reaches through more than one folder
//!   (OpenCode, which reads both the Library and Claude Code's folder). A
//!   Finding only; the fix is its own action.
//! - **Leftover folders**: folders in a Skills folder with no `SKILL.md`,
//!   which the Harness ignores.
//! - **Rule Findings**: the Safety Check's own rules (`rules/safety/`), run
//!   over each installed Item's real folder (a Plugin's Skills: the whole
//!   Plugin), each linked to its Item, file and line.
//! - **Broken links and unreadable files**: the inventory's problems.
//!
//! Reads only. Nothing changes unless the user applies a fix, through
//! [`Iskillo::plan_setup_fix`] and [`Iskillo::apply`].

use crate::detect::{description, join};
use crate::inventory::{Inventory, Item, Placement, Problem, Scope, Source, State};
use crate::safety::tree::Tree;
use crate::safety::{Location, Severity, inventory as safety_inventory, rules};
use crate::{Harness, Iskillo, Plan, ShownPath, TurnError};
use serde::Serialize;
use std::collections::BTreeMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

/// The result of one Check my setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupCheck {
    /// Most severe first.
    pub findings: Vec<SetupFinding>,
    /// How many installed Items' folders were scanned with the Safety Check
    /// rules.
    pub items_checked: usize,
}

/// One thing Check my setup found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupFinding {
    /// Stable while the thing it's about stays the same, so a fix can name
    /// it later.
    pub id: String,
    pub severity: Severity,
    /// Plain English, for the command line. The UI words most kinds from
    /// [`SetupFinding::kind`]; rule Findings use the rule's own copy.
    pub title: String,
    pub explanation: String,
    /// The Harnesses it's about.
    pub harnesses: Vec<Harness>,
    /// The installed Item it's about, if one.
    pub item: Option<ItemRef>,
    /// The file (and line) to look at, if any.
    pub location: Option<SetupLocation>,
    /// Other places that are part of the same Finding.
    pub also_in: Vec<SetupLocation>,
    pub kind: SetupFindingKind,
    /// A fix iskillo can make, offered and never automatic.
    pub fix: Option<SetupFix>,
}

/// An installed Item, by its inventory id and name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    pub id: String,
    pub name: String,
}

/// A file on this machine and, for text, a line in it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupLocation {
    pub file: ShownPath,
    pub line: Option<usize>,
    pub snippet: Option<String>,
}

/// What a Finding is about, with what the UI needs to word it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum SetupFindingKind {
    /// `skills` are off in every Harness in `off_in` but on in every one in
    /// `on_in`.
    #[serde(rename_all = "camelCase")]
    Mismatch {
        off_in: Vec<Harness>,
        on_in: Vec<Harness>,
        skills: Vec<String>,
    },
    /// `harness` sees each of `skills` through more than one folder.
    #[serde(rename_all = "camelCase")]
    SeenTwice {
        harness: Harness,
        skills: Vec<String>,
    },
    /// `folder` sits in the Skills folder `place` but has no `SKILL.md`, so
    /// the Harnesses that read `place` ignore it.
    #[serde(rename_all = "camelCase")]
    LeftoverFolder {
        folder: ShownPath,
        place: SkillsPlace,
    },
    /// A link in the Skills folder `place` whose folder is gone.
    #[serde(rename_all = "camelCase")]
    DanglingLink {
        link: ShownPath,
        target: String,
        place: SkillsPlace,
    },
    /// A settings or lock file that couldn't be read. The reason isn't kept:
    /// a parser's message can quote the file, and settings can hold secrets.
    #[serde(rename_all = "camelCase")]
    UnreadableFile { file: ShownPath },
    /// An installed Item whose files in `folder` couldn't all be read, so the
    /// rules didn't run over it.
    #[serde(rename_all = "camelCase")]
    NotChecked { folder: ShownPath },
    /// A Safety Check rule matched in an installed Item's files.
    #[serde(rename_all = "camelCase")]
    Rule { behaviour: String },
}

/// Whose Skills folder something is in.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum SkillsPlace {
    /// The Library, `~/.agents/skills`.
    Library,
    /// A Harness's own Skills folder.
    #[serde(rename_all = "camelCase")]
    Harness(Harness),
}

/// A fix iskillo can make for a Finding.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupFix {
    /// The button, in English.
    pub label: String,
    /// What it comes to, in English ("If you fix it: ...").
    pub outcome: String,
    /// One per Harness it writes to: how many Skills it turns off there and
    /// in which file.
    pub turn_off: Vec<FixTarget>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct FixTarget {
    pub harness: Harness,
    pub file: ShownPath,
    pub skills: usize,
}

/// Why a fix couldn't be planned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SetupFixError {
    /// There's no such Finding with a fix now: it's fixed already, or the
    /// Skills it's about changed since the user read it.
    #[error("your setup changed since this was found, so nothing was written; check again")]
    Gone,
    #[error(transparent)]
    Turn(#[from] TurnError),
}

impl Iskillo {
    /// Check my setup: every Finding over what's installed, most severe
    /// first. Reads only; changes nothing.
    pub fn check_my_setup(&self) -> SetupCheck {
        let inventory = self.inventory(Scope::Global);
        let mut findings = mismatches(self, &inventory);
        findings.extend(seen_twice(&inventory));
        findings.extend(leftover_folders(self.home(), &inventory));
        findings.extend(problems(self.home(), &inventory));
        let (rule_findings, items_checked) = rule_findings(self.home(), &inventory);
        findings.extend(rule_findings);
        findings.sort_by_key(|f| std::cmp::Reverse(f.severity));
        SetupCheck {
            findings,
            items_checked,
        }
    }

    /// Plans the fix for the Finding `finding_id`, as it is now. Refused when
    /// it has no fix or is gone. Reads only; apply it with
    /// [`Iskillo::apply`].
    pub fn plan_setup_fix(&self, finding_id: &str) -> Result<Plan, SetupFixError> {
        let inventory = self.inventory(Scope::Global);
        let finding = mismatches(self, &inventory)
            .into_iter()
            .find(|f| f.id == finding_id)
            .ok_or(SetupFixError::Gone)?;
        let SetupFindingKind::Mismatch { off_in, on_in, .. } = &finding.kind else {
            return Err(SetupFixError::Gone);
        };
        let turns: Vec<(String, Harness)> = mismatched(&inventory)
            .into_iter()
            .filter(|(off, _, on)| off == off_in && on == on_in)
            .flat_map(|(_, item, on)| on.into_iter().map(move |h| (item.id.clone(), h)))
            .collect();
        Ok(self.plan_turn_off_all(&turns, format!("{}.", finding.fix_label()))?)
    }
}

impl SetupFinding {
    fn fix_label(&self) -> String {
        self.fix
            .as_ref()
            .map(|fix| fix.label.clone())
            .unwrap_or_default()
    }
}

/// Every Skill switchable in more than one Harness whose states differ: the
/// Harnesses it's off in, the Item, and the Harnesses it's on in.
fn mismatched(inventory: &Inventory) -> Vec<(Vec<Harness>, &Item, Vec<Harness>)> {
    inventory
        .all_skills()
        .filter_map(|item| {
            let switchable = || {
                item.harnesses
                    .iter()
                    .filter(|e| e.placement != Placement::ManagedElsewhere)
            };
            let off: Vec<Harness> = switchable()
                .filter(|e| e.state == State::Off)
                .map(|e| e.harness)
                .collect();
            let on: Vec<Harness> = switchable()
                .filter(|e| e.state == State::On)
                .map(|e| e.harness)
                .collect();
            (!off.is_empty() && !on.is_empty()).then_some((off, item, on))
        })
        .collect()
}

/// Changes with the Skills it's about, so a fix never reaches more Skills
/// than the Finding the user read.
fn mismatch_id(off: &[Harness], on: &[Harness], items: &[String]) -> String {
    let mut hasher = DefaultHasher::new();
    items.hash(&mut hasher);
    format!("mismatch:{}:{}:{:016x}", ids(off), ids(on), hasher.finish())
}

fn ids(harnesses: &[Harness]) -> String {
    harnesses
        .iter()
        .map(|h| match h {
            Harness::ClaudeCode => "claude",
            Harness::Codex => "codex",
            Harness::OpenCode => "opencode",
        })
        .collect::<Vec<_>>()
        .join(",")
}

/// One Finding per pair of "off in" and "on in" Harnesses.
fn mismatches(iskillo: &Iskillo, inventory: &Inventory) -> Vec<SetupFinding> {
    let mut groups: BTreeMap<(Vec<Harness>, Vec<Harness>), Vec<&Item>> = BTreeMap::new();
    for (off, item, on) in mismatched(inventory) {
        groups.entry((off, on)).or_default().push(item);
    }
    groups
        .into_iter()
        .map(|((off_in, on_in), items)| {
            let mut skills: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
            skills.sort();
            let mut item_ids: Vec<String> = items.iter().map(|i| i.id.clone()).collect();
            item_ids.sort();
            let count = skills.len();
            let off_words = and_list(&off_in);
            let on_words = and_list(&on_in);
            let them = if count == 1 { "it" } else { "them" };
            let turn_off = on_in
                .iter()
                .map(|&harness| FixTarget {
                    harness,
                    file: iskillo.switch_file(harness),
                    skills: count,
                })
                .collect();
            SetupFinding {
                id: mismatch_id(&off_in, &on_in, &item_ids),
                severity: Severity::Info,
                title: format!(
                    "{} {} off in {off_words} but still on in {on_words}",
                    skill_count(count),
                    if count == 1 { "is" } else { "are" },
                ),
                explanation: format!(
                    "You turned {} off in {off_words}. {on_words} {} the same {} and still {} {them} on, so {} {} there.",
                    if count == 1 { "this skill" } else { "these skills" },
                    if on_in.len() == 1 { "sees" } else { "see" },
                    if count == 1 { "skill" } else { "skills" },
                    if on_in.len() == 1 { "has" } else { "have" },
                    if count == 1 { "it" } else { "they" },
                    if count == 1 { "loads" } else { "load" },
                ),
                harnesses: on_in.clone(),
                item: None,
                location: None,
                also_in: Vec::new(),
                fix: Some(SetupFix {
                    label: format!("Turn {them} off in {on_words} too"),
                    outcome: format!(
                        "{on_words} will load the same skills as {off_words}. Nothing is deleted."
                    ),
                    turn_off,
                }),
                kind: SetupFindingKind::Mismatch {
                    off_in,
                    on_in,
                    skills,
                },
            }
        })
        .collect()
}

/// One Finding per Harness that reaches Skills through more than one folder.
fn seen_twice(inventory: &Inventory) -> Vec<SetupFinding> {
    inventory
        .harnesses
        .iter()
        .filter_map(|&harness| {
            let mut skills: Vec<String> = inventory
                .all_skills()
                .filter(|item| item.entry(harness).is_some_and(|e| e.seen_at.len() > 1))
                .map(|item| item.name.clone())
                .collect();
            skills.sort();
            skills.dedup();
            let count = skills.len();
            (count > 0).then(|| SetupFinding {
                id: format!("seen-twice:{}", ids(&[harness])),
                severity: Severity::CheckThis,
                title: format!(
                    "{} {} up more than once in {harness}",
                    skill_count(count),
                    if count == 1 { "shows" } else { "show" },
                ),
                explanation: format!(
                    "{harness} reads more than one skills folder, and some of them link to the same skills, so it sees {} two or more times. It may load the same instructions twice or pick the wrong copy.",
                    if count == 1 { "this one" } else { "these" },
                ),
                harnesses: vec![harness],
                item: None,
                location: None,
                also_in: Vec::new(),
                kind: SetupFindingKind::SeenTwice { harness, skills },
                fix: None,
            })
        })
        .collect()
}

/// Every Global Skills folder: whose it is, and the Harnesses in the
/// inventory that read it.
fn skills_folders(home: &Path, inventory: &Inventory) -> Vec<(PathBuf, SkillsPlace, Vec<Harness>)> {
    let mut folders: Vec<(PathBuf, SkillsPlace, Vec<Harness>)> = Vec::new();
    for &harness in &inventory.harnesses {
        for (n, folder) in description(harness).skill_folders.iter().enumerate() {
            let path = join(home, folder);
            match folders.iter_mut().find(|(p, _, _)| *p == path) {
                Some((_, _, readers)) => readers.push(harness),
                None => {
                    let place = if *folder == LIBRARY_FOLDER {
                        SkillsPlace::Library
                    } else if n == 0 {
                        SkillsPlace::Harness(harness)
                    } else {
                        // Another Harness's own folder, read here too.
                        HARNESSES
                            .into_iter()
                            .find(|&h| description(h).skill_folders.first() == Some(folder))
                            .map_or(SkillsPlace::Harness(harness), SkillsPlace::Harness)
                    };
                    folders.push((path, place, vec![harness]));
                }
            }
        }
    }
    folders
}

const LIBRARY_FOLDER: &str = ".agents/skills";
const HARNESSES: [Harness; 3] = [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode];

fn place_words(place: SkillsPlace) -> String {
    match place {
        SkillsPlace::Library => "the skills library".to_owned(),
        SkillsPlace::Harness(harness) => format!("{harness}'s skills folder"),
    }
}

/// Folders in a Skills folder that hold no `SKILL.md`: every Harness that
/// reads that folder skips them. Hidden folders (such as Codex's `.system`)
/// and broken links are left out.
fn leftover_folders(home: &Path, inventory: &Inventory) -> Vec<SetupFinding> {
    let mut findings = Vec::new();
    for (folder, place, readers) in skills_folders(home, inventory) {
        let Ok(listing) = std::fs::read_dir(&folder) else {
            continue;
        };
        let mut names: Vec<String> = listing
            .filter_map(Result::ok)
            .filter_map(|entry| entry.file_name().into_string().ok())
            .filter(|name| !name.starts_with('.'))
            .collect();
        names.sort();
        for name in names {
            let path = folder.join(&name);
            // `is_dir` follows links, so a broken link isn't a folder here.
            if !path.is_dir() || path.join("SKILL.md").is_file() {
                continue;
            }
            let shown = inventory_shown(home, &path);
            let where_ = place_words(place);
            findings.push(SetupFinding {
                id: format!("leftover:{}", shown.shown),
                severity: Severity::Minor,
                title: format!("A folder in {where_} isn't a skill"),
                explanation: format!(
                    "It has no SKILL.md, so {} {} it. It may be left over from an old install or a sync tool.",
                    and_list(&readers),
                    if readers.len() == 1 { "ignores" } else { "ignore" },
                ),
                harnesses: readers.clone(),
                item: None,
                location: None,
                also_in: Vec::new(),
                kind: SetupFindingKind::LeftoverFolder {
                    folder: shown,
                    place,
                },
                fix: None,
            });
        }
    }
    findings
}

/// The inventory's problems: broken links and files it couldn't read, each
/// reported once.
fn problems(home: &Path, inventory: &Inventory) -> Vec<SetupFinding> {
    let folders = skills_folders(home, inventory);
    let mut findings: Vec<SetupFinding> = Vec::new();
    for problem in &inventory.problems {
        let finding = match problem {
            Problem::DanglingLink {
                harness,
                link,
                target,
            } => {
                let parent = link.path.parent();
                let (place, readers) = folders
                    .iter()
                    .find(|(folder, _, _)| Some(folder.as_path()) == parent)
                    .map_or(
                        (SkillsPlace::Harness(*harness), vec![*harness]),
                        |(_, p, r)| (*p, r.clone()),
                    );
                SetupFinding {
                    id: format!("dangling:{}", link.shown),
                    severity: Severity::Minor,
                    title: format!(
                        "A link in {} points to a folder that's gone",
                        place_words(place)
                    ),
                    explanation: format!(
                        "It points to {target}, which isn't there any more, so {} {} nothing from it. The skill it linked to was probably moved or uninstalled.",
                        and_list(&readers),
                        if readers.len() == 1 { "loads" } else { "load" },
                    ),
                    harnesses: readers,
                    item: None,
                    location: None,
                    also_in: Vec::new(),
                    kind: SetupFindingKind::DanglingLink {
                        link: link.clone(),
                        target: target.clone(),
                        place,
                    },
                    fix: None,
                }
            }
            Problem::UnreadableFile { file, reason } => SetupFinding {
                id: format!("unreadable:{}", file.shown),
                severity: Severity::CheckThis,
                title: "A settings file can't be read".to_owned(),
                explanation: "iskillo couldn't read it. What it says may not be in effect, and iskillo won't change it until it can be read again.".to_owned(),
                harnesses: Vec::new(),
                item: None,
                location: Some(SetupLocation {
                    file: file.clone(),
                    line: line_in(reason),
                    snippet: None,
                }),
                also_in: Vec::new(),
                kind: SetupFindingKind::UnreadableFile { file: file.clone() },
                fix: None,
            },
        };
        if !findings.iter().any(|f| f.id == finding.id) {
            findings.push(finding);
        }
    }
    findings
}

/// The line a parser's message points at ("... at line 3, column 5").
fn line_in(reason: &str) -> Option<usize> {
    let after = reason.split("line ").nth(1)?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok()
}

impl Iskillo {
    /// The file that holds `harness`'s Global Skill switches.
    fn switch_file(&self, harness: Harness) -> ShownPath {
        let path = match harness {
            Harness::OpenCode => return crate::opencode::settings_file(self.home()),
            other => join(self.home(), description(other).skill_switches),
        };
        inventory_shown(self.home(), &path)
    }
}

fn inventory_shown(home: &Path, path: &Path) -> ShownPath {
    ShownPath {
        shown: crate::detect::shown_from_home(home, path),
        path: path.to_path_buf(),
    }
}

fn skill_count(count: usize) -> String {
    if count == 1 {
        "1 skill".to_owned()
    } else {
        format!("{count} skills")
    }
}

/// "Claude Code", "Codex and OpenCode", "Claude Code, Codex and OpenCode".
fn and_list(harnesses: &[Harness]) -> String {
    let names: Vec<String> = harnesses.iter().map(ToString::to_string).collect();
    match names.split_last() {
        None => String::new(),
        Some((last, [])) => last.clone(),
        Some((last, rest)) => format!("{} and {last}", rest.join(", ")),
    }
}

/// The Safety Check rules over each installed Item's real folder. Returns the
/// Findings and how many folders were scanned.
///
/// A Plugin's Skill brings in the whole Plugin (its hooks and MCP Servers
/// too), scanned once. The Source-level rules (a missing licence) don't
/// apply to what's already installed.
fn rule_findings(home: &Path, inventory: &Inventory) -> (Vec<SetupFinding>, usize) {
    let rules = rules::RuleSet::builtin();
    // Each folder to scan, the Item it's for, and the name to show: a
    // Plugin's, for a Plugin (it turns its Skills on and off).
    let mut roots: Vec<(PathBuf, &Item, &str)> = Vec::new();
    for group in &inventory.skills {
        for item in &group.items {
            let (root, name) = match &group.source {
                Source::Plugin { plugin, .. } => (
                    plugin_root(&item.folder.path).unwrap_or_else(|| item.folder.path.clone()),
                    plugin.as_str(),
                ),
                _ => (item.folder.path.clone(), item.name.as_str()),
            };
            if !roots.iter().any(|(r, _, _)| *r == root) {
                roots.push((root, item, name));
            }
        }
    }
    let mut findings: Vec<SetupFinding> = Vec::new();
    let mut folded: Vec<String> = Vec::new();
    let mut checked = 0;
    for (root, item, name) in &roots {
        let harnesses: Vec<Harness> = item.harnesses.iter().map(|e| e.harness).collect();
        let item_ref = ItemRef {
            id: item.id.clone(),
            name: (*name).to_owned(),
        };
        let Ok(tree) = Tree::read(root) else {
            let folder = inventory_shown(home, root);
            findings.push(SetupFinding {
                id: format!("not-checked:{}", folder.shown),
                severity: Severity::CheckThis,
                title: format!("{name} couldn't be checked"),
                explanation:
                    "Some of its files couldn't be read, so iskillo doesn't know what's in them."
                        .to_owned(),
                harnesses,
                item: Some(item_ref),
                location: None,
                also_in: Vec::new(),
                kind: SetupFindingKind::NotChecked { folder },
                fix: None,
            });
            continue;
        };
        checked += 1;
        let found = safety_inventory::inventory(&tree);
        let raws = rules::combine(rules, rules::scan(rules, &tree, &found, true));
        for (finding, _) in rules::findings(rules, raws) {
            let at = |location: &Location| SetupLocation {
                file: inventory_shown(home, &in_folder(root, &location.file)),
                line: location.line,
                snippet: location.snippet.clone(),
            };
            let place = finding
                .location
                .as_ref()
                .map(|l| format!("{}:{}", l.file, l.line.unwrap_or(0)))
                .unwrap_or_default();
            let new = SetupFinding {
                id: format!("rule:{}:{}:{place}", item.id, finding.behaviour),
                severity: finding.severity,
                title: finding.title,
                explanation: finding.explanation,
                harnesses: harnesses.clone(),
                item: Some(item_ref.clone()),
                location: finding.location.as_ref().map(at),
                also_in: finding.also_in.iter().map(at).collect(),
                kind: SetupFindingKind::Rule {
                    behaviour: finding.behaviour,
                },
                fix: None,
            };
            if let Some(id) = fold_info(&mut findings, new)
                && !folded.contains(&id)
            {
                folded.push(id);
            }
        }
    }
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
    (findings, checked)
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

/// The Plugin folder (with `.claude-plugin/plugin.json`) a Plugin's Skill
/// folder is in.
fn plugin_root(skill_folder: &Path) -> Option<PathBuf> {
    skill_folder
        .ancestors()
        .skip(1)
        .take(4)
        .find(|folder| folder.join(".claude-plugin").join("plugin.json").is_file())
        .map(Path::to_path_buf)
}

/// `rel` (with `/` separators) inside `root`.
fn in_folder(root: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(root.to_path_buf(), |path, part| path.join(part))
}
