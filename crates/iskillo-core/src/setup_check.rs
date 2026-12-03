//! Check my setup: a Safety Check run over Items that are already installed
//! (design decision Q7), plus the Findings only a whole setup shows.
//!
//! - **Mismatch**: Skills that are off in one Harness but still on in others
//!   that see them, usually because those read the Library natively. Offered
//!   with a fix that turns them off in the others too, one undoable change.
//! - **Seen twice**: Skills a Harness reaches through more than one folder
//!   (OpenCode, which reads both the Library and Claude Code's folder). A
//!   Finding only; the fix is its own action.
//! - **Leftover folders**: folders in a Skills folder that no Harness loads
//!   anything from.
//! - **Rule Findings**: the Safety Check's own rules (`rules/safety/`), run
//!   over each installed Item's real folder (a Plugin's Skills: the whole
//!   Plugin), and over the other folders in a Skills folder that something
//!   may load from. Each says which file and line, and never quotes it: what's
//!   installed can hold the user's own secrets.
//! - **Not checked**: what couldn't be (fully) read (see
//!   [`crate::installed_scan`]). An Item counts as checked only when all of
//!   it was.
//! - **Broken links and unreadable files**: the inventory's problems.
//!
//! [`SetupCheck::checked`] and [`SetupCheck::not_checked`] say what the check
//! covers.
//!
//! Reads only. Nothing changes unless the user applies a fix, through
//! [`Iskillo::plan_setup_fix`] and [`Iskillo::apply`].

use crate::detect::{description, join};
use crate::installed_scan::{self, SkipReason};
use crate::inventory::{HarnessEntry, Inventory, Item, Placement, Problem, Scope, Source, State};
use crate::safety::{Location, Severity, inventory as safety_inventory, rules};
use crate::{Harness, Iskillo, Plan, ShownPath, TurnError};
use serde::Serialize;
use std::collections::BTreeMap;
use std::fmt;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::{Path, PathBuf};

/// The result of one Check my setup.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupCheck {
    /// Most severe first.
    pub findings: Vec<SetupFinding>,
    /// How many installed Skills, Plugins and folders were scanned whole with
    /// the Safety Check rules.
    pub items_checked: usize,
    /// How many were scanned except for the files a `NotChecked` Finding
    /// lists.
    pub items_partly_checked: usize,
    /// What this check covers.
    pub checked: Vec<Covered>,
    /// What's installed that this check doesn't look into.
    pub not_checked: Vec<NotCovered>,
}

/// Something Check my setup covers. The UI words each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Covered {
    /// Skills the Harnesses load everywhere, and folders in their Skills
    /// folders that something may load from.
    SkillsEverywhere,
    /// Claude Code and Codex Plugins that come with Skills.
    PluginsWithSkills,
    /// The setup itself: switches that disagree, Skills seen twice, leftover
    /// folders, broken links and files that can't be read.
    Setup,
}

/// Something Check my setup doesn't look into. The UI words each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotCovered {
    /// Plugins without Skills.
    PluginsWithoutSkills,
    /// Hooks a Plugin sets up outside `hooks.json` and Claude Code's manifest:
    /// in Codex's manifest, or in a file a manifest names.
    PluginHooksElsewhere,
    /// OpenCode's Plugins.
    OpenCodePlugins,
    /// MCP Servers.
    McpServers,
    /// Hooks in the Harnesses' own settings.
    SettingsHooks,
    /// Commands, agents and instruction files outside Skills and Plugins.
    CommandsAndAgents,
    /// What only a Project has.
    Projects,
}

const CHECKED: [Covered; 3] = [
    Covered::SkillsEverywhere,
    Covered::PluginsWithSkills,
    Covered::Setup,
];

const NOT_CHECKED: [NotCovered; 7] = [
    NotCovered::PluginsWithoutSkills,
    NotCovered::PluginHooksElsewhere,
    NotCovered::OpenCodePlugins,
    NotCovered::McpServers,
    NotCovered::SettingsHooks,
    NotCovered::CommandsAndAgents,
    NotCovered::Projects,
];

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
    /// Why iskillo can't make the fix this kind of Finding usually has.
    pub fix_blocked: Option<FixBlocked>,
}

/// An installed Item, by its inventory id and name.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemRef {
    pub id: String,
    pub name: String,
}

/// A file on this machine and, for text, a line in it. Never the line
/// itself.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SetupLocation {
    pub file: ShownPath,
    pub line: Option<usize>,
}

/// An installed Item (or folder) that wasn't checked whole.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct NotCheckedItem {
    pub name: String,
    pub folder: ShownPath,
    /// The first files that weren't (fully) read, and why.
    pub skipped: Vec<Skipped>,
    /// How many more there are.
    pub more: usize,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Skipped {
    pub file: ShownPath,
    pub reason: SkipReason,
}

/// How many skipped files one [`NotCheckedItem`] lists.
const SKIPPED_SHOWN: usize = 20;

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
    /// Items whose files weren't all (fully) read, so the rules didn't run
    /// over all of them: one Item, or every Item that only has files that
    /// aren't text.
    #[serde(rename_all = "camelCase")]
    NotChecked { items: Vec<NotCheckedItem> },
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

/// Why iskillo won't make a fix. The UI words each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FixBlocked {
    /// The setting it would write also covers Skills the Finding doesn't
    /// list.
    #[serde(rename_all = "camelCase")]
    WouldAlsoTurnOff {
        harness: Harness,
        skills: Vec<String>,
    },
    /// `harness` would read the folder name of `skill` as a pattern.
    #[serde(rename_all = "camelCase")]
    NameIsAPattern { harness: Harness, skill: String },
    /// A settings file it would write can't be read or edited.
    #[serde(rename_all = "camelCase")]
    SettingsUnusable { file: String },
    /// It would change no setting `harness` reads: the files that decide
    /// aren't ones the fix writes.
    #[serde(rename_all = "camelCase")]
    NothingToChange { harness: Harness },
}

impl fmt::Display for FixBlocked {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FixBlocked::WouldAlsoTurnOff { harness, skills } => write!(
                f,
                "it would also turn off {} in {harness}, which has the same switch",
                skills.join(", ")
            ),
            FixBlocked::NameIsAPattern { harness, skill } => write!(
                f,
                "{harness} reads {skill}'s folder name as a pattern for other skills too"
            ),
            FixBlocked::SettingsUnusable { file } => write!(f, "{file} can't be read or edited"),
            FixBlocked::NothingToChange { harness } => {
                write!(f, "it would change no setting iskillo writes in {harness}")
            }
        }
    }
}

impl From<TurnError> for FixBlocked {
    /// Never carries a settings parser's message, which can quote the file.
    fn from(error: TurnError) -> FixBlocked {
        match error {
            TurnError::WouldAlsoTurnOff { harness, skills } => {
                FixBlocked::WouldAlsoTurnOff { harness, skills }
            }
            TurnError::NameIsAPattern { item, harness } => FixBlocked::NameIsAPattern {
                harness,
                skill: item,
            },
            TurnError::SettingsUnreadable { file, .. } => FixBlocked::SettingsUnusable { file },
            TurnError::NothingToChange { harness, .. } => FixBlocked::NothingToChange { harness },
            _ => FixBlocked::SettingsUnusable {
                file: "a settings file".to_owned(),
            },
        }
    }
}

/// Why a fix couldn't be planned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SetupFixError {
    /// There's no such Finding with a fix now: it's fixed already, or the
    /// Skills it's about changed since the user read it.
    #[error("your setup changed since this was found, so nothing was written; check again")]
    Gone,
    #[error("nothing was written: {0}")]
    Blocked(FixBlocked),
}

impl Iskillo {
    /// Check my setup: every Finding over what's installed, most severe
    /// first. Reads only; changes nothing.
    pub fn check_my_setup(&self) -> SetupCheck {
        let inventory = self.inventory(Scope::Global);
        let mut findings = mismatches(self, &inventory);
        findings.extend(seen_twice(&inventory));
        findings.extend(leftover_folders(self.home(), &inventory));
        findings.extend(problems(self, &inventory));
        let scan = scan(self.home(), &inventory);
        findings.extend(scan.findings);
        findings.sort_by_key(|f| std::cmp::Reverse(f.severity));
        unique_ids(&mut findings);
        SetupCheck {
            findings,
            items_checked: scan.whole,
            items_partly_checked: scan.partly,
            checked: CHECKED.to_vec(),
            not_checked: NOT_CHECKED.to_vec(),
        }
    }

    /// Plans the fix for the Finding `finding_id`, as it is now. Refused when
    /// it has no fix or is gone. Reads only; apply it with
    /// [`Iskillo::apply`].
    pub fn plan_setup_fix(&self, finding_id: &str) -> Result<Plan, SetupFixError> {
        let inventory = self.inventory(Scope::Global);
        let (_, planned) = mismatches_with_plans(self, &inventory)
            .into_iter()
            .find(|(f, _)| f.id == finding_id)
            .ok_or(SetupFixError::Gone)?;
        planned.map_err(SetupFixError::Blocked)
    }

    /// Plans turning `items` off in every Harness of `on_in`, and nothing
    /// else.
    fn plan_mismatch_fix(
        &self,
        inventory: &Inventory,
        items: &[&Item],
        on_in: &[Harness],
        summary: String,
    ) -> Result<Plan, FixBlocked> {
        let turns: Vec<(String, Harness)> = items
            .iter()
            .flat_map(|item| on_in.iter().map(|&h| (item.id.clone(), h)))
            .collect();
        let plan = self.plan_turn_off_all(inventory, &turns, summary)?;
        // OpenCode also loads Skills deeper in its Skills folders, by the same
        // folder names.
        if on_in.contains(&Harness::OpenCode) {
            let entry_id = |entry: &HarnessEntry| {
                let at = entry.seen_at.first()?;
                Some(at.path.file_name()?.to_os_string())
            };
            let turned: Vec<_> = items
                .iter()
                .filter_map(|item| entry_id(item.entry(Harness::OpenCode)?))
                .collect();
            let known: Vec<&Path> = inventory
                .all_skills()
                .map(|item| item.folder.path.as_path())
                .collect();
            let mut skills: Vec<String> = description(Harness::OpenCode)
                .skill_folders
                .iter()
                .flat_map(|folder| installed_scan::skill_folders(&join(self.home(), folder)))
                .filter(|folder| {
                    folder
                        .file_name()
                        .is_some_and(|n| turned.iter().any(|t| t == n))
                })
                .filter(|folder| {
                    dunce::canonicalize(folder).is_ok_and(|real| !known.contains(&real.as_path()))
                })
                .filter_map(|folder| Some(folder.file_name()?.to_string_lossy().into_owned()))
                .collect();
            skills.sort();
            skills.dedup();
            if !skills.is_empty() {
                return Err(FixBlocked::WouldAlsoTurnOff {
                    harness: Harness::OpenCode,
                    skills,
                });
            }
        }
        Ok(plan)
    }
}

/// Every Skill switchable in more than one Harness whose states differ: the
/// Harnesses it's off in, the Item, and the Harnesses it's on in. Harnesses
/// whose switches can't be read don't count: their states aren't known.
fn mismatched<'a>(
    iskillo: &Iskillo,
    inventory: &'a Inventory,
) -> Vec<(Vec<Harness>, &'a Item, Vec<Harness>)> {
    let known: Vec<Harness> = inventory
        .harnesses
        .iter()
        .copied()
        .filter(|&h| iskillo.switches_readable(h).is_ok())
        .collect();
    inventory
        .all_skills()
        .filter_map(|item| {
            let switchable = || {
                item.harnesses
                    .iter()
                    .filter(|e| e.placement != Placement::ManagedElsewhere)
                    // The organization's, or a Claude Code value iskillo
                    // never overwrites.
                    .filter(|e| e.no_switch.is_none())
                    .filter(|e| known.contains(&e.harness))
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
    mismatches_with_plans(iskillo, inventory)
        .into_iter()
        .map(|(finding, _)| finding)
        .collect()
}

/// Each mismatch with its fix planned, or why there's none.
fn mismatches_with_plans(
    iskillo: &Iskillo,
    inventory: &Inventory,
) -> Vec<(SetupFinding, Result<Plan, FixBlocked>)> {
    let mut groups: BTreeMap<(Vec<Harness>, Vec<Harness>), Vec<&Item>> = BTreeMap::new();
    for (off, item, on) in mismatched(iskillo, inventory) {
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
            let label = format!("Turn {them} off in {on_words} too");
            let planned =
                iskillo.plan_mismatch_fix(inventory, &items, &on_in, format!("{label}."));
            let finding = SetupFinding {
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
                fix: planned.is_ok().then(|| SetupFix {
                    label,
                    outcome: format!(
                        "{on_words} will load the same skills as {off_words}. Nothing is deleted."
                    ),
                    turn_off,
                }),
                fix_blocked: planned.as_ref().err().cloned(),
                kind: SetupFindingKind::Mismatch {
                    off_in,
                    on_in,
                    skills,
                },
            };
            (finding, planned)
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
                .filter(|item| item.entry(harness).is_some_and(HarnessEntry::seen_twice))
                .map(|item| item.name.clone())
                .collect();
            skills.sort();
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
                fix_blocked: None,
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

/// Folders in a Skills folder that nothing loads from: no `SKILL.md`, however
/// deep a Harness looks, and no Plugin manifest. Hidden folders and broken
/// links are left out.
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
            if !path.is_dir() || installed_scan::may_load(&path) {
                continue;
            }
            let shown = inventory_shown(home, &path);
            let where_ = place_words(place);
            findings.push(SetupFinding {
                id: format!("leftover:{}", shown.shown),
                severity: Severity::Minor,
                title: format!("A folder in {where_} isn't a skill"),
                explanation: format!(
                    "There's no skill in it, so {} {} it. It may be left over from an old install or a sync tool.",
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
                fix_blocked: None,
            });
        }
    }
    findings
}

/// The inventory's problems: broken links and files it couldn't read, each
/// reported once, and switches it took for empty because they can't be read.
fn problems(iskillo: &Iskillo, inventory: &Inventory) -> Vec<SetupFinding> {
    let home = iskillo.home();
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
                    fix_blocked: None,
                }
            }
            Problem::UnreadableFile { file, reason } => unreadable_file(file, reason),
        };
        if !findings.iter().any(|f| f.id == finding.id) {
            findings.push(finding);
        }
    }
    for &harness in &inventory.harnesses {
        if let Err(TurnError::SettingsUnreadable { file, reason }) =
            iskillo.switches_readable(harness)
            && !findings.iter().any(|f| f.id == unreadable_id(&file))
        {
            let path = iskillo
                .switch_file(harness)
                .path
                .with_file_name(file.rsplit(['/', '\\']).next().unwrap_or(file.as_str()));
            findings.push(unreadable_file(&ShownPath { path, shown: file }, &reason));
        }
    }
    findings
}

fn unreadable_id(shown: &str) -> String {
    format!("unreadable:{shown}")
}

fn unreadable_file(file: &ShownPath, reason: &str) -> SetupFinding {
    SetupFinding {
        id: unreadable_id(&file.shown),
        severity: Severity::CheckThis,
        title: "A settings file can't be read".to_owned(),
        explanation: "iskillo couldn't read it. What it says may not be in effect, and iskillo won't change it until it can be read again.".to_owned(),
        harnesses: Vec::new(),
        item: None,
        location: Some(SetupLocation {
            file: file.clone(),
            line: line_in(reason),
        }),
        also_in: Vec::new(),
        kind: SetupFindingKind::UnreadableFile { file: file.clone() },
        fix: None,
        fix_blocked: None,
    }
}

/// The line a parser's message points at ("... at line 3, column 5").
fn line_in(reason: &str) -> Option<usize> {
    let after = reason.split("line ").nth(1)?;
    let digits: String = after.chars().take_while(char::is_ascii_digit).collect();
    digits.parse::<usize>().ok()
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

/// A folder the rules run over.
struct Root<'a> {
    /// Canonical.
    path: PathBuf,
    /// Its name, as shown: a Plugin's for a Plugin, which turns its Skills on
    /// and off.
    name: String,
    /// The Item it's for; none for a folder the inventory doesn't list.
    item: Option<&'a Item>,
    harnesses: Vec<Harness>,
    /// Where it counts as being, for the rules that look only in instructions:
    /// what's in a Skill is one of its instructions, as in a repository.
    prefix: String,
}

/// What the rules are run over: each installed Item's real folder (a Plugin's
/// Skill brings in the whole Plugin, its hooks and MCP Servers too, once),
/// and every other folder in a Skills folder something may load from.
fn roots<'a>(home: &Path, inventory: &'a Inventory) -> Vec<Root<'a>> {
    let mut roots: Vec<Root<'a>> = Vec::new();
    let mut add = |root: Root<'a>| match roots.iter_mut().find(|r| r.path == root.path) {
        Some(known) => {
            for harness in root.harnesses {
                if !known.harnesses.contains(&harness) {
                    known.harnesses.push(harness);
                }
            }
            known.harnesses.sort();
        }
        None => roots.push(root),
    };
    for group in &inventory.skills {
        for item in &group.items {
            let harnesses = item.harnesses.iter().map(|e| e.harness).collect();
            // A Plugin's place is where it's installed.
            let plugin = match (&group.source, &group.place) {
                (Source::Plugin { plugin, .. }, Some(place)) => {
                    dunce::canonicalize(&place.path).ok().map(|at| (plugin, at))
                }
                _ => None,
            };
            add(match plugin {
                Some((plugin, path)) => Root {
                    path,
                    name: plugin.clone(),
                    item: Some(item),
                    harnesses,
                    prefix: String::new(),
                },
                None => Root {
                    path: item.folder.path.clone(),
                    name: item.name.clone(),
                    item: Some(item),
                    harnesses,
                    prefix: format!("skills/{}/", name_of(&item.folder.path)),
                },
            });
        }
    }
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
            add(Root {
                path,
                prefix: format!("skills/{name}/"),
                name,
                item: None,
                harnesses: readers.clone(),
            });
        }
    }
    roots
}

fn name_of(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What running the rules over everything came to.
struct Scan {
    findings: Vec<SetupFinding>,
    /// Folders scanned whole.
    whole: usize,
    /// Folders scanned except for some files.
    partly: usize,
}

/// The Safety Check rules over each of [`roots`]. The Source-level rules (a
/// missing licence) don't apply to what's already installed.
fn scan(home: &Path, inventory: &Inventory) -> Scan {
    let rules = rules::RuleSet::builtin();
    let mut findings: Vec<SetupFinding> = Vec::new();
    let mut folded: Vec<String> = Vec::new();
    let (mut whole, mut partly) = (0, 0);
    let mut not_text: Vec<NotCheckedItem> = Vec::new();
    for root in roots(home, inventory) {
        let mut reading = installed_scan::read(&root.path, &root.prefix);
        let mut found = safety_inventory::inventory(&reading.tree);
        reading.settle(&found.binaries);
        for hook in &mut found.hooks {
            hook.matcher = hook.matcher.take().map(|m| tool_names(&m));
        }
        let mut raws = rules::combine(rules, rules::scan(rules, &reading.tree, &found, true));
        for raw in &mut raws {
            without_secrets(&mut raw.vars, &root.prefix);
        }
        let item = root.item.map(|item| ItemRef {
            id: item.id.clone(),
            name: root.name.clone(),
        });
        for (finding, _) in rules::findings(rules, raws) {
            let at = |location: &Location| SetupLocation {
                file: inventory_shown(home, &in_folder(&root, &location.file)),
                line: location.line,
            };
            let place = finding
                .location
                .as_ref()
                .map(|l| format!("{}:{}", l.file, l.line.unwrap_or(0)))
                .unwrap_or_default();
            let owner = root
                .item
                .map_or(root.name.as_str(), |item| item.id.as_str());
            let new = SetupFinding {
                id: format!("rule:{owner}:{}:{place}", finding.behaviour),
                severity: finding.severity,
                title: finding.title,
                explanation: finding.explanation,
                harnesses: root.harnesses.clone(),
                item: item.clone(),
                location: finding.location.as_ref().map(at),
                also_in: finding.also_in.iter().map(at).collect(),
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
        if reading.skipped.is_empty() {
            whole += 1;
            continue;
        }
        partly += 1;
        let ordinary = reading.skipped.iter().all(|(_, reason)| reason.ordinary());
        // What needs a look comes first in the files shown.
        let mut skipped = reading.skipped;
        skipped.sort_by_key(|(_, reason)| reason.ordinary());
        let listed = NotCheckedItem {
            name: root.name.clone(),
            folder: inventory_shown(home, &root.path),
            more: skipped.len().saturating_sub(SKIPPED_SHOWN),
            skipped: skipped
                .into_iter()
                .take(SKIPPED_SHOWN)
                .map(|(file, reason)| Skipped {
                    file: inventory_shown(home, &file),
                    reason,
                })
                .collect(),
        };
        if ordinary {
            not_text.push(listed);
            continue;
        }
        findings.push(SetupFinding {
            id: format!("not-checked:{}", listed.folder.shown),
            severity: Severity::CheckThis,
            title: format!("{} couldn't be fully checked", root.name),
            explanation: "iskillo couldn't read some of its files, or not all of them, so it doesn't know what's in them.".to_owned(),
            harnesses: root.harnesses.clone(),
            item,
            location: None,
            also_in: Vec::new(),
            kind: SetupFindingKind::NotChecked {
                items: vec![listed],
            },
            fix: None,
            fix_blocked: None,
        });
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
    if !not_text.is_empty() {
        let count = not_text.len();
        findings.push(SetupFinding {
            id: "not-checked:not-text".to_owned(),
            severity: Severity::Info,
            title: format!(
                "Pictures and other files that aren't text weren't read in {}",
                skill_count(count)
            ),
            explanation: "The rules read text. Pictures, archives, git history and broken links aren't looked into.".to_owned(),
            harnesses: Vec::new(),
            item: None,
            location: None,
            also_in: Vec::new(),
            kind: SetupFindingKind::NotChecked { items: not_text },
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

/// Makes a Finding's words safe to show: a hook's command is named by the
/// program it runs, never its arguments, which can hold keys.
fn without_secrets(vars: &mut BTreeMap<&'static str, String>, prefix: &str) {
    if let Some(command) = vars.get_mut("command") {
        *command = program(command);
    }
    if let Some(file) = vars.get_mut("file")
        && let Some(rest) = file.strip_prefix(prefix)
    {
        *file = rest.to_owned();
    }
}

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
    let Some(mut named) = words.next().and_then(plain) else {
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

/// Two Findings can be about the same place (two hooks on one line): each
/// still gets an id of its own.
fn unique_ids(findings: &mut [SetupFinding]) {
    let mut seen: BTreeMap<String, usize> = BTreeMap::new();
    for finding in findings {
        let n = seen.entry(finding.id.clone()).or_default();
        *n += 1;
        if *n > 1 {
            finding.id = format!("{}#{n}", finding.id);
        }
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

/// Where the tree's `file` (with `/` separators) is inside `root`.
fn in_folder(root: &Root<'_>, file: &str) -> PathBuf {
    file.strip_prefix(root.prefix.as_str())
        .unwrap_or(file)
        .split('/')
        .fold(root.path.clone(), |path, part| path.join(part))
}
