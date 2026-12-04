//! Item detail: everything the Item page shows about one Item.
//!
//! - Its switches per Harness × Scope: Everywhere, then each Project, each
//!   followed by its worktrees (read-only rows that follow the Project, until
//!   worktree inheritance is verified per Harness). Each cell is the
//!   Harness's [`HarnessEntry`] in that Scope, carrying whether it follows
//!   Everywhere or is the Project's own setting and how a switch saves there,
//!   or why the Harness can't see the Item.
//! - Its [`Compatibility`] per Harness, from a basic v0.1 check of what the
//!   inventory knows: whether the Harness reaches it (Plugin format, Codex
//!   not reading Orchestra's folder, a folder only one Harness reads) and
//!   `allowed-tools`, which OpenCode ignores. It never claims more than
//!   that; the full engine with reasons is v0.3.
//! - How it gets to each Harness ([`Reach`]), for the plain-language notes.
//! - Who else manages it ([`ManagedElsewhere`]): another installer, or its
//!   Plugin.
//! - What the last Item Update check found ([`crate::item_updates`]), read
//!   from its kept results; nothing is fetched here.
//!
//! Built from the inventory on every call; reads only.

use crate::detect::join;
use crate::inventory::claude_code::INSTALLED_PLUGINS;
use crate::inventory::{HarnessEntry, Inventory, Item, Placement, Scope, Source, UnseenReason};
use crate::item_updates::{Updatable, UpdateState};
use crate::library;
use crate::read::Fence;
use crate::safety::inventory::frontmatter;
use crate::{Harness, Iskillo, ShownPath};
use serde::Serialize;
use serde_json::Value;
use std::path::Path;

/// One Item, as its page shows it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemDetail {
    /// The Item as the inventory has it in the Scope it was opened from.
    pub item: Item,
    pub source: Source,
    /// The inventory group it's in, like `orchestra`.
    pub group_id: String,
    /// The version installed, when its Source records one.
    pub version: Option<Version>,
    /// What the last Item Update check found (see
    /// [`Iskillo::check_item_updates`]): a newer version, for which the page
    /// shows "Review update", or that Claude Code updates it by itself.
    /// `None` when nothing is known.
    pub update: Option<Update>,
    /// Set when something other than iskillo installed it and keeps it
    /// updated. It can still be turned on and off here unless its cells'
    /// placement says it's managed elsewhere.
    pub managed_elsewhere: Option<ManagedElsewhere>,
    /// The Harnesses with a column, in [`Harness`] order.
    pub harnesses: Vec<Harness>,
    /// One per Harness in [`ItemDetail::harnesses`].
    pub compatibility: Vec<HarnessCompatibility>,
    /// How it gets to each Harness, one per Harness in
    /// [`ItemDetail::harnesses`].
    pub reach: Vec<HarnessReach>,
    /// Everywhere first (unless it's a Project's own Item), then each
    /// Project followed by its worktrees.
    pub rows: Vec<ScopeRow>,
    /// Pin a copy, per Harness in [`ItemDetail::harnesses`]: whether it can
    /// be pinned there, is, or why not (see [`crate::pins`]). Everywhere
    /// only.
    pub pins: Vec<crate::HarnessPin>,
}

/// What its Source records about the version installed.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Version {
    /// Like `1.2.0`, for a Plugin.
    pub version: Option<String>,
    /// The commit it was installed from, when recorded.
    pub commit: Option<String>,
    /// When it was installed or last updated, as recorded (RFC 3339).
    pub updated_at: Option<String>,
}

/// What is known about an Item's Updates.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Update {
    /// Its Source has a newer version: `version` for a Plugin (a Skill's is
    /// a folder hash, not shown), and where to see the Source.
    #[serde(rename_all = "camelCase")]
    Available {
        version: Option<String>,
        link: Option<String>,
    },
    /// Claude Code updates it by itself (its Plugin's marketplace
    /// auto-updates), so there's nothing to review here.
    AutoUpdates,
}

/// Something other than iskillo that manages an Item. The UI words each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum ManagedElsewhere {
    /// Another installer put it here and keeps it updated, so it's
    /// uninstalled with that installer, never here.
    #[serde(rename_all = "camelCase")]
    Installer { installer: Installer },
    /// It comes with a Plugin, which turns it on and off and removes it.
    #[serde(rename_all = "camelCase")]
    Plugin { plugin: String, marketplace: String },
}

/// Installers iskillo knows besides itself and `npx skills`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum Installer {
    Orchestra,
}

/// Whether an Item works in one Harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessCompatibility {
    pub harness: Harness,
    pub compatibility: Compatibility,
}

/// Works, Partial (with reasons) or Unsupported (with the reason).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "level", rename_all = "camelCase")]
pub enum Compatibility {
    Works,
    #[serde(rename_all = "camelCase")]
    Partial {
        reasons: Vec<PartialReason>,
    },
    /// The Harness can't use it: the same reason its cells show as a dash.
    #[serde(rename_all = "camelCase")]
    Unsupported {
        reason: UnseenReason,
    },
}

/// Why an Item only partly works in a Harness. The UI words each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum PartialReason {
    /// The Skill asks for a limited set of tools (`allowed-tools`), which
    /// OpenCode ignores, so there it can use any tool.
    AllowedToolsIgnored,
}

/// How an Item gets to one Harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct HarnessReach {
    pub harness: Harness,
    pub reach: Reach,
}

/// How an Item gets to a Harness, for a plain-language note. The UI words
/// each one.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Reach {
    /// The Harness reads the folder it's in directly (`through`, the first
    /// path it sees it at, and any others).
    #[serde(rename_all = "camelCase")]
    Native { through: Vec<ShownPath> },
    /// A link in the Harness's own folder points at where it really is.
    #[serde(rename_all = "camelCase")]
    Linked {
        through: Vec<ShownPath>,
        folder: ShownPath,
    },
    /// A plain folder in the Harness's own folder.
    #[serde(rename_all = "camelCase")]
    OwnFolder { through: Vec<ShownPath> },
    /// A frozen copy pinned in the Harness's own folder (see
    /// [`crate::pins`]).
    #[serde(rename_all = "camelCase")]
    Pinned { through: Vec<ShownPath> },
    /// Its Plugin turns it on and off.
    #[serde(rename_all = "camelCase")]
    Plugin { plugin: String },
    /// The Harness can't see it.
    #[serde(rename_all = "camelCase")]
    Unseen { reason: UnseenReason },
}

/// One row of the switch grid: a Scope, with a cell per Harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ScopeRow {
    pub place: RowPlace,
    /// One per Harness in [`ItemDetail::harnesses`].
    pub cells: Vec<Cell>,
}

/// Which Scope a row is for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum RowPlace {
    Everywhere,
    #[serde(rename_all = "camelCase")]
    Project {
        name: String,
        folder: ShownPath,
    },
    /// A worktree of the Project named `follows`. Read-only: its cells are
    /// that Project's.
    #[serde(rename_all = "camelCase")]
    Worktree {
        name: String,
        folder: ShownPath,
        follows: String,
    },
}

/// One Harness in one Scope: its entry when it sees the Item there, or why
/// it doesn't.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Cell {
    pub harness: Harness,
    pub entry: Option<HarnessEntry>,
    pub unseen: Option<UnseenReason>,
}

impl Iskillo {
    /// The Item `item_id` (its inventory id), opened from `scope`: its
    /// switches per Harness × Scope, Compatibility, how it gets to each
    /// Harness and who else manages it. A Project's own Item is found only
    /// from that Project's Scope, and has rows for that Project alone.
    /// `None` when there's no such Item. Reads only.
    pub fn item_detail(&self, item_id: &str, scope: Scope) -> Option<ItemDetail> {
        let opened = self.inventory(scope.clone());
        let (source, group_id, item) = find(&opened, item_id)?;
        let projects = self.projects().projects;
        let own_project = match (&source, &scope) {
            (Source::Project, Scope::Project(folder)) => {
                Some(dunce::canonicalize(folder).unwrap_or_else(|_| folder.clone()))
            }
            _ => None,
        };

        let mut rows = Vec::new();
        if own_project.is_none() {
            rows.push(ScopeRow {
                place: RowPlace::Everywhere,
                // Opened from a Project, `opened` has that Project's own states.
                cells: match &scope {
                    Scope::Global => cells(&opened, item_id),
                    Scope::Project(_) => cells(&self.inventory(Scope::Global), item_id),
                },
            });
        }
        for project in &projects {
            if own_project
                .as_ref()
                .is_some_and(|own| *own != project.folder.path)
            {
                continue;
            }
            let inventory = self.inventory(Scope::Project(project.folder.path.clone()));
            let project_cells = cells(&inventory, item_id);
            rows.push(ScopeRow {
                place: RowPlace::Project {
                    name: project.name.clone(),
                    folder: project.folder.clone(),
                },
                cells: project_cells.clone(),
            });
            for worktree in &project.worktrees {
                rows.push(ScopeRow {
                    place: RowPlace::Worktree {
                        name: worktree.name.clone(),
                        folder: worktree.folder.clone(),
                        follows: project.name.clone(),
                    },
                    cells: project_cells.clone(),
                });
            }
        }

        let harnesses = opened.harnesses.clone();
        let fence = match &own_project {
            Some(project) => Fence::of(self.home(), project),
            None => Fence::none(),
        };
        let allowed_tools = asks_for_allowed_tools(&item.folder.path, &fence);
        let compatibility = harnesses
            .iter()
            .map(|&harness| HarnessCompatibility {
                harness,
                compatibility: compatibility(&item, harness, allowed_tools),
            })
            .collect();
        let reach = harnesses
            .iter()
            .map(|&harness| HarnessReach {
                harness,
                reach: reach(&item, &source, harness),
            })
            .collect();
        let global = match &scope {
            Scope::Global => opened.clone(),
            Scope::Project(_) => self.inventory(Scope::Global),
        };
        let pins = match global.all_skills().find(|global| global.id == item.id) {
            Some(global_item) => self.pin_states(&global, global_item),
            None => Vec::new(),
        };
        Some(ItemDetail {
            pins,
            version: version(
                self.home(),
                self.environment.xdg_state_home.as_deref(),
                &source,
                &item,
            ),
            update: self
                .kept_update_for(&source, &item)
                .and_then(|kept| match kept.state {
                    UpdateState::Available { latest } => Some(Update::Available {
                        version: matches!(kept.item, Updatable::Plugin { .. }).then_some(latest),
                        link: kept.link,
                    }),
                    UpdateState::AutoUpdates => Some(Update::AutoUpdates),
                    _ => None,
                }),
            managed_elsewhere: managed_elsewhere(&source),
            harnesses,
            compatibility,
            reach,
            rows,
            source,
            group_id,
            item,
        })
    }
}

/// The Item `item_id` in `inventory`, with its group's Source and id.
fn find(inventory: &Inventory, item_id: &str) -> Option<(Source, String, Item)> {
    inventory.skills.iter().find_map(|group| {
        group
            .items
            .iter()
            .find(|item| item.id == item_id)
            .map(|item| (group.source.clone(), group.id.clone(), item.clone()))
    })
}

/// A cell per Harness for the Item `item_id` in `inventory`.
fn cells(inventory: &Inventory, item_id: &str) -> Vec<Cell> {
    let item = find(inventory, item_id).map(|(_, _, item)| item);
    inventory
        .harnesses
        .iter()
        .map(|&harness| {
            let entry = item.as_ref().and_then(|item| item.entry(harness).cloned());
            let unseen = match &entry {
                Some(_) => None,
                None => item.as_ref().and_then(|item| {
                    item.unseen
                        .iter()
                        .find(|u| u.harness == harness)
                        .map(|u| u.reason.clone())
                }),
            };
            Cell {
                harness,
                entry,
                unseen,
            }
        })
        .collect()
}

/// The basic v0.1 check: Unsupported where the Harness can't see it, with
/// the reason; Partial in OpenCode for a Skill that asks for limited tools;
/// otherwise Works.
fn compatibility(item: &Item, harness: Harness, allowed_tools: bool) -> Compatibility {
    // A Harness that uses a pinned copy instead still has the Skill: it
    // works there, as the copy (#26).
    if item.entry(harness).is_none()
        && let Some(unseen) = item.unseen.iter().find(|u| u.harness == harness)
        && !matches!(unseen.reason, UnseenReason::Pinned { .. })
    {
        return Compatibility::Unsupported {
            reason: unseen.reason.clone(),
        };
    }
    if harness == Harness::OpenCode && allowed_tools {
        return Compatibility::Partial {
            reasons: vec![PartialReason::AllowedToolsIgnored],
        };
    }
    Compatibility::Works
}

/// Whether the Skill's `SKILL.md` asks for a limited set of tools.
fn asks_for_allowed_tools(folder: &Path, fence: &Fence) -> bool {
    fence
        .settings(&folder.join("SKILL.md"))
        .map(|text| frontmatter(&text).iter().any(|(k, _)| k == "allowed-tools"))
        .unwrap_or(false)
}

fn reach(item: &Item, source: &Source, harness: Harness) -> Reach {
    let Some(entry) = item.entry(harness) else {
        let reason = item
            .unseen
            .iter()
            .find(|u| u.harness == harness)
            .map(|u| u.reason.clone())
            .unwrap_or(UnseenReason::OnlyIn {
                folder: item.folder.clone(),
            });
        return Reach::Unseen { reason };
    };
    let through = entry.seen_at.clone();
    match entry.placement {
        Placement::Native => Reach::Native { through },
        Placement::Linked => Reach::Linked {
            through,
            folder: item.folder.clone(),
        },
        Placement::OwnFolder => Reach::OwnFolder { through },
        Placement::Pinned => Reach::Pinned { through },
        Placement::ManagedElsewhere => match source {
            Source::Plugin { plugin, .. } => Reach::Plugin {
                plugin: plugin.clone(),
            },
            _ => Reach::OwnFolder { through },
        },
    }
}

fn managed_elsewhere(source: &Source) -> Option<ManagedElsewhere> {
    match source {
        Source::Orchestra => Some(ManagedElsewhere::Installer {
            installer: Installer::Orchestra,
        }),
        Source::Plugin {
            plugin,
            marketplace,
        } => Some(ManagedElsewhere::Plugin {
            plugin: plugin.clone(),
            marketplace: marketplace.clone(),
        }),
        _ => None,
    }
}

/// What the Source records: the `npx skills` lock's last update for a
/// Library Skill; a Plugin's version, commit and last update from Claude
/// Code's install records.
fn version(
    home: &Path,
    xdg_state_home: Option<&Path>,
    source: &Source,
    item: &Item,
) -> Option<Version> {
    match source {
        Source::NpxSkills { .. } => {
            let text = crate::read::settings(&library::lock_path(home, xdg_state_home)).ok()?;
            let lock = library::SkillLock::parse(&text).ok()?;
            let library = join(home, library::FOLDER);
            let library = dunce::canonicalize(&library).unwrap_or(library);
            let rel = item.folder.path.strip_prefix(&library).ok()?;
            let name = rel.components().next()?.as_os_str().to_string_lossy();
            let record = lock.entry(&name)?;
            let updated_at = record
                .other
                .get("updatedAt")
                .or_else(|| record.other.get("installedAt"))
                .and_then(Value::as_str)
                .map(str::to_owned);
            updated_at.map(|updated_at| Version {
                version: None,
                commit: None,
                updated_at: Some(updated_at),
            })
        }
        Source::Plugin {
            plugin,
            marketplace,
        } => {
            let text = crate::read::settings(&join(home, INSTALLED_PLUGINS)).ok()?;
            let records: Value = crate::parse::json(&text).ok()?;
            let key = if marketplace.is_empty() {
                plugin.clone()
            } else {
                format!("{plugin}@{marketplace}")
            };
            let install = records
                .get("plugins")?
                .get(&key)?
                .as_array()?
                .iter()
                .find(|install| install.get("scope").and_then(Value::as_str) == Some("user"))?;
            let field = |name: &str| install.get(name).and_then(Value::as_str).map(str::to_owned);
            Some(Version {
                version: field("version"),
                commit: field("gitCommitSha"),
                updated_at: field("lastUpdated").or_else(|| field("installedAt")),
            })
        }
        _ => None,
    }
}
