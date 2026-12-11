//! The inventory: every Item a Harness loads in a Scope, grouped by Source,
//! with its on/off state per Harness.
//!
//! Built fresh from the native files on every call (ADR 0004): nothing is
//! cached and nothing is written. Each Harness adapter reports the Skills it
//! sees; this module groups them by Source and counts how many are on.
//!
//! v0.1 so far: Claude Code, Codex and OpenCode Skills, Everywhere and in a
//! Project. Each adapter after Claude Code's adds its [`HarnessEntry`] to the
//! same [`Item`]s, matched by the folder the files really are in (so a Skill
//! reached by two Harnesses is one Item), and Items for Skills only it sees.
//! At Project scope, [`project`] adds the Project's own Skills and works out,
//! for each entry, whether it follows Everywhere or the Project has its own
//! setting ([`ProjectSetting`]). MCP Servers and Plugins add their own lists
//! next to [`Inventory::skills`].

pub(crate) mod claude_code;
pub(crate) mod codex;
pub(crate) mod folder;
mod opencode;
pub(crate) mod project;
mod sources;

use crate::detect::{description, join};
use crate::folders;
use crate::plan::FileWrite;
use crate::read::Fence;
use crate::{Harness, Sharing, ShownPath};
use serde::Serialize;
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Where the inventory is taken: Everywhere, or in one Project.
///
/// Serialized as `"global"` or `{ "project": "<folder>" }`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
#[non_exhaustive]
pub enum Scope {
    /// Everywhere, for each Harness.
    Global,
    /// In the Project in this folder: what each Harness loads when it's
    /// started there.
    Project(PathBuf),
}

/// At Project scope, where one Harness's state for an Item comes from, and
/// how a switch in this Project saves.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ProjectSetting {
    /// The state the Harness would have here without a setting of this
    /// Project's own: its Everywhere setting.
    pub everywhere: State,
    /// Set when this Project has a setting of its own for the Item (an
    /// exception), with who it reaches. `None` when it follows Everywhere.
    pub set_here: Option<Sharing>,
    /// How a switch here saves, or why there's none.
    pub switch: ProjectSwitch,
}

/// How a switch in a Project saves for one Harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ProjectSwitch {
    /// It saves as `sharing` unless another of `choices` is asked for.
    #[serde(rename_all = "camelCase")]
    Saves {
        sharing: Sharing,
        choices: Vec<Sharing>,
    },
    /// The Harness can't turn this Item on or off for one Project.
    #[serde(rename_all = "camelCase")]
    NotPossible { reason: NotPossible },
}

/// Why a Harness can't turn an Item on or off for one Project. The UI words
/// each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotPossible {
    /// Codex reads Skill switches only from the user's own `config.toml`
    /// (and session flags), never from a Project's `.codex/config.toml`, and
    /// they're keyed by the Skill's path or name, not by Project. So a Skill
    /// Codex sees everywhere is on or off everywhere.
    CodexSwitchesAreEverywhere,
    /// Codex reads a Project's `.codex/config.toml` (where a Plugin can be
    /// turned on or off for it) only when it trusts the Project.
    CodexProjectNotTrusted,
    /// The Plugin came from the user's ChatGPT account, which turns it on and
    /// off, not from a setting in Codex's files.
    CodexRemotePlugin,
    /// OpenCode's off switch for a Plugin names the id its code exports, and
    /// iskillo can't read this one's without running it.
    OpenCodeIdUnknown,
    /// An OpenCode Plugin is turned off outside the Project's settings file,
    /// and only adding its id there could turn it on (which can install an
    /// npm package of that name on a teammate's machine).
    OpenCodeOffElsewhere,
    /// `[features] plugins = false` turns every Plugin off in Codex.
    CodexPluginsOff,
    /// The organization's settings decide, over every other file.
    Organization,
    /// Claude Code's own setting in the file a switch would write lists it a
    /// way iskillo doesn't write ([`Listing`]); changing it there is left to
    /// Claude Code's `/skills`.
    ClaudeCodeListing,
}

/// What the Harnesses load in one Scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Inventory {
    pub scope: Scope,
    /// The Harnesses whose columns are filled, in [`Harness`] order. Every
    /// [`Item`] has an entry for each of them where that Harness sees it.
    pub harnesses: Vec<Harness>,
    /// Skills, one group per Source, in the order they're shown.
    pub skills: Vec<SourceGroup>,
    /// MCP Servers, one group per place they're defined (see [`crate::mcp`]).
    pub mcp_servers: Vec<crate::mcp::McpGroup>,
    /// Things that couldn't be read, such as a link to a folder that's gone.
    /// Reported, never fatal.
    pub problems: Vec<Problem>,
    /// How many Skills that are on each Harness reaches through more than one
    /// path, one per Harness in [`Inventory::harnesses`]. OpenCode reads both the
    /// Library and Claude Code's folder, whose links point back into the
    /// Library, so it sees those Skills twice.
    pub seen_twice: Vec<SeenTwice>,
    /// Whether OpenCode reads `.claude/skills` (see [`crate::opencode`]),
    /// from its service settings, read once with the rest.
    #[serde(skip)]
    pub(crate) opencode_reads_claude: bool,
}

/// How many Skills that are on one Harness sees through more than one path.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SeenTwice {
    pub harness: Harness,
    pub skills: usize,
}

impl Inventory {
    /// How many Skills that are on `harness` sees through more than one path.
    pub fn seen_twice(&self, harness: Harness) -> usize {
        self.seen_twice
            .iter()
            .find(|count| count.harness == harness)
            .map_or(0, |count| count.skills)
    }

    /// Every Skill, group by group.
    pub fn all_skills(&self) -> impl Iterator<Item = &Item> {
        self.skills.iter().flat_map(|group| &group.items)
    }

    /// How many Skills are on in each Harness, over every group.
    pub fn skill_counts(&self) -> Vec<GroupCount> {
        counts(&self.harnesses, self.all_skills())
    }
}

/// The Items that came from one Source.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SourceGroup {
    /// Stable and unique in the inventory, like `orchestra` or
    /// `npx-skills:owner/repo`.
    pub id: String,
    pub source: Source,
    /// The folder these Items' files live in, as secondary text.
    pub place: Option<ShownPath>,
    /// Sorted by name.
    pub items: Vec<Item>,
    /// "x of y on", one per Harness in [`Inventory::harnesses`].
    pub counts: Vec<GroupCount>,
}

/// Where a group of Items came from. The UI words each kind in plain language.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Source {
    /// Installed with `npx skills` from a repository, as its lock file says.
    #[serde(rename_all = "camelCase")]
    NpxSkills {
        /// Usually `owner/repo` on GitHub.
        repository: String,
        url: Option<String>,
    },
    /// In the Library, but its lock file has no record of where from.
    Library,
    /// Installed by Orchestra into `~/.orchestra/skills`.
    Orchestra,
    /// Folders the user put (or linked) into a Harness's own Skills folder.
    Folder,
    /// Comes with a Plugin, which turns it on and off.
    #[serde(rename_all = "camelCase")]
    Plugin { plugin: String, marketplace: String },
    /// In the Project's own files (such as its `.claude/skills`), so only
    /// this Project has it. Teammates get it through git.
    Project,
}

/// One manageable thing: so far, a Skill.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Item {
    /// Stable and unique in the inventory: the group id, `/`, the folder name.
    pub id: String,
    pub kind: ItemKind,
    /// The name the Harness knows it by (its `SKILL.md` name).
    pub name: String,
    pub description: Option<String>,
    /// Orchestra's category folder, like `01-data-tools`.
    pub category: Option<String>,
    /// Where its files really are, after following links.
    pub folder: ShownPath,
    /// One entry per Harness that sees it, in [`Harness`] order.
    pub harnesses: Vec<HarnessEntry>,
    /// For each Harness in [`Inventory::harnesses`] without an entry, why it
    /// can't see this Item (shown as a dash, with the reason in its note).
    pub unseen: Vec<Unseen>,
}

impl Item {
    /// This Item's entry for `harness`, when that Harness sees it.
    pub fn entry(&self, harness: Harness) -> Option<&HarnessEntry> {
        self.harnesses.iter().find(|entry| entry.harness == harness)
    }
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum ItemKind {
    #[default]
    Skill,
    /// A Plugin (see [`crate::plugins`]); it has its own list.
    Plugin,
    /// An MCP Server (see [`crate::mcp`]); in [`Inventory::mcp_servers`].
    McpServer,
}

/// How one Harness sees an Item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessEntry {
    pub harness: Harness,
    pub state: State,
    pub placement: Placement,
    /// Every path the Harness reaches it through, its own folder first.
    pub seen_at: Vec<ShownPath>,
    /// At Project scope: whether this follows Everywhere or the Project has
    /// its own setting, and how a switch here saves. `None` Everywhere, and
    /// for Items managed elsewhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectSetting>,
    /// Claude Code only: how its `skillOverrides` lists a Skill that's on
    /// but not in full. `None` when listed in full, and when off.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub listing: Option<Listing>,
    /// Why it can't be switched here in this Scope, though the Harness has a
    /// switch for it (in a Project, its [`ProjectSetting`] says so too).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub no_switch: Option<NotPossible>,
    /// A pinned copy ([`Placement::Pinned`]) whose Library Skill is gone
    /// (uninstalled): there's nothing for Unpin to go back to, so the copy
    /// can only be removed (see [`crate::pins`]). Not sent when false.
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub library_gone: bool,
}

/// How Claude Code lists a Skill that's on, besides in full (`"on"`), per its
/// `skillOverrides` values. iskillo shows these and never writes them.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Listing {
    /// `"name-only"`: Claude sees its name, not its description; it's in the
    /// `/` menu.
    NameOnly,
    /// `"user-invocable-only"`: hidden from Claude, still in the `/` menu.
    UserInvocableOnly,
}

impl Listing {
    /// The words the UI and refusals use for it.
    pub fn words(self) -> &'static str {
        match self {
            Listing::NameOnly => "name only",
            Listing::UserInvocableOnly => "only when you ask for it",
        }
    }
}

impl HarnessEntry {
    /// Whether the Harness loads it, and through more than one path. Never
    /// for Claude Code, which loads each SKILL.md once (see
    /// [`claude_code`]'s module docs).
    pub(crate) fn seen_twice(&self) -> bool {
        self.harness != Harness::ClaudeCode && self.state == State::On && self.seen_at.len() > 1
    }
}

/// A Harness that doesn't see an Item, and why.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Unseen {
    pub harness: Harness,
    pub reason: UnseenReason,
}

/// Why a Harness doesn't see an Item. The UI words each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UnseenReason {
    /// It's in Orchestra's store, which this Harness doesn't read, and
    /// Orchestra didn't link it into this Harness's folder.
    OrchestraFolder,
    /// It comes with a Plugin for another Harness.
    #[serde(rename_all = "camelCase")]
    Plugin { harness: Harness },
    /// It's only in `folder`, which this Harness doesn't read.
    #[serde(rename_all = "camelCase")]
    OnlyIn { folder: ShownPath },
    /// The Harness uses a frozen copy pinned at `copy` instead (see
    /// [`crate::pins`]): that copy is an Item of its own.
    #[serde(rename_all = "camelCase")]
    Pinned { copy: ShownPath },
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum State {
    On,
    Off,
}

/// How an Item reaches a Harness (see the glossary's Placement).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum Placement {
    /// The Harness reads the Library folder directly.
    Native,
    /// A link (or junction) in the Harness's own folder points at it.
    Linked,
    /// A plain folder in the Harness's own folder.
    OwnFolder,
    /// A frozen copy of a Library Skill that iskillo pinned for this Harness
    /// (see [`crate::pins`]): a plain folder in its own folder that Library
    /// updates don't reach.
    Pinned,
    /// Something else turns it on and off, such as its Plugin. Shown, never
    /// switched here.
    ManagedElsewhere,
}

/// "x of y on" for one Harness. Items managed elsewhere aren't in `on` or
/// `of`: they're counted on their own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct GroupCount {
    pub harness: Harness,
    pub on: usize,
    pub of: usize,
    pub managed_elsewhere: usize,
}

impl GroupCount {
    pub fn new(harness: Harness, on: usize, of: usize, managed_elsewhere: usize) -> GroupCount {
        GroupCount {
            harness,
            on,
            of,
            managed_elsewhere,
        }
    }
}

/// Something the inventory couldn't read. The rest of it is still built.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Problem {
    /// A link (or junction) whose folder doesn't exist any more.
    #[serde(rename_all = "camelCase")]
    DanglingLink {
        harness: Harness,
        link: ShownPath,
        /// Where it points, as written in the link.
        target: String,
    },
    /// A settings or lock file that isn't valid JSON.
    #[serde(rename_all = "camelCase")]
    UnreadableFile { file: ShownPath, reason: String },
    /// A Pin whose copy isn't there any more (see [`crate::pins`]): at its
    /// place there's a link now (`replaced_by_link`: `npx skills update` or
    /// `remove` puts Claude Code's link back over a pinned copy), or nothing.
    /// Its record stays until the user forgets the Pin or pins again.
    #[serde(rename_all = "camelCase")]
    PinnedCopyReplaced {
        harness: Harness,
        skill: String,
        copy: ShownPath,
        replaced_by_link: bool,
    },
}

/// A Skill one Harness adapter found, before grouping.
pub(crate) struct Found {
    pub(crate) group_id: String,
    pub(crate) source: Source,
    pub(crate) place: Option<ShownPath>,
    pub(crate) item: Item,
}

pub(crate) struct Paths<'a> {
    pub(crate) home: &'a Path,
    /// The home, and where Codex and OpenCode keep their folders.
    pub(crate) homes: crate::detect::Homes,
    pub(crate) xdg_state_home: Option<&'a Path>,
    /// Claude Code's system folder, with the organization's settings.
    pub(crate) claude_code_system: &'a Path,
    /// Files as a change being planned leaves them, read instead of what's
    /// there now. Empty for the setup as it is.
    pub(crate) planned: &'a [FileWrite],
    /// iskillo's data folder, where Pin records are kept (see
    /// [`crate::pins`]).
    pub(crate) data_dir: &'a Path,
}

impl Paths<'_> {
    fn planned_write(&self, file: &Path) -> Option<&FileWrite> {
        self.planned
            .iter()
            .find(|write| folders::same_place(&write.file.path, file))
    }

    /// A settings file's text, read through [`crate::read`].
    pub(crate) fn text(&self, file: &Path) -> std::io::Result<String> {
        self.text_in(&Fence::none(), file)
    }

    /// A settings file's text, refused when it's a file of the Project in
    /// `fence` that leads outside it.
    pub(crate) fn text_in(&self, fence: &Fence, file: &Path) -> std::io::Result<String> {
        match self.planned_write(file) {
            Some(write) => {
                fence.check(file)?;
                write
                    .after
                    .clone()
                    .ok_or_else(|| std::io::ErrorKind::NotFound.into())
            }
            None => fence.settings(file),
        }
    }

    /// A settings file's JSON (see [`folder::json_of`]).
    pub(crate) fn json(&self, file: &Path) -> Result<Option<Value>, String> {
        folder::json_of(self.text(file))
    }

    /// A settings file's JSON, like [`Paths::text_in`].
    pub(crate) fn json_in(&self, fence: &Fence, file: &Path) -> Result<Option<Value>, String> {
        folder::json_of(self.text_in(fence, file))
    }

    /// Whether a settings file is there.
    pub(crate) fn has(&self, file: &Path) -> bool {
        match self.planned_write(file) {
            Some(write) => write.after.is_some(),
            None => crate::read::exists(file),
        }
    }
}

/// The Skills OpenCode finds deeper in its Skills folders than `inventory`
/// (from the same `paths`) lists, each with its folder, name and state.
pub(crate) fn opencode_deeper(
    paths: &Paths<'_>,
    inventory: &Inventory,
) -> Vec<(PathBuf, String, State)> {
    if !inventory.harnesses.contains(&Harness::OpenCode) {
        return Vec::new();
    }
    let home = paths.homes.canonical();
    let reads_claude = inventory.opencode_reads_claude;
    let read = |rel: &&&str| reads_claude || **rel != crate::opencode::CLAUDE_SKILLS;
    let mut folders: Vec<PathBuf> = description(Harness::OpenCode)
        .skill_folders
        .iter()
        .filter(read)
        .map(|rel| home.join(rel))
        .collect();
    let mut rules = opencode::read_rules(paths, &home, &mut Vec::new());
    if let Scope::Project(project) = &inventory.scope {
        let project = folder::canonical(project).unwrap_or_else(|_| project.clone());
        for rel in project::skill_folders(Harness::OpenCode)
            .iter()
            .filter(read)
        {
            folders.push(join(&project, rel));
        }
        rules.extend(project::read_opencode_project_rules(
            paths,
            &home,
            &project,
            &mut Vec::new(),
        ));
    }
    let mut deeper: Vec<(PathBuf, String, State)> = Vec::new();
    for found in folders
        .iter()
        .flat_map(|folder| crate::installed_scan::skill_folders(folder))
    {
        let (Ok(real), Some(name)) = (folder::canonical(&found), found.file_name()) else {
            continue;
        };
        let listed = inventory.all_skills().any(|item| item.folder.path == real);
        if !listed && !deeper.iter().any(|(known, _, _)| *known == real) {
            let name = name.to_string_lossy().into_owned();
            let state = crate::opencode::skill_state(&rules, &name);
            deeper.push((real, name, state));
        }
    }
    deeper.sort_by(|a, b| a.0.cmp(&b.0));
    deeper
}

pub(crate) fn build(paths: &Paths<'_>, scope: Scope) -> Inventory {
    let mut problems = Vec::new();
    let project = match &scope {
        Scope::Project(folder) => {
            Some(folder::canonical(folder).unwrap_or_else(|_| folder.clone()))
        }
        Scope::Global => None,
    };
    let mut found = claude_code::global_skills(paths, project.as_deref(), &mut problems);
    let mut harnesses = vec![Harness::ClaudeCode];
    if codex::on_machine(paths) {
        codex::add_global_skills(paths, &mut found, &mut problems);
        codex::add_plugin_skills(paths, project.as_deref(), &mut found);
        harnesses.push(Harness::Codex);
    }
    let opencode_reads_claude = {
        let home = paths.homes.canonical();
        opencode::reads_claude_skills(paths, &home, &mut problems)
    };
    if opencode::global_skills(paths, opencode_reads_claude, &mut found, &mut problems) {
        harnesses.push(Harness::OpenCode);
    }
    let pins = crate::pins::mark(paths, &mut found, &mut problems);
    if let Scope::Project(folder) = &scope {
        let folder = folder::canonical(folder).unwrap_or_else(|_| folder.clone());
        project::add_skills(
            paths,
            &folder,
            &harnesses,
            opencode_reads_claude,
            &mut found,
            &mut problems,
        );
        project::settle(paths, &folder, &mut found, &mut problems);
    }
    let mut skills = group(&harnesses, found);
    explain_unseen(paths.home, &harnesses, &mut skills);
    crate::pins::explain(paths.home, &pins, &harnesses, &mut skills);
    let seen_twice = harnesses
        .iter()
        .map(|&harness| SeenTwice {
            harness,
            skills: skills
                .iter()
                .flat_map(|group| &group.items)
                .filter(|item| item.entry(harness).is_some_and(HarnessEntry::seen_twice))
                .count(),
        })
        .collect();
    Inventory {
        scope,
        harnesses,
        skills,
        mcp_servers: Vec::new(),
        problems,
        seen_twice,
        opencode_reads_claude,
    }
}

/// The Library Skill whose folder (resolved) is `folder`, as an Item no
/// Harness sees, with the Source and id each Harness would give it. For a
/// Library Skill pinned in a Harness that reaches it only through a link
/// (Claude Code): once the link is replaced by the copy nothing else finds
/// it, and it would drop out of My setup (#82; see [`crate::pins`]).
pub(crate) fn unseen_library_skill(paths: &Paths<'_>, folder: &Path) -> Option<Found> {
    let home = folder::canonical(paths.home).unwrap_or_else(|_| paths.home.to_path_buf());
    let skill = folder::skill_md(folder)?;
    let folder_name = folder.file_name()?.to_string_lossy().into_owned();
    let entry = folder::Entry {
        folder_name: folder_name.clone(),
        seen_at: folder.to_path_buf(),
        resolved: folder.to_path_buf(),
        linked: false,
        skill,
    };
    let stores = sources::Stores::in_home(&home);
    // Its problems are reported where every Harness reads it.
    let lock = sources::read_lock(&home, paths.xdg_state_home, &mut Vec::new());
    let origin = sources::origin(&home, &stores, lock.as_ref(), &entry);
    if !matches!(origin.source, Source::NpxSkills { .. } | Source::Library) {
        return None;
    }
    Some(Found {
        item: Item {
            id: format!("{}/{folder_name}", origin.group_id),
            kind: ItemKind::Skill,
            name: entry.skill.name.unwrap_or(folder_name),
            description: entry.skill.description,
            category: origin.category,
            folder: folder::shown(&home, folder),
            harnesses: Vec::new(),
            unseen: Vec::new(),
        },
        group_id: origin.group_id,
        source: origin.source,
        place: origin.place,
    })
}

/// Groups found Skills by Source, in the order the UI shows them.
fn group(harnesses: &[Harness], found: Vec<Found>) -> Vec<SourceGroup> {
    let mut groups: Vec<SourceGroup> = Vec::new();
    for found in found {
        match groups.iter_mut().find(|g| g.id == found.group_id) {
            Some(group) => group.items.push(found.item),
            None => groups.push(SourceGroup {
                id: found.group_id,
                source: found.source,
                place: found.place,
                items: vec![found.item],
                counts: Vec::new(),
            }),
        }
    }
    for group in &mut groups {
        group
            .items
            .sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        group.counts = counts(harnesses, &group.items);
    }
    groups.sort_by(|a, b| {
        order(&a.source)
            .cmp(&order(&b.source))
            .then(a.id.cmp(&b.id))
    });
    groups
}

/// Fills in [`Item::unseen`]: for each Harness with a column but no entry,
/// why it can't see the Item.
fn explain_unseen(home: &Path, harnesses: &[Harness], groups: &mut [SourceGroup]) {
    let home = folder::canonical(home).unwrap_or_else(|_| home.to_path_buf());
    for group in groups {
        for item in &mut group.items {
            let Some(seen) = item.harnesses.first() else {
                continue;
            };
            let reason = match &group.source {
                Source::Orchestra => UnseenReason::OrchestraFolder,
                Source::Plugin { .. } => UnseenReason::Plugin {
                    harness: seen.harness,
                },
                _ => match seen.seen_at.first().and_then(|at| at.path.parent()) {
                    Some(parent) => UnseenReason::OnlyIn {
                        folder: folder::shown(&home, parent),
                    },
                    None => continue,
                },
            };
            item.unseen = harnesses
                .iter()
                .filter(|&&harness| item.entry(harness).is_none())
                .map(|&harness| Unseen {
                    harness,
                    reason: reason.clone(),
                })
                .collect();
        }
    }
}

/// In a Project, its own Skills first. Then other installers, repositories,
/// the user's own folders and Plugins: the order of the prototype.
fn order(source: &Source) -> u8 {
    match source {
        Source::Project => 0,
        Source::Orchestra => 1,
        Source::NpxSkills { .. } => 2,
        Source::Library => 3,
        Source::Folder => 4,
        Source::Plugin { .. } => 5,
    }
}

fn counts<'a>(harnesses: &[Harness], items: impl IntoIterator<Item = &'a Item>) -> Vec<GroupCount> {
    let mut counts: Vec<GroupCount> = harnesses
        .iter()
        .map(|&harness| GroupCount::new(harness, 0, 0, 0))
        .collect();
    for item in items {
        for count in &mut counts {
            let Some(entry) = item.entry(count.harness) else {
                continue;
            };
            if entry.placement == Placement::ManagedElsewhere {
                count.managed_elsewhere += 1;
            } else {
                count.of += 1;
                if entry.state == State::On {
                    count.on += 1;
                }
            }
        }
    }
    counts
}
