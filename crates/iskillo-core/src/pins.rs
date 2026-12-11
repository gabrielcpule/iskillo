//! Pin a copy (#26): freeze one Harness's copy of a Library Skill, so Library
//! updates no longer reach it there.
//!
//! How each Harness gets a frozen copy, and why it's the only way that keeps
//! every Skill name loaded once:
//!
//! - **Claude Code (Linked).** It doesn't read the Library; `npx skills`
//!   links each Skill into `~/.claude/skills`. Pin replaces that link with a
//!   plain copy of the Library folder under the same name, so its
//!   `skillOverrides` key (the folder entry's name, see
//!   [`crate::inventory::claude_code`]) and its on/off state stay as they
//!   were. Claude Code reads only `~/.claude/skills` everywhere, so it still
//!   loads one Skill of that name. Offered only when the link is the one
//!   path Claude Code reaches the Skill through: another entry leading to
//!   the same Library folder would keep loading the live one.
//! - **Codex (native reader).** Codex reads the Library itself, and its own
//!   `$CODEX_HOME/skills` too ("Deprecated user skills location ... kept for
//!   backward compatibility", `codex-rs/ext/skills/src/host_roots.rs`,
//!   openai/codex at aa7be69). It keeps two Skills of the same name from
//!   different paths (`merge_host_skill_root_snapshots` in
//!   `codex-rs/ext/skills/src/loader/host_merge.rs` drops duplicates by
//!   `SKILL.md` path only) and leaves out every path its `[[skills.config]]`
//!   rules disable (`SkillConfigRules::resolve_disabled_paths` in
//!   `codex-rs/config/src/skills_config.rs`, the last matching rule winning;
//!   `SkillLoadOutcome::is_skill_enabled` in `ext/skills/src/host_outcome.rs`).
//!   So Pin turns the Library entry off in Codex with a path rule for its
//!   `SKILL.md` (Codex's own off switch, as [`Iskillo::codex_switch`] writes
//!   it) and puts the copy in `~/.codex/skills`, giving the copy a path rule
//!   of its own only where Codex's name rules would otherwise give it another
//!   state than the Library entry had. Codex then sees one Skill of that
//!   name, the copy. The switch is written before the copy is made (see
//!   [`crate::writes`]), so a change that stops halfway leaves the Library
//!   entry off, never both on.
//! - **OpenCode: not available.** It reads the Library and its own folder
//!   too, but keeps one Skill per id, the folder name, preferring its own
//!   folder (see [`crate::opencode`]), and its off switch is a permission
//!   rule keyed by that id. A copy can't have the Library entry's name
//!   without replacing it under the same switch, so the Library entry can't
//!   be turned off while the copy is on.
//! - **Claude Code while OpenCode reads `~/.claude/skills`: not available.**
//!   OpenCode would find the pinned copy there beside the Library's folder of
//!   the same name, a second Skill of that name for it to choose between
//!   (until the user stops it reading Claude Code's folder; see
//!   [`crate::duplicates`]).
//!
//! Pins are Everywhere only (a Harness's own global folder) and only for
//! Library Skills (`npx skills` or iskillo's Library): another installer's
//! Skill, a Plugin's, or a plain folder isn't the Library's to pin.
//!
//! Each Pin is recorded in iskillo's data folder ([`PINS_FILE`]): which
//! Harness, the copy's place, the Library folder it came from, Claude Code's
//! link as it was written, and since when. The record is one of the Plan's
//! files, written with the copy through [`crate::writes`] (backed up, in the
//! same Activity entry), so the entry's Undo takes both back. The inventory
//! reads the records (as a planned change leaves them, like every settings
//! file) to show a pinned copy as [`Placement::Pinned`] and the Library entry
//! as [`UnseenReason::Pinned`] in that Harness. A record whose copy is gone
//! (or is a link now) is a [`Problem::PinnedCopyReplaced`] and the Skill's
//! [`PinState::Replaced`]: the user forgets the Pin
//! ([`Iskillo::plan_forget_pin`]) or pins again.
//!
//! A Codex record keeps the state the Library entry had in Codex when it was
//! pinned (`libraryOn`), since Pin's own path rule turns it off (#82): Pin
//! again gives the new copy that state, and Forget takes Pin's switches away
//! (the copy's path rules, and the Library entry's own back to that state),
//! so a user who deleted the copy gets the Library's Skill back. A record
//! from before iskillo kept it goes by Codex's rules for every Skill of that
//! name instead (on, unless a rule by name turns it off), and the plan says
//! that's a guess ([`crate::PlanNote::EarlierStateGuessed`]).
//!
//! Unpin moves the copy aside into iskillo's data folder (kept for the Undo,
//! with any edits made to it) and puts back what Pin replaced: Claude Code's
//! link, holding exactly what it held; in Codex, the copy's path rules go and
//! the Library entry gets the copy's state.
//!
//! What Library updates don't reach, and what they do: the copy is its own
//! folder, so an update that rewrites the Library folder doesn't change it,
//! and Item Updates name the Harnesses with a pinned copy
//! ([`crate::ItemUpdate::pinned`]). But `npx skills update` and `remove`
//! also reinstall into every AI tool they find: for Claude Code (not one of
//! its "universal" agents) `createSymlink` removes whatever is at
//! `~/.claude/skills/<name>`, a real folder included, and makes the link
//! again (vercel-labs/skills at 71e158f, `src/agents/installer.ts`
//! lines 283-314 and 443; `src/remove.ts` line 517). So a Claude Code pin of
//! a Skill `npx skills` manages holds only until the next `npx skills
//! update` or `remove`: the UI and the CLI say so before pinning, and the
//! inventory reports the copy replaced afterwards. A Codex pin isn't
//! touched: its copy is in `~/.codex/skills`, which `npx skills` doesn't
//! write. Uninstall leaves pinned copies where they
//! are and names them ([`crate::UninstallPlan::pinned`]): they're the user's
//! frozen choice.

use crate::config_doc::Format;
use crate::detail::Installer;
use crate::detect::{description, join};
use crate::folders;
use crate::inventory::folder as inv_folder;
use crate::inventory::{
    Found, Inventory, Item, ItemKind, Paths, Placement, Problem, Scope, Source, SourceGroup, State,
    Unseen, UnseenReason, codex,
};
use crate::plan::{Change, FileWrite, FolderWrite, Plan, PlanNote, Step};
use crate::turn::{Edited, codex_switch_into, drop_codex_path_rules};
use crate::{Harness, Iskillo, ShownPath, library, opencode};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// Where Pin records are kept, inside iskillo's data folder.
pub const PINS_FILE: &str = "pins.json";

/// The records file's format.
const FILE_VERSION: u64 = 1;

/// One Pin, as kept in [`PINS_FILE`] under `pins`, keyed by
/// `<harness>:<copy>`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct PinRecord {
    pub(crate) harness: Harness,
    /// The Skill's name.
    pub(crate) skill: String,
    /// The frozen copy's folder.
    pub(crate) copy: PathBuf,
    /// The Library folder it was copied from (`~/.agents/skills/<name>`).
    pub(crate) library: PathBuf,
    /// Claude Code: the link Pin replaced, as it was written, made again by
    /// Unpin.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) link: Option<PathBuf>,
    /// Codex: whether the Library entry was on there when it was first
    /// pinned (Pin's own path rule turns it off), so Pin again gives the new
    /// copy that state and Forget gives it back to the Library entry. `None`
    /// for Claude Code, and for a Codex Pin recorded before iskillo kept it
    /// (#82): see [`earlier_codex_state`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub(crate) library_on: Option<bool>,
    /// When it was pinned (RFC 3339).
    pub(crate) since: String,
}

impl PinRecord {
    fn key(&self) -> String {
        record_key(self.harness, &self.copy)
    }

    /// Whether the copy is still there: a plain folder, not a link.
    fn live(&self) -> bool {
        !folders::is_link(&self.copy) && self.copy.is_dir()
    }

    /// Whether the Library folder it was copied from is gone (uninstalled):
    /// nothing for Unpin to go back to.
    fn library_gone(&self) -> bool {
        folders::is_link(&self.library) || !self.library.is_dir()
    }

    /// The Library folder, resolved, as the inventory has Items' folders.
    /// Gone (uninstalled), the path it would have, through any link above
    /// it (`~/.agents` from dotfiles): Pin wrote its Codex rules by that.
    fn library_real(&self) -> PathBuf {
        real_place(&self.library)
    }

    /// The copy's folder, resolved, as for [`Self::library_real`].
    fn copy_real(&self) -> PathBuf {
        real_place(&self.copy)
    }

    /// Whether this records a Pin of `item` in its Harness: `item` is the
    /// Library Skill it was copied from, or the copy itself.
    fn about(&self, item: &Item) -> bool {
        item.folder.path == self.library_real() || item.folder.path == self.copy_real()
    }
}

/// A record's folder (`place`), resolved: through any link above it, but
/// never through a link at the place itself. Pin's copy and the Library
/// folder it copied are plain folders, so a link there now is something
/// else's (Make available's, or the user's own Skill linked in), never the
/// Pin's.
fn real_place(place: &Path) -> PathBuf {
    match (folders::is_link(place), place.parent(), place.file_name()) {
        (true, Some(parent), Some(name)) => folders::real_path_to_be(parent).join(name),
        _ => inv_folder::canonical(place).unwrap_or_else(|_| folders::real_path_to_be(place)),
    }
}

fn record_key(harness: Harness, copy: &Path) -> String {
    let harness = match harness {
        Harness::ClaudeCode => "claude",
        Harness::Codex => "codex",
        Harness::OpenCode => "opencode",
    };
    format!("{harness}:{}", copy.display())
}

/// The records in a [`PINS_FILE`]'s text (`None`: no file). A record that
/// isn't in this format is left out.
fn records_in(text: Option<&str>) -> Result<Vec<PinRecord>, String> {
    /// The records file, as far as iskillo reads it.
    #[derive(Deserialize)]
    struct RecordsFile {
        version: Option<u64>,
        #[serde(default)]
        pins: std::collections::BTreeMap<String, Kept>,
    }
    /// A record, or something else (left out).
    #[derive(Deserialize)]
    #[serde(untagged)]
    enum Kept {
        Record(PinRecord),
        Other(serde::de::IgnoredAny),
    }
    let Some(text) = text else {
        return Ok(Vec::new());
    };
    let file: RecordsFile = crate::parse::json(text).map_err(String::from)?;
    if file.version != Some(FILE_VERSION) {
        return Ok(Vec::new());
    }
    Ok(file
        .pins
        .into_values()
        .filter_map(|kept| match kept {
            Kept::Record(record) => Some(record),
            Kept::Other(_) => None,
        })
        .collect())
}

/// Every Pin record, from `paths` (as a planned change leaves the records).
/// A records file that can't be read is a problem; no Pins then.
fn all_records(paths: &Paths<'_>, problems: &mut Vec<Problem>) -> Vec<PinRecord> {
    let file = paths.data_dir.join(PINS_FILE);
    let text = match paths.text(&file) {
        Ok(text) => Some(text),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
        Err(e) => {
            problems.push(Problem::UnreadableFile {
                file: inv_folder::shown(paths.home, &file),
                reason: e.to_string(),
            });
            return Vec::new();
        }
    };
    match records_in(text.as_deref()) {
        Ok(records) => records,
        Err(reason) => {
            problems.push(Problem::UnreadableFile {
                file: inv_folder::shown(paths.home, &file),
                reason,
            });
            Vec::new()
        }
    }
}

/// Marks each pinned copy's entry [`Placement::Pinned`] (with
/// [`HarnessEntry::library_gone`](crate::inventory::HarnessEntry::library_gone)
/// once its Library Skill is uninstalled), and takes the
/// Library entry out of Codex where Codex uses a pinned copy instead (it's
/// off there, which is Pin's doing). A record whose copy isn't there any
/// more (`npx skills update` put Claude Code's link back over it, say) is a
/// [`Problem::PinnedCopyReplaced`], never dropped silently. A Library Skill
/// no Harness finds any more (pinned in Claude Code, which reached it only
/// through the link Pin replaced) is added without Harnesses, so it stays
/// listed with why (#82). Returns the Pins it found copies for.
pub(crate) fn mark(
    paths: &Paths<'_>,
    found: &mut Vec<Found>,
    problems: &mut Vec<Problem>,
) -> Vec<PinRecord> {
    let mut marked = Vec::new();
    for record in all_records(paths, problems) {
        if !record.live() {
            problems.push(Problem::PinnedCopyReplaced {
                harness: record.harness,
                skill: record.skill.clone(),
                copy: inv_folder::shown(paths.home, &record.copy),
                replaced_by_link: folders::is_link(&record.copy),
            });
            continue;
        }
        let copy = record.copy_real();
        let mut is_there = false;
        for found in found.iter_mut() {
            if found.item.folder.path != copy {
                continue;
            }
            for entry in &mut found.item.harnesses {
                if entry.harness == record.harness && entry.placement == Placement::OwnFolder {
                    entry.placement = Placement::Pinned;
                    // Uninstalled since: the copy can only be removed (#82).
                    entry.library_gone = record.library_gone();
                    is_there = true;
                }
            }
        }
        if !is_there {
            continue;
        }
        // The Library Skill stays listed where nothing else finds it any
        // more (Claude Code alone reached it, through the link Pin replaced).
        let library = record.library_real();
        if !record.library_gone()
            && !found.iter().any(|f| f.item.folder.path == library)
            && let Some(unseen) = crate::inventory::unseen_library_skill(paths, &library)
        {
            found.push(unseen);
        }
        if record.harness == Harness::Codex {
            let library = record.library_real();
            for found in found.iter_mut() {
                if found.item.folder.path == library {
                    found.item.harnesses.retain(|entry| {
                        !(entry.harness == Harness::Codex && entry.state == State::Off)
                    });
                }
            }
        }
        marked.push(record);
    }
    marked
}

/// Says why a Harness doesn't show a Library Skill it has a pinned copy of:
/// [`UnseenReason::Pinned`].
pub(crate) fn explain(
    home: &Path,
    pins: &[PinRecord],
    harnesses: &[Harness],
    groups: &mut [SourceGroup],
) {
    let home = inv_folder::canonical(home).unwrap_or_else(|_| home.to_path_buf());
    for record in pins {
        if !harnesses.contains(&record.harness) {
            continue;
        }
        let library = record.library_real();
        for item in groups.iter_mut().flat_map(|group| group.items.iter_mut()) {
            if item.folder.path != library || item.entry(record.harness).is_some() {
                continue;
            }
            let reason = UnseenReason::Pinned {
                copy: inv_folder::shown(&home, &record.copy),
            };
            match item.unseen.iter_mut().find(|u| u.harness == record.harness) {
                Some(unseen) => unseen.reason = reason,
                None => {
                    item.unseen.push(Unseen {
                        harness: record.harness,
                        reason,
                    });
                    item.unseen.sort_by_key(|u| u.harness);
                }
            }
        }
    }
}

/// Why a Pin or Unpin couldn't be planned. Nothing was changed. The UI words
/// each one (as the reason Pin isn't available in a Harness).
#[derive(Debug, Clone, PartialEq, Eq, Serialize, thiserror::Error)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum PinError {
    #[error("there's no skill {item}")]
    #[serde(rename_all = "camelCase")]
    NotFound { item: String },
    #[error("{harness} doesn't load {item}")]
    #[serde(rename_all = "camelCase")]
    NotSeen { item: String, harness: Harness },
    #[error("{item} was installed by {}, which keeps it updated, so iskillo doesn't pin it", .installer.name())]
    #[serde(rename_all = "camelCase")]
    InstalledBy { item: String, installer: Installer },
    #[error(
        "{item} comes with the {plugin} plugin, which keeps it updated, so iskillo doesn't pin it"
    )]
    #[serde(rename_all = "camelCase")]
    ComesWithPlugin { item: String, plugin: String },
    #[error(
        "{item} isn't in your library ({}): it's already a plain folder that library updates don't reach",
        .folder.shown
    )]
    #[serde(rename_all = "camelCase")]
    NotInLibrary { item: String, folder: ShownPath },
    #[error("{item} is already pinned in {harness} ({})", .copy.shown)]
    #[serde(rename_all = "camelCase")]
    AlreadyPinned {
        item: String,
        harness: Harness,
        copy: ShownPath,
    },
    #[error("{item} isn't pinned in {harness}")]
    #[serde(rename_all = "camelCase")]
    NotPinned { item: String, harness: Harness },
    #[error(
        "{harness} doesn't reach {item} through a link in its own skills folder, so there's no link to replace with a copy"
    )]
    #[serde(rename_all = "camelCase")]
    NotLinked { item: String, harness: Harness },
    #[error(
        "{harness} doesn't read {item} straight from your library, so there's nothing to turn off there for a copy"
    )]
    #[serde(rename_all = "camelCase")]
    NotNative { item: String, harness: Harness },
    #[error(
        "{harness} reaches {item} through more than one path ({}), so a copy at one of them would still leave the library's copy loaded",
        .through.iter().map(|p| p.shown.as_str()).collect::<Vec<_>>().join(", ")
    )]
    #[serde(rename_all = "camelCase")]
    ReachedTwice {
        item: String,
        harness: Harness,
        through: Vec<ShownPath>,
    },
    #[error(
        "OpenCode turns skills on and off by name and keeps one skill per name, so it can't keep your library's {item} off while a pinned copy of it is on"
    )]
    #[serde(rename_all = "camelCase")]
    OpenCodeKeysByName { item: String },
    #[error(
        "OpenCode also reads Claude Code's skills folder, so a pinned copy of {item} there would be a second {item} for OpenCode. To pin it, first stop OpenCode reading that folder: run `opencode service set env OPENCODE_DISABLE_CLAUDE_CODE_SKILLS 1`, then `opencode service restart`"
    )]
    #[serde(rename_all = "camelCase")]
    OpenCodeReadsClaudeFolder { item: String },
    #[error(
        "{harness}'s own skills folder ({}) is the same folder as your library or another AI tool's, so a copy there would reach them too",
        .folder.shown
    )]
    #[serde(rename_all = "camelCase")]
    SharedFolder { harness: Harness, folder: ShownPath },
    #[error("something is already at {}, where the copy would go", .place.shown)]
    #[serde(rename_all = "camelCase")]
    InTheWay { place: ShownPath },
    #[error(
        "{item}'s folder also holds other skills ({}), which a copy would load too",
        .nested.join(", ")
    )]
    #[serde(rename_all = "camelCase")]
    NestedSkills { item: String, nested: Vec<String> },
    #[error(
        "{item} is gone from your library ({}), so there's nothing to go back to: the pinned copy stays",
        .folder.shown
    )]
    #[serde(rename_all = "camelCase")]
    LibraryGone { item: String, folder: ShownPath },
    #[error("couldn't read {file}: {reason}")]
    #[serde(rename_all = "camelCase")]
    Unreadable { file: String, reason: String },
    #[error("{item}'s copy pinned for {harness} is still there: unpin it instead")]
    #[serde(rename_all = "camelCase")]
    NotReplaced { item: String, harness: Harness },
    #[error("{item} is still in your library: unpin it for {harness} instead")]
    #[serde(rename_all = "camelCase")]
    LibraryThere { item: String, harness: Harness },
    #[error(
        "iskillo's data folder ({}) is on another drive, and the copy is moved there whole to keep it for Undo, which can't be done between drives",
        .data_folder.shown
    )]
    #[serde(rename_all = "camelCase")]
    DataFolderOnAnotherDrive { data_folder: ShownPath },
}

/// Whether one Harness can pin an Item, or has.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessPin {
    pub harness: Harness,
    pub pin: PinState,
}

/// Pin's state for one Harness, for Item detail's "Advanced".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "state", rename_all = "camelCase")]
pub enum PinState {
    /// Pin can be planned ([`Iskillo::plan_pin`]), with its plan's notes
    /// (what the copy leaves out, say), shown before pinning.
    #[serde(rename_all = "camelCase")]
    Available { notes: Vec<PlanNote> },
    /// The Harness uses a frozen copy at `copy`, pinned `since` (RFC 3339)
    /// from the Library folder `library`. `unpin` says why Unpin can't be
    /// planned, if it can't.
    #[serde(rename_all = "camelCase")]
    Pinned {
        since: String,
        copy: ShownPath,
        library: ShownPath,
        unpin: Option<PinError>,
    },
    /// Pin isn't possible here, and why.
    #[serde(rename_all = "camelCase")]
    Unavailable { reason: PinError },
    /// It was pinned `since`, but the copy at `copy` is gone: a link is
    /// there now (`replaced_by_link`: `npx skills update` or `remove` puts
    /// Claude Code's link back over a pinned copy), or nothing. The way out
    /// is to forget the Pin ([`Iskillo::plan_forget_pin`]) or pin again
    /// ([`Iskillo::plan_pin`], replacing the record); `pin_again` says why
    /// that isn't possible, if it isn't, and `notes` are its plan's notes.
    #[serde(rename_all = "camelCase")]
    Replaced {
        since: String,
        copy: ShownPath,
        replaced_by_link: bool,
        pin_again: Option<PinError>,
        notes: Vec<PlanNote>,
    },
    /// The Harness uses a frozen copy at `copy`, pinned `since` from the
    /// Library folder `library`, which is gone now (the Skill was
    /// uninstalled), so there's nothing to unpin to. The copy can be removed
    /// ([`Iskillo::plan_remove_pinned_copy`]); `remove` says why not, if it
    /// can't.
    #[serde(rename_all = "camelCase")]
    LibraryGone {
        since: String,
        copy: ShownPath,
        library: ShownPath,
        remove: Option<PinError>,
    },
}

impl Iskillo {
    /// Plans pinning a frozen copy of the Library Skill `item` (its
    /// inventory id or its name) for `harness` everywhere (see the module
    /// docs): one Plan with the copy, what it replaces or turns off, and the
    /// Pin record, so one Activity entry and one Undo. Reads only; apply it
    /// with [`Iskillo::apply`].
    pub fn plan_pin(&self, item: &str, harness: Harness) -> Result<Plan, PinError> {
        let inventory = self.inventory(Scope::Global);
        let records = self.all_pin_records()?;
        self.plan_pin_in(&inventory, &records, item, harness)
    }

    /// Plans taking the pinned copy of `item` (the Library Skill's id or
    /// name, or the copy's id) away from `harness` again (see the module
    /// docs). Reads only; apply it with [`Iskillo::apply`].
    pub fn plan_unpin(&self, item: &str, harness: Harness) -> Result<Plan, PinError> {
        let inventory = self.inventory(Scope::Global);
        let records = self.pin_records()?;
        self.plan_unpin_in(&inventory, &records, item, harness)
    }

    /// Plans removing the pinned copy of `item` (the copy's id, or its name)
    /// from `harness` once its Library folder is gone (the Skill was
    /// uninstalled, see [`PinState::LibraryGone`]), #82: the copy is moved
    /// aside into iskillo's data folder (kept for the Undo, as Unpin keeps
    /// it), its record goes, and in Codex so does every path rule for the
    /// copy or the Library entry (Pin's own switches, see
    /// `codex_pin_rules_away`). One Activity entry, one Undo. While the Library
    /// still has the Skill it's refused as [`PinError::LibraryThere`]:
    /// unpin it instead. Reads only.
    pub fn plan_remove_pinned_copy(&self, item: &str, harness: Harness) -> Result<Plan, PinError> {
        let inventory = self.inventory(Scope::Global);
        let records = self.pin_records()?;
        self.plan_remove_in(&inventory, &records, item, harness)
    }

    /// Plans forgetting the Pin of `item` (the Library Skill's id or name)
    /// in `harness` whose copy is gone (see [`PinState::Replaced`]): one
    /// Plan, so one Activity entry and one Undo, that removes its record.
    /// Claude Code keeps the link `npx skills` put back. In Codex, Pin's own
    /// switches go too: the copy's path rules, and the Library entry gets
    /// back the state it had before the Pin (see the module docs). A Pin
    /// whose copy is there is refused as [`PinError::NotReplaced`] (unpin
    /// it instead).
    pub fn plan_forget_pin(&self, item: &str, harness: Harness) -> Result<Plan, PinError> {
        let all = self.all_pin_records()?;
        let inventory = self.inventory(Scope::Global);
        let found = find(&inventory, item, harness).ok().map(|(_, item)| item);
        let about = |record: &PinRecord| {
            record.harness == harness
                && match found {
                    Some(found) => record.about(found),
                    None => record.skill == item,
                }
        };
        let name = found.map_or_else(|| item.to_owned(), |found| found.name.clone());
        if all.iter().any(|record| record.live() && about(record)) {
            return Err(PinError::NotReplaced {
                item: name,
                harness,
            });
        }
        let Some(record) = all.iter().find(|record| about(record)) else {
            return Err(PinError::NotPinned {
                item: name,
                harness,
            });
        };
        let step = |change: Change, file: ShownPath| Step {
            harness: Some(harness),
            change,
            file,
            sharing: None,
            project: None,
            kind: ItemKind::Skill,
        };
        let mut steps = Vec::new();
        let mut files = Vec::new();
        let mut notes = Vec::new();
        // Codex: the Pin's own switch goes too, so the Library entry gets
        // back the state it had before the Pin (#82).
        if harness == Harness::Codex
            && let Some((write, change, guessed)) = self.codex_back_to_library(record)?
        {
            steps.push(step(change, write.file.clone()));
            files.push(write);
            notes.extend(guessed);
        }
        let mut edited = self.edited_for_pin(self.pins_file(), Format::Json)?;
        set_record(&mut edited, &record.key(), None)?;
        steps.insert(
            0,
            step(
                Change::ForgetPin {
                    item: record.skill.clone(),
                },
                edited.file.clone(),
            ),
        );
        files.push(file_write(edited));
        Ok(Plan {
            summary: format!(
                "Forget the pin of {} for {harness}: its copy is gone.",
                record.skill
            ),
            steps,
            files,
            notes,
            ..Plan::default()
        })
    }

    /// Pin's state in each Harness of `inventory` for `item` (from
    /// `source`), for Item detail.
    pub(crate) fn pin_states(&self, inventory: &Inventory, item: &Item) -> Vec<HarnessPin> {
        let all = match self.all_pin_records() {
            Ok(records) => records,
            Err(reason) => {
                return inventory
                    .harnesses
                    .iter()
                    .map(|&harness| HarnessPin {
                        harness,
                        pin: PinState::Unavailable {
                            reason: reason.clone(),
                        },
                    })
                    .collect();
            }
        };
        let (records, stale): (Vec<PinRecord>, Vec<PinRecord>) =
            all.iter().cloned().partition(PinRecord::live);
        inventory
            .harnesses
            .iter()
            .map(|&harness| {
                let pinned = records
                    .iter()
                    .find(|record| record.harness == harness && record.about(item));
                let replaced = || {
                    stale
                        .iter()
                        .find(|record| record.harness == harness && record.about(item))
                };
                let pin = match (pinned, replaced()) {
                    (None, Some(record)) => {
                        let again = self.plan_pin_in(inventory, &all, &item.id, harness);
                        PinState::Replaced {
                            since: record.since.clone(),
                            copy: self.shown(record.copy.clone()),
                            replaced_by_link: folders::is_link(&record.copy),
                            notes: again.as_ref().map(|p| p.notes.clone()).unwrap_or_default(),
                            pin_again: again.err(),
                        }
                    }
                    (Some(record), _) if record.library_gone() => PinState::LibraryGone {
                        since: record.since.clone(),
                        copy: self.shown(record.copy.clone()),
                        library: self.shown(record.library.clone()),
                        remove: self
                            .plan_remove_in(inventory, &records, &item.id, harness)
                            .err(),
                    },
                    (Some(record), _) => PinState::Pinned {
                        since: record.since.clone(),
                        copy: self.shown(record.copy.clone()),
                        library: self.shown(record.library.clone()),
                        unpin: self
                            .plan_unpin_in(inventory, &records, &item.id, harness)
                            .err(),
                    },
                    (None, None) => match self.plan_pin_in(inventory, &all, &item.id, harness) {
                        Ok(plan) => PinState::Available { notes: plan.notes },
                        Err(reason) => PinState::Unavailable { reason },
                    },
                };
                HarnessPin { harness, pin }
            })
            .collect()
    }

    /// The Harnesses with a pinned copy of the Library Skill whose folder
    /// (resolved) is `library`.
    pub(crate) fn pinned_harnesses(&self, library: &Path) -> Vec<(Harness, ShownPath)> {
        let library = inv_folder::canonical(library).unwrap_or_else(|_| library.to_path_buf());
        let mut pinned: Vec<(Harness, ShownPath)> = self
            .pin_records()
            .unwrap_or_default()
            .into_iter()
            .filter(|record| record.library_real() == library)
            .map(|record| (record.harness, self.shown(record.copy)))
            .collect();
        pinned.sort_by_key(|(harness, _)| *harness);
        pinned
    }

    fn pins_file(&self) -> ShownPath {
        self.shown(self.data_dir().join(PINS_FILE))
    }

    /// The Pins whose copies are there, as the change being planned leaves
    /// the records.
    fn pin_records(&self) -> Result<Vec<PinRecord>, PinError> {
        Ok(self
            .all_pin_records()?
            .into_iter()
            .filter(PinRecord::live)
            .collect())
    }

    /// Every Pin record, whether its copy is there or not, as the change
    /// being planned leaves the records.
    fn all_pin_records(&self) -> Result<Vec<PinRecord>, PinError> {
        let file = self.pins_file();
        let unreadable = |reason: String| PinError::Unreadable {
            file: file.shown.clone(),
            reason,
        };
        let text = self
            .read_planned(&file.path)
            .map_err(|e| unreadable(e.to_string()))?;
        records_in(text.as_deref()).map_err(unreadable)
    }

    /// Plans a Pin, from every Pin record (`all`, whether its copy is there
    /// or not): a record of `item` in `harness` whose copy is gone is pinned
    /// again (its record replaced).
    fn plan_pin_in(
        &self,
        inventory: &Inventory,
        all: &[PinRecord],
        asked: &str,
        harness: Harness,
    ) -> Result<Plan, PinError> {
        let (source, item) = find(inventory, asked, harness)?;
        let name = || item.name.clone();
        let about = |record: &&PinRecord| record.harness == harness && record.about(item);
        if let Some(record) = all.iter().filter(|r| r.live()).find(about) {
            return Err(PinError::AlreadyPinned {
                item: name(),
                harness,
                copy: self.shown(record.copy.clone()),
            });
        }
        match source {
            Source::Orchestra => {
                return Err(PinError::InstalledBy {
                    item: name(),
                    installer: Installer::Orchestra,
                });
            }
            Source::Plugin { plugin, .. } => {
                return Err(PinError::ComesWithPlugin {
                    item: name(),
                    plugin: plugin.clone(),
                });
            }
            Source::Folder | Source::Project => {
                return Err(PinError::NotInLibrary {
                    item: name(),
                    folder: item.folder.clone(),
                });
            }
            Source::NpxSkills { .. } | Source::Library => {}
        }
        if harness == Harness::OpenCode {
            return Err(PinError::OpenCodeKeysByName { item: name() });
        }
        let entry = item.entry(harness).ok_or_else(|| PinError::NotSeen {
            item: name(),
            harness,
        })?;
        let home = inv_folder::canonical(self.home()).unwrap_or_else(|_| self.home().to_path_buf());
        let library_folder = join(&home, library::FOLDER);
        let folder_name = library_child(&library_folder, &item.folder.path).ok_or_else(|| {
            PinError::NotInLibrary {
                item: name(),
                folder: item.folder.clone(),
            }
        })?;
        let library_place = library_folder.join(&folder_name);
        let unreadable = |e: std::io::Error| PinError::Unreadable {
            file: item.folder.shown.clone(),
            reason: e.to_string(),
        };
        let nested = folders::nested_skills(&item.folder.path).map_err(unreadable)?;
        if !nested.is_empty() {
            return Err(PinError::NestedSkills {
                item: name(),
                nested,
            });
        }
        let hash = folders::tree_hash(&item.folder.path).map_err(unreadable)?;
        // Only plain files are copied: say what that leaves out (#82).
        let left_out = folders::left_out(&item.folder.path).map_err(unreadable)?;
        if entry.seen_at.len() > 1 {
            return Err(PinError::ReachedTwice {
                item: name(),
                harness,
                through: entry.seen_at.clone(),
            });
        }
        let own_folder = join(&home, own_skills(harness));
        let shared = [
            library::FOLDER,
            own_skills(Harness::ClaudeCode),
            own_skills(Harness::Codex),
            opencode::OWN_SKILLS,
        ]
        .iter()
        .filter(|rel| **rel != own_skills(harness))
        .any(|rel| folders::same_place(&own_folder, &join(&home, rel)));
        if shared {
            return Err(PinError::SharedFolder {
                harness,
                folder: inv_folder::shown(&home, &own_folder),
            });
        }

        // A Pin whose copy is gone, pinned again.
        let earlier = all.iter().filter(|r| !r.live()).find(about);
        let mut steps = Vec::new();
        let mut files = Vec::new();
        let mut folder_writes = Vec::new();
        let mut notes = Vec::new();
        let mut library_on = None;
        let step = |change: Change, file: ShownPath| Step {
            harness: Some(harness),
            change,
            file,
            sharing: None,
            project: None,
            kind: ItemKind::Skill,
        };
        let (copy, link) = match harness {
            Harness::ClaudeCode => {
                if inventory.harnesses.contains(&Harness::OpenCode)
                    && inventory.opencode_reads_claude
                {
                    return Err(PinError::OpenCodeReadsClaudeFolder { item: name() });
                }
                let seen = entry
                    .seen_at
                    .first()
                    .filter(|_| entry.placement == Placement::Linked);
                let at = seen
                    .filter(|seen| {
                        seen.path.parent() == Some(own_folder.as_path())
                            && folders::is_link(&seen.path)
                    })
                    .ok_or_else(|| PinError::NotLinked {
                        item: name(),
                        harness,
                    })?
                    .clone();
                let target = folders::link_target(&at.path).map_err(|e| PinError::Unreadable {
                    file: at.shown.clone(),
                    reason: e.to_string(),
                })?;
                folder_writes.push(FolderWrite::RemoveLink {
                    at: at.clone(),
                    target: target.clone(),
                });
                folder_writes.push(FolderWrite::AddFolder {
                    at: at.clone(),
                    from: item.folder.path.clone(),
                    hash,
                });
                steps.push(step(Change::Pin { item: name() }, at.clone()));
                (at, Some(target))
            }
            Harness::Codex => {
                if entry.placement != Placement::Native {
                    return Err(PinError::NotNative {
                        item: name(),
                        harness,
                    });
                }
                let at = inv_folder::shown(&home, &own_folder.join(&folder_name));
                if folders::exists(&at.path) {
                    return Err(PinError::InTheWay { place: at });
                }
                let mut edited = self.edited_for_pin(self.codex_file(), Format::Toml)?;
                let in_file = |e: crate::TurnError| PinError::Unreadable {
                    file: edited_shown(&self.codex_file()),
                    reason: e.to_string(),
                };
                codex_switch_into(&mut edited, item, false).map_err(in_file)?;
                let rules = codex::SkillRules::parse(&edited.doc.text()).map_err(|reason| {
                    PinError::Unreadable {
                        file: edited.file.shown.clone(),
                        reason,
                    }
                })?;
                // The copy keeps the state the Library entry had in Codex:
                // pinned again, the state it had before the first Pin turned
                // it off (#82).
                let state = match earlier {
                    None => entry.state,
                    Some(earlier) => {
                        let (state, guessed) =
                            earlier_codex_state(earlier, &rules, &item.folder.path);
                        notes.extend(guessed);
                        state
                    }
                };
                library_on = Some(state == State::On);
                let copy_item = folder_item(item, folders::real_path_to_be(&at.path));
                if rules.state(&item.name, &copy_item.folder.path) != state {
                    codex_switch_into(&mut edited, &copy_item, state == State::On)
                        .map_err(in_file)?;
                }
                // Codex's own folder made here goes again with the Undo
                // (while it's empty).
                if !folders::exists(&own_folder) {
                    folder_writes.push(FolderWrite::MakeFolder {
                        at: inv_folder::shown(&home, &own_folder),
                    });
                }
                folder_writes.push(FolderWrite::AddFolder {
                    at: at.clone(),
                    from: item.folder.path.clone(),
                    hash,
                });
                steps.push(step(Change::Pin { item: name() }, at.clone()));
                steps.push(step(Change::TurnOff { item: name() }, edited.file.clone()));
                files.push(file_write(edited));
                (at, None)
            }
            Harness::OpenCode => unreachable!("refused above"),
        };

        let record = PinRecord {
            harness,
            skill: item.name.clone(),
            copy: copy.path.clone(),
            library: library_place,
            link,
            library_on,
            since: crate::clock::timestamp(self.environment.clock.now()),
        };
        let mut edited = self.edited_for_pin(self.pins_file(), Format::Json)?;
        set_record(&mut edited, &record.key(), Some(&record))?;
        files.push(file_write(edited));
        Ok(Plan {
            summary: format!(
                "Pin a copy of {} for {harness}: library updates no longer reach it there.",
                item.name
            ),
            steps,
            files,
            folders: folder_writes,
            notes: {
                if harness == Harness::ClaudeCode {
                    notes.push(PlanNote::NpxSkillsReplacesPin {
                        harness,
                        skill: item.name.clone(),
                    });
                }
                if !left_out.is_empty() {
                    notes.push(PlanNote::CopyLeavesOut {
                        harness,
                        skill: item.name.clone(),
                        links: left_out.links,
                        empty_folders: left_out.empty_folders,
                    });
                }
                notes
            },
            ..Plan::default()
        })
    }

    /// Plans removing a pinned copy whose Library folder is gone (see
    /// [`Iskillo::plan_remove_pinned_copy`]).
    fn plan_remove_in(
        &self,
        inventory: &Inventory,
        records: &[PinRecord],
        asked: &str,
        harness: Harness,
    ) -> Result<Plan, PinError> {
        let record = find_record(inventory, records, asked, harness)?;
        let name = record.skill.clone();
        if !record.library_gone() {
            return Err(PinError::LibraryThere {
                item: name,
                harness,
            });
        }
        let copy = self.shown(record.copy.clone());
        self.movable_aside(&copy)?;
        let hash = folders::tree_hash(&copy.path).map_err(|e| PinError::Unreadable {
            file: copy.shown.clone(),
            reason: e.to_string(),
        })?;
        let step = |change: Change, file: ShownPath| Step {
            harness: Some(harness),
            change,
            file,
            sharing: None,
            project: None,
            kind: ItemKind::Skill,
        };
        let mut steps = vec![step(
            Change::RemovePinnedCopy { item: name.clone() },
            copy.clone(),
        )];
        let mut files = Vec::new();
        if harness == Harness::Codex
            && let Some(write) = self.codex_pin_rules_away(record)?
        {
            steps.push(step(
                Change::ClearSetting { item: name.clone() },
                write.file.clone(),
            ));
            files.push(write);
        }
        let mut edited = self.edited_for_pin(self.pins_file(), Format::Json)?;
        set_record(&mut edited, &record.key(), None)?;
        files.push(file_write(edited));
        Ok(Plan {
            summary: format!(
                "Remove the copy of {name} pinned for {harness}: {name} is gone from your library, so {harness} won't load it any more."
            ),
            steps,
            files,
            folders: vec![FolderWrite::MoveAside {
                at: copy,
                hash,
                kept: None,
            }],
            ..Plan::default()
        })
    }

    /// Refuses moving `copy` aside into iskillo's data folder when that's on
    /// another drive, so it's said before Unpin is tried (the move itself
    /// would be refused: see [`crate::folders`]).
    fn movable_aside(&self, copy: &ShownPath) -> Result<(), PinError> {
        if folders::same_drive(&copy.path, self.data_dir()) {
            return Ok(());
        }
        Err(PinError::DataFolderOnAnotherDrive {
            data_folder: self.shown(self.data_dir().to_path_buf()),
        })
    }

    fn plan_unpin_in(
        &self,
        inventory: &Inventory,
        records: &[PinRecord],
        asked: &str,
        harness: Harness,
    ) -> Result<Plan, PinError> {
        let record = find_record(inventory, records, asked, harness)?;
        let name = record.skill.clone();
        if record.library_gone() {
            return Err(PinError::LibraryGone {
                item: name,
                folder: self.shown(record.library.clone()),
            });
        }
        let copy = self.shown(record.copy.clone());
        self.movable_aside(&copy)?;
        let hash = folders::tree_hash(&copy.path).map_err(|e| PinError::Unreadable {
            file: copy.shown.clone(),
            reason: e.to_string(),
        })?;
        let step = |change: Change, file: ShownPath| Step {
            harness: Some(harness),
            change,
            file,
            sharing: None,
            project: None,
            kind: ItemKind::Skill,
        };
        let mut steps = vec![step(Change::Unpin { item: name.clone() }, copy.clone())];
        let mut files = Vec::new();
        let mut folder_writes = vec![FolderWrite::MoveAside {
            at: copy.clone(),
            hash,
            kept: None,
        }];
        match harness {
            Harness::ClaudeCode => {
                let target = record
                    .link
                    .clone()
                    .unwrap_or_else(|| record.library.clone());
                folder_writes.push(FolderWrite::AddLink {
                    at: copy.clone(),
                    target,
                });
            }
            Harness::Codex => {
                let mut edited = self.edited_for_pin(self.codex_file(), Format::Toml)?;
                let in_file = |e: crate::TurnError| PinError::Unreadable {
                    file: edited_shown(&self.codex_file()),
                    reason: e.to_string(),
                };
                let library_item = folder_item_named(&name, record.library_real());
                let copy_item = folder_item_named(&name, record.copy_real());
                let rules = codex::SkillRules::parse(&edited.doc.text()).map_err(|reason| {
                    PinError::Unreadable {
                        file: edited.file.shown.clone(),
                        reason,
                    }
                })?;
                let copy_on = rules.state(&name, &copy_item.folder.path) == State::On;
                drop_codex_path_rules(&mut edited, &copy_item, false).map_err(in_file)?;
                if copy_on {
                    codex_switch_into(&mut edited, &library_item, true).map_err(in_file)?;
                }
                if !edited.edits.is_empty() {
                    let change = if copy_on {
                        Change::TurnOn { item: name.clone() }
                    } else {
                        Change::ClearSetting { item: name.clone() }
                    };
                    steps.push(step(change, edited.file.clone()));
                    files.push(file_write(edited));
                }
            }
            Harness::OpenCode => {
                return Err(PinError::OpenCodeKeysByName { item: name });
            }
        }
        let mut edited = self.edited_for_pin(self.pins_file(), Format::Json)?;
        set_record(&mut edited, &record.key(), None)?;
        files.push(file_write(edited));
        Ok(Plan {
            summary: format!("Unpin {name} for {harness}: it uses your library's copy again."),
            steps,
            files,
            folders: folder_writes,
            ..Plan::default()
        })
    }

    /// Codex's config with a Pin's own switches taken away: the copy's path
    /// rules, and the Library entry given back the state it had before the
    /// Pin (`record.library_on`, or the state Codex's rules by name give it
    /// for a Pin recorded before iskillo kept that). `None` when that changes
    /// nothing. With the step's change, and the note when the state is a
    /// guess.
    fn codex_back_to_library(
        &self,
        record: &PinRecord,
    ) -> Result<Option<(FileWrite, Change, Option<PlanNote>)>, PinError> {
        let mut edited = self.edited_for_pin(self.codex_file(), Format::Toml)?;
        let in_file = |e: crate::TurnError| PinError::Unreadable {
            file: edited_shown(&self.codex_file()),
            reason: e.to_string(),
        };
        let name = &record.skill;
        let library_item = folder_item_named(name, record.library_real());
        let copy_item = folder_item_named(name, record.copy_real());
        // A link at either place is something else's (see `real_place`), and
        // Codex's rules for it follow the link: those are its own switches.
        if !folders::is_link(&record.copy) {
            drop_codex_path_rules(&mut edited, &copy_item, false).map_err(in_file)?;
        }
        let rules = codex::SkillRules::parse(&edited.doc.text()).map_err(|reason| {
            PinError::Unreadable {
                file: edited.file.shown.clone(),
                reason,
            }
        })?;
        let (state, guessed) = earlier_codex_state(record, &rules, &library_item.folder.path);
        if !folders::is_link(&record.library)
            && rules.state(name, &library_item.folder.path) != state
        {
            codex_switch_into(&mut edited, &library_item, state == State::On).map_err(in_file)?;
        }
        if edited.edits.is_empty() {
            return Ok(None);
        }
        let change = if state == State::On {
            Change::TurnOn { item: name.clone() }
        } else {
            Change::ClearSetting { item: name.clone() }
        };
        Ok(Some((file_write(edited), change, guessed)))
    }

    /// Codex's config without any path rule for the copy or the Library
    /// entry, for Remove: the Library's Skill is gone, so every switch the
    /// Pin wrote is about nothing now, and the Library entry's own rule left
    /// there would switch off a Skill installed again at that path. Uninstall
    /// takes a Skill's path rules away too, keeping them only for its Pin
    /// (`KeptReason::PinnedThere`), so this leaves Codex's config as
    /// Uninstall would have without the Pin. `None` when there's none.
    fn codex_pin_rules_away(&self, record: &PinRecord) -> Result<Option<FileWrite>, PinError> {
        let mut edited = self.edited_for_pin(self.codex_file(), Format::Toml)?;
        let in_file = |e: crate::TurnError| PinError::Unreadable {
            file: edited_shown(&self.codex_file()),
            reason: e.to_string(),
        };
        let name = &record.skill;
        // A link at either place is something else's (see `real_place`), and
        // Codex's rules for it follow the link: those are its own switches.
        for (place, folder) in [
            (&record.copy, record.copy_real()),
            (&record.library, record.library_real()),
        ] {
            if !folders::is_link(place) {
                drop_codex_path_rules(&mut edited, &folder_item_named(name, folder), false)
                    .map_err(in_file)?;
            }
        }
        Ok((!edited.edits.is_empty()).then(|| file_write(edited)))
    }

    /// [`Iskillo::open_edited`], naming `file` if it can't be read.
    fn edited_for_pin(&self, file: ShownPath, format: Format) -> Result<Edited, PinError> {
        let shown = file.shown.clone();
        self.open_edited(file, format, None)
            .map_err(|e| PinError::Unreadable {
                file: shown,
                reason: e.to_string(),
            })
    }
}

/// The Item `asked` (its id, or its name, preferring a Library Skill
/// `harness` sees), with its group's Source.
fn find<'a>(
    inventory: &'a Inventory,
    asked: &str,
    harness: Harness,
) -> Result<(&'a Source, &'a Item), PinError> {
    let all = || {
        inventory
            .skills
            .iter()
            .flat_map(|group| group.items.iter().map(move |item| (&group.source, item)))
    };
    let in_library = |source: &Source| matches!(source, Source::NpxSkills { .. } | Source::Library);
    all()
        .find(|(_, item)| item.id == asked)
        .or_else(|| {
            all().find(|(source, item)| {
                item.name == asked && in_library(source) && item.entry(harness).is_some()
            })
        })
        .or_else(|| all().find(|(source, item)| item.name == asked && in_library(source)))
        .or_else(|| all().find(|(_, item)| item.name == asked))
        .ok_or_else(|| PinError::NotFound {
            item: asked.to_owned(),
        })
}

/// The state the Library entry (its files in `library`) had in Codex when
/// `record`'s Pin was made, which Pin's own path rule then turned off. A Pin
/// recorded before iskillo kept it (#82) has no such state: Codex's rules for
/// every Skill of that name decide then, ignoring the Library entry's path
/// rules (Pin's own among them), with a note that it's a guess.
fn earlier_codex_state(
    record: &PinRecord,
    rules: &codex::SkillRules,
    library: &Path,
) -> (State, Option<PlanNote>) {
    let state = |on: bool| if on { State::On } else { State::Off };
    match record.library_on {
        Some(on) => (state(on), None),
        None => {
            let guessed = rules.state_by_name(&record.skill, library);
            let note = PlanNote::EarlierStateGuessed {
                harness: Harness::Codex,
                skill: record.skill.clone(),
                on: guessed == State::On,
            };
            (guessed, Some(note))
        }
    }
}

/// The record of the Pin of `asked` (an Item's id, or a Skill's name) in
/// `harness`, among `records`: the Library Skill's or the copy's.
fn find_record<'a>(
    inventory: &Inventory,
    records: &'a [PinRecord],
    asked: &str,
    harness: Harness,
) -> Result<&'a PinRecord, PinError> {
    let item = inventory
        .all_skills()
        .find(|item| item.id == asked)
        .or_else(|| {
            inventory
                .all_skills()
                .filter(|item| item.name == asked)
                .find(|item| {
                    records
                        .iter()
                        .any(|record| record.harness == harness && record.about(item))
                })
        });
    let record = records.iter().find(|record| {
        record.harness == harness
            && match item {
                Some(item) => record.about(item),
                None => record.skill == asked,
            }
    });
    record.ok_or_else(|| match item {
        Some(item) => PinError::NotPinned {
            item: item.name.clone(),
            harness,
        },
        None => PinError::NotFound {
            item: asked.to_owned(),
        },
    })
}

/// The name of the Library folder `folder` (resolved) is directly in.
fn library_child(library: &Path, folder: &Path) -> Option<String> {
    let real = inv_folder::canonical(library).ok()?;
    let rel = folder.strip_prefix(&real).ok()?;
    let mut parts = rel.components();
    match (parts.next(), parts.next()) {
        (Some(name), None) => Some(name.as_os_str().to_string_lossy().into_owned()),
        _ => None,
    }
}

/// The Harness's own Global Skills folder, relative to the home.
fn own_skills(harness: Harness) -> &'static str {
    match harness {
        Harness::Codex => ".codex/skills",
        Harness::OpenCode => opencode::OWN_SKILLS,
        Harness::ClaudeCode => description(Harness::ClaudeCode).skill_folders[0],
    }
}

/// `item` as a Skill in `folder` instead, for a Codex path rule about it.
fn folder_item(item: &Item, folder: PathBuf) -> Item {
    folder_item_named(&item.name, folder)
}

fn folder_item_named(name: &str, folder: PathBuf) -> Item {
    Item {
        id: String::new(),
        kind: ItemKind::Skill,
        name: name.to_owned(),
        description: None,
        category: None,
        folder: ShownPath {
            shown: folder.display().to_string(),
            path: folder,
        },
        harnesses: Vec::new(),
        unseen: Vec::new(),
    }
}

fn edited_shown(file: &ShownPath) -> String {
    file.shown.clone()
}

/// Puts `record` (or, `None`, takes it out) under `key` in the records file.
fn set_record(edited: &mut Edited, key: &str, record: Option<&PinRecord>) -> Result<(), PinError> {
    let unreadable = |reason: String| PinError::Unreadable {
        file: edited.file.shown.clone(),
        reason,
    };
    let version = vec!["version".to_owned()];
    if record.is_some() && edited.doc.get(&version).is_none() {
        let edits = edited
            .doc
            .set(&version, Some(Value::from(FILE_VERSION)))
            .map_err(unreadable)?;
        edited.edits.extend(edits);
    }
    let path = vec!["pins".to_owned(), key.to_owned()];
    let value = record.map(|record| match serde_json::to_value(record) {
        Ok(Value::Object(map)) => Value::Object(map),
        _ => Value::Object(Map::new()),
    });
    let edits = edited.doc.set(&path, value).map_err(unreadable)?;
    edited.edits.extend(edits);
    Ok(())
}

fn file_write(edited: Edited) -> FileWrite {
    FileWrite {
        format: edited.doc.format(),
        after: Some(edited.doc.text()),
        before: edited.before,
        edits: edited.edits,
        file: edited.file,
    }
}
