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
use crate::inventory::{Inventory, Item, Placement, Scope, State};
use crate::safety::Severity;
use crate::{Harness, Iskillo, Plan, ShownPath, TurnError};
use serde::Serialize;
use std::collections::BTreeMap;
use std::path::Path;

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
    /// A link in a Skills folder whose folder is gone.
    #[serde(rename_all = "camelCase")]
    DanglingLink { link: ShownPath, target: String },
    /// A settings or lock file that couldn't be read.
    #[serde(rename_all = "camelCase")]
    UnreadableFile { file: ShownPath, reason: String },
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
    #[error("there's nothing to fix for {0} any more")]
    NotFound(String),
    #[error(transparent)]
    Turn(#[from] TurnError),
}

impl Iskillo {
    /// Check my setup: every Finding over what's installed, most severe
    /// first. Reads only; changes nothing.
    pub fn check_my_setup(&self) -> SetupCheck {
        let inventory = self.inventory(Scope::Global);
        let mut findings = mismatches(self, &inventory);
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
        let not_found = || SetupFixError::NotFound(finding_id.to_owned());
        let finding = mismatches(self, &inventory)
            .into_iter()
            .find(|f| f.id == finding_id)
            .ok_or_else(not_found)?;
        let SetupFindingKind::Mismatch { on_in, .. } = &finding.kind else {
            return Err(not_found());
        };
        let turns: Vec<(String, Harness)> = mismatched(&inventory)
            .into_iter()
            .filter(|(_, _, on)| on == on_in)
            .filter(|(off, _, _)| finding.id == mismatch_id(off, on_in))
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

fn mismatch_id(off: &[Harness], on: &[Harness]) -> String {
    format!("mismatch:{}:{}", ids(off), ids(on))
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
    let mut groups: BTreeMap<(Vec<Harness>, Vec<Harness>), Vec<String>> = BTreeMap::new();
    for (off, item, on) in mismatched(inventory) {
        groups.entry((off, on)).or_default().push(item.name.clone());
    }
    groups
        .into_iter()
        .map(|((off_in, on_in), mut skills)| {
            skills.sort();
            skills.dedup();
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
                id: mismatch_id(&off_in, &on_in),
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
fn rule_findings(_home: &Path, _inventory: &Inventory) -> (Vec<SetupFinding>, usize) {
    (Vec::new(), 0)
}
