//! Plans: what a change will do, worked out before anything is written.
//!
//! Every operation that changes files comes in two steps. A `plan_*` method
//! reads the files and returns a [`Plan`]: an outcome summary, the list of
//! steps (Harness, change, file, sharing) the UI shows under "What will
//! happen", and the exact text each file will have afterwards.
//! [`Iskillo::apply`](crate::Iskillo::apply) then performs exactly that plan
//! through the safe-write pipeline, or nothing at all.
//!
//! A plan holds whole settings files, and settings hold secrets (an MCP
//! Server's `env` and `headers`, #51). So a plan serialized out of the core
//! (to the app's webview, as JSON) says only which files it writes and how,
//! never their text or the values it changes ([`FileWrite`]'s `Serialize`,
//! #79), and nothing deserializes a plan back in: a change is applied from a
//! plan the core made, kept where it was made (the app keeps the plans it
//! shows, `app/src-tauri/src/shown.rs`).

use crate::config_doc::{Format, KeyEdit};
use crate::inventory::ItemKind;
use crate::{Harness, ShownPath};
use serde::{Deserialize, Serialize, Serializer};
use std::path::PathBuf;

/// A change worked out but not yet made. Serialized without any file's
/// contents (see [`FileWrite`]), and never deserialized.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plan {
    /// The outcome in one plain sentence, such as "Turn off chart-maker in
    /// Claude Code everywhere." (English, for the command line; the UI words
    /// it from [`Plan::steps`].)
    pub summary: String,
    /// One step per Harness, change and file, in order.
    pub steps: Vec<Step>,
    /// Exactly what apply writes: each file's text as it was read when
    /// planning, and the text it will have afterwards. Serialized by name
    /// only.
    pub files: Vec<FileWrite>,
    /// The folders and links it adds, removes or moves (Install, Uninstall,
    /// and their Undo).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub folders: Vec<FolderWrite>,
    /// For a plan that undoes an Activity entry, that entry's id. Applying it
    /// marks the entry undone instead of adding a new one.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub undoes: Option<u64>,
    /// What the change could also reach that iskillo can't check.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub notes: Vec<PlanNote>,
}

/// Something a plan could also do that iskillo can't see. The UI words each
/// one; [`std::fmt::Display`] gives the command line's words.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PlanNote {
    /// It removes `key`, which `harness` would also read for Skills in
    /// folders iskillo doesn't look in: a Project it doesn't know, or a
    /// subfolder's `.claude/skills` (Claude Code reads those as files there
    /// are touched).
    #[serde(rename_all = "camelCase")]
    MayReachUnseen { harness: Harness, key: String },
    /// It writes `file`, `harness`'s one Just-me file for the whole git
    /// repository `repository` (its folder's name): every folder of it, and
    /// its worktrees, read it, not only the Project it was asked for.
    #[serde(rename_all = "camelCase")]
    AppliesToRepository {
        harness: Harness,
        repository: String,
        file: ShownPath,
    },
    /// A Claude Code Pin of `skill` (see [`crate::pins`]): `npx skills
    /// update` and `remove` put Claude Code's link back over the pinned
    /// copy, replacing it.
    #[serde(rename_all = "camelCase")]
    NpxSkillsReplacesPin { harness: Harness, skill: String },
    /// A Codex Pin of `skill` recorded before iskillo kept the state the
    /// Library entry had when it was pinned (see [`crate::pins`]): Pin again
    /// or Forget gives the Library entry (or the copy) the state `harness`'s
    /// rules for every Skill of that name give it, `on` or off.
    #[serde(rename_all = "camelCase")]
    EarlierStateGuessed {
        harness: Harness,
        skill: String,
        on: bool,
    },
    /// A Pin's copy of `skill` leaves out what the Library folder holds
    /// besides plain files (see [`crate::folders`]): the `links` in it and
    /// its `empty_folders`, by path from the Skill's folder.
    #[serde(rename_all = "camelCase")]
    CopyLeavesOut {
        harness: Harness,
        skill: String,
        links: Vec<String>,
        empty_folders: Vec<String>,
    },
}

impl std::fmt::Display for PlanNote {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            PlanNote::MayReachUnseen { harness, key } => write!(
                f,
                "{harness} also reads \u{201c}{key}\u{201d} for skills in folders iskillo doesn't look in (a project it doesn't know, or a subfolder's .claude/skills); removing it reaches those too."
            ),
            PlanNote::AppliesToRepository {
                harness,
                repository,
                file,
            } => write!(
                f,
                "{harness} keeps one Just-me file for all of {repository} ({}), so this applies to all of {repository}: its other folders and worktrees too.",
                file.shown
            ),
            PlanNote::NpxSkillsReplacesPin { harness, skill } => write!(
                f,
                "`npx skills update` and `npx skills remove` replace {harness}'s pinned copy of {skill} with its link to your library again; iskillo then says the copy was replaced. A Codex pin isn't affected."
            ),
            PlanNote::EarlierStateGuessed { harness, skill, on } => write!(
                f,
                "{skill} was pinned by an earlier iskillo, which didn't note whether it was on in {harness}. This change leaves it {} in {harness}, going by {harness}'s settings for every skill named {skill}.",
                if *on { "on" } else { "off" }
            ),
            PlanNote::CopyLeavesOut {
                harness,
                skill,
                links,
                empty_folders,
            } => {
                let mut parts = Vec::new();
                if !links.is_empty() {
                    parts.push(format!("its links ({})", links.join(", ")));
                }
                if !empty_folders.is_empty() {
                    parts.push(format!("its empty folders ({})", empty_folders.join(", ")));
                }
                write!(
                    f,
                    "The copy of {skill} pinned for {harness} has only its plain files: it leaves out {}.",
                    parts.join(" and ")
                )
            }
        }
    }
}

impl Plan {
    /// The Harness whose file is shown as `file` in this plan, for wording a
    /// refusal about that file.
    pub fn harness_of(&self, file: &str) -> Option<Harness> {
        self.steps
            .iter()
            .find(|step| step.file.shown == file)
            .and_then(|step| step.harness)
    }

    /// Whether it would leave every file and folder as it is: no file it
    /// writes carries an edit. Such a plan is refused when planned rather
    /// than reported as a change.
    pub fn changes_nothing(&self) -> bool {
        self.folders.is_empty() && self.files.iter().all(|write| write.edits.is_empty())
    }

    /// The first file a step saves Shared via git, for a Project change.
    pub fn first_shared_file(&self) -> Option<&ShownPath> {
        self.steps
            .iter()
            .find(|step| step.sharing == Some(Sharing::SharedViaGit))
            .map(|step| &step.file)
    }

    /// Whether `other` makes exactly the change this plan makes: the same
    /// steps, and the same keys of the same files going from the same values
    /// to the same values. The rest of each file's text may differ, so an
    /// outside edit elsewhere in a file doesn't count.
    pub fn same_change_as(&self, other: &Plan) -> bool {
        let same_edit = |a: &KeyEdit, b: &KeyEdit| {
            a.path == b.path
                && a.before == b.before
                && a.after == b.after
                && a.element.is_some() == b.element.is_some()
        };
        self.steps == other.steps
            && self.undoes == other.undoes
            && self.folders == other.folders
            && self.files.len() == other.files.len()
            && self.files.iter().zip(&other.files).all(|(a, b)| {
                a.file == b.file
                    && a.format == b.format
                    && a.before.is_some() == b.before.is_some()
                    && a.edits.len() == b.edits.len()
                    && a.edits.iter().zip(&b.edits).all(|(a, b)| same_edit(a, b))
            })
    }
}

/// One thing a plan does: a change to one Item in one Harness, written to one
/// file.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct Step {
    /// The Harness it's for; `None` for the Library itself (its folder and
    /// lock file), which every Harness that reads it shares.
    pub harness: Option<Harness>,
    pub change: Change,
    /// The file the change is written to.
    pub file: ShownPath,
    /// Who the setting reaches, for a Project setting. `None` at Global
    /// scope: the user's own settings for that Harness.
    pub sharing: Option<Sharing>,
    /// The Project the change is for; `None` for a change everywhere.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub project: Option<ShownPath>,
    /// What kind of Item it changes. A Skill unless said otherwise (and then
    /// left out), so Activity written before Plugins existed still reads.
    #[serde(default, skip_serializing_if = "is_skill")]
    pub kind: ItemKind,
}

fn is_skill(kind: &ItemKind) -> bool {
    *kind == ItemKind::Skill
}

/// What a step does to an Item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Change {
    /// Turn on the Item named `item`.
    TurnOn { item: String },
    /// Turn off the Item named `item`.
    TurnOff { item: String },
    /// Drop a Project's own setting for the Item named `item`, so it follows
    /// the Everywhere setting there again ("Use Everywhere setting").
    UseEverywhere { item: String },
    /// Put a Project's own setting for the Item named `item` back (undoing
    /// [`Change::UseEverywhere`]).
    SetForProject { item: String },
    /// Add the Skill named `item` to the Library: its folder, or its record
    /// in the lock file.
    AddToLibrary { item: String },
    /// Remove the Skill named `item` from the Library (undoing
    /// [`Change::AddToLibrary`]).
    RemoveFromLibrary { item: String },
    /// Link the Library Skill named `item` into the Harness's own folder.
    Link { item: String },
    /// Remove that link (undoing [`Change::Link`]), or a link to a Library
    /// Skill being uninstalled.
    Unlink { item: String },
    /// Uninstall the Library Skill named `item`: move its folder out of the
    /// Library (into iskillo's data folder), or remove its lock record.
    Uninstall { item: String },
    /// Put the Library Skill named `item` back (undoing
    /// [`Change::Uninstall`]).
    Reinstall { item: String },
    /// Remove the settings about the Skill named `item` from a file, as
    /// Uninstall does: it's gone, so they'd be about nothing.
    ClearSetting { item: String },
    /// Put those settings back (undoing [`Change::ClearSetting`]).
    RestoreSetting { item: String },
    /// Add the Plugin or MCP Server named `item` to a Harness: its files, its
    /// definition, or the marketplace iskillo installs Claude Code Plugins
    /// from (Install, #31).
    AddItem { item: String },
    /// Take it out again (undoing [`Change::AddItem`]).
    RemoveItem { item: String },
    /// Pin a frozen copy of the Library Skill named `item` for the Harness
    /// (see [`crate::pins`]): its link is replaced by the copy, or the copy
    /// goes into the Harness's own folder.
    Pin { item: String },
    /// Take that copy away again and let the Library reach the Harness
    /// (undoing [`Change::Pin`]).
    Unpin { item: String },
    /// Forget a Pin whose copy is gone: only its record is removed.
    ForgetPin { item: String },
    /// Put a forgotten Pin's record back (undoing [`Change::ForgetPin`]).
    RememberPin { item: String },
    /// Remove a pinned copy of the Skill named `item` whose Library folder
    /// is gone (it was uninstalled): the copy is moved aside, kept for the
    /// Undo, and its Pin record goes (#82).
    RemovePinnedCopy { item: String },
    /// Put that copy and its record back (undoing
    /// [`Change::RemovePinnedCopy`]).
    RestorePinnedCopy { item: String },
}

impl Change {
    /// The change that reverses this one.
    pub fn reversed(&self) -> Change {
        match self {
            Change::TurnOn { item } => Change::TurnOff { item: item.clone() },
            Change::TurnOff { item } => Change::TurnOn { item: item.clone() },
            Change::UseEverywhere { item } => Change::SetForProject { item: item.clone() },
            Change::SetForProject { item } => Change::UseEverywhere { item: item.clone() },
            Change::AddToLibrary { item } => Change::RemoveFromLibrary { item: item.clone() },
            Change::RemoveFromLibrary { item } => Change::AddToLibrary { item: item.clone() },
            Change::Link { item } => Change::Unlink { item: item.clone() },
            Change::Unlink { item } => Change::Link { item: item.clone() },
            Change::Uninstall { item } => Change::Reinstall { item: item.clone() },
            Change::Reinstall { item } => Change::Uninstall { item: item.clone() },
            Change::ClearSetting { item } => Change::RestoreSetting { item: item.clone() },
            Change::RestoreSetting { item } => Change::ClearSetting { item: item.clone() },
            Change::AddItem { item } => Change::RemoveItem { item: item.clone() },
            Change::RemoveItem { item } => Change::AddItem { item: item.clone() },
            Change::Pin { item } => Change::Unpin { item: item.clone() },
            Change::Unpin { item } => Change::Pin { item: item.clone() },
            Change::ForgetPin { item } => Change::RememberPin { item: item.clone() },
            Change::RememberPin { item } => Change::ForgetPin { item: item.clone() },
            Change::RemovePinnedCopy { item } => Change::RestorePinnedCopy { item: item.clone() },
            Change::RestorePinnedCopy { item } => Change::RemovePinnedCopy { item: item.clone() },
        }
    }

    /// The name of the Item it changes.
    pub fn item(&self) -> &str {
        match self {
            Change::TurnOn { item }
            | Change::TurnOff { item }
            | Change::UseEverywhere { item }
            | Change::SetForProject { item }
            | Change::AddToLibrary { item }
            | Change::RemoveFromLibrary { item }
            | Change::Link { item }
            | Change::Unlink { item }
            | Change::Uninstall { item }
            | Change::Reinstall { item }
            | Change::ClearSetting { item }
            | Change::RestoreSetting { item }
            | Change::AddItem { item }
            | Change::RemoveItem { item }
            | Change::Pin { item }
            | Change::Unpin { item }
            | Change::ForgetPin { item }
            | Change::RememberPin { item }
            | Change::RemovePinnedCopy { item }
            | Change::RestorePinnedCopy { item } => item,
        }
    }
}

/// Who a Project setting reaches (see the glossary).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Sharing {
    JustMe,
    SharedViaGit,
}

/// One file a plan writes, with its text before and after.
///
/// Serialized, it's only `{ file, format, writes }`, where `writes` is
/// `"creates"`, `"changes"` or `"removes"`: never `before`, `after` or the
/// values in `edits`, which are the file's contents and can hold secrets
/// (#79). It has no `Deserialize`, so a plan can't come back in from outside
/// the core.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FileWrite {
    pub file: ShownPath,
    pub format: Format,
    /// The text read when planning; `None` when the file didn't exist. Apply
    /// refuses to write if the file no longer has exactly this text.
    pub before: Option<String>,
    /// The text it will have; `None` to remove it (only Undo of a change that
    /// created the file does that).
    pub after: Option<String>,
    /// The keys this write changes, kept in Activity so the change can be
    /// undone on its own later.
    pub edits: Vec<KeyEdit>,
}

/// What a [`FileWrite`] does to its file, as a serialized plan says it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
enum Writes {
    /// The file isn't there yet.
    Creates,
    /// The file is there and stays, edited.
    Changes,
    /// The file goes (only an Undo of a change that created it).
    Removes,
}

impl Serialize for FileWrite {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        /// The only fields that leave the core: no text, no value.
        #[derive(Serialize)]
        struct Shown<'a> {
            file: &'a ShownPath,
            format: Format,
            writes: Writes,
        }
        let writes = match (&self.before, &self.after) {
            (_, None) => Writes::Removes,
            (None, Some(_)) => Writes::Creates,
            (Some(_), Some(_)) => Writes::Changes,
        };
        Shown {
            file: &self.file,
            format: self.format,
            writes,
        }
        .serialize(serializer)
    }
}

/// A folder or link a plan adds, removes or moves. Install adds them; its
/// Undo removes them, refusing if they changed since. Uninstall removes links
/// and moves the Library folder aside into iskillo's data folder; its Undo
/// moves the folder back and makes the links again. Fix duplicates adds and
/// removes links (and makes the folder they go in); its Undo reverses them,
/// refusing if they changed since.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum FolderWrite {
    /// Copies the plain files in `from` (a checked copy) into the new folder
    /// `at`. Both must have the git tree hash `hash`, so what lands is
    /// exactly what was checked (ADR 0005).
    #[serde(rename_all = "camelCase")]
    AddFolder {
        at: ShownPath,
        from: PathBuf,
        hash: String,
    },
    /// Removes the folder `at`, which must still have the git tree hash
    /// `hash`.
    #[serde(rename_all = "camelCase")]
    RemoveFolder { at: ShownPath, hash: String },
    /// Makes a link at `at` (a junction on Windows) to the folder `target`.
    #[serde(rename_all = "camelCase")]
    AddLink { at: ShownPath, target: PathBuf },
    /// Removes the link at `at`, which must still hold exactly `target`. The
    /// folder it points to stays.
    #[serde(rename_all = "camelCase")]
    RemoveLink { at: ShownPath, target: PathBuf },
    /// Moves the folder `at`, which must still have the git tree hash `hash`,
    /// into iskillo's data folder at `kept` (relative to the data folder,
    /// with `/`), where it stays, exactly as it was, for the Undo. `kept` is
    /// `None` in a plan: [`Iskillo::apply`](crate::Iskillo::apply) picks
    /// `backups/<entry id>/folders/<n>-<name>` and the Activity entry records
    /// it (Uninstall).
    #[serde(rename_all = "camelCase")]
    MoveAside {
        at: ShownPath,
        hash: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        kept: Option<String>,
    },
    /// Moves the folder kept at `kept` in iskillo's data folder back to `at`,
    /// where nothing may be by then; it must still have the git tree hash
    /// `hash` (undoing [`FolderWrite::MoveAside`]).
    #[serde(rename_all = "camelCase")]
    MoveBack {
        at: ShownPath,
        hash: String,
        kept: String,
    },
    /// Makes the empty folder `at`, for the links a change puts in it.
    #[serde(rename_all = "camelCase")]
    MakeFolder { at: ShownPath },
    /// Removes the folder `at` if it's empty by then (undoing
    /// [`FolderWrite::MakeFolder`]); one that holds anything stays.
    #[serde(rename_all = "camelCase")]
    RemoveEmptyFolder { at: ShownPath },
}

impl FolderWrite {
    /// The folder or link it writes.
    pub fn at(&self) -> &ShownPath {
        match self {
            FolderWrite::AddFolder { at, .. }
            | FolderWrite::RemoveFolder { at, .. }
            | FolderWrite::AddLink { at, .. }
            | FolderWrite::RemoveLink { at, .. }
            | FolderWrite::MoveAside { at, .. }
            | FolderWrite::MoveBack { at, .. }
            | FolderWrite::MakeFolder { at }
            | FolderWrite::RemoveEmptyFolder { at } => at,
        }
    }
}
