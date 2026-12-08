//! Item Updates (#49): whether an installed Item's Source has a newer
//! version. iskillo only detects and shows them ("Update available"); it
//! never applies one (Q19). The "what changed" view is v0.2.
//!
//! What is compared, and with what:
//!
//! - **Skills from `npx skills`.** The global lock records, per Skill, its
//!   `source` (`owner/repo`), `sourceType`, optional `ref`, `skillPath` and
//!   `skillFolderHash`, "GitHub tree SHA for the entire skill folder"
//!   (vercel-labs/skills `src/lock/global.ts`, commit 48b26c6). `npx skills`
//!   itself finds outdated Skills by fetching
//!   `GET /repos/<repo>/git/trees/<ref or HEAD>?recursive=1` and comparing the
//!   tree entry at the Skill's folder (or the root tree's `sha` for a Skill at
//!   the root) with `skillFolderHash`, only for `sourceType: "github"` entries
//!   with a `skillPath` and a 40-hex hash (`src/commands/update/notice.ts`,
//!   `getSkillFolderHashFromTree` in `src/sources/blob.ts`). iskillo does
//!   exactly that. GitHub's docs: `tree_sha` is "The SHA1 value or ref
//!   (branch or tag) name of the tree"; a recursive answer is `truncated`
//!   past 100,000 entries or 7 MB
//!   (<https://docs.github.com/en/rest/git/trees#get-a-tree>), and then a
//!   folder it doesn't list can't be told.
//! - **Claude Code Plugins.** `installed_plugins.json` records each install's
//!   `version` (and `gitCommitSha`). Claude Code "computes a version for every
//!   plugin it installs, and that version is how it detects an update": the
//!   manifest's `version` first, then the marketplace entry's, then for a
//!   `github`, `url` or `git-subdir` source "the commit SHA of the source,
//!   shortened to 12 characters" (a `git-subdir` one also carries a hash of
//!   its path) (<https://code.claude.com/docs/en/plugins/loading>, "Versions
//!   and updates"). iskillo reads the marketplace's `marketplace.json` on
//!   GitHub as it is now (`.claude-plugin/marketplace.json` unless the
//!   marketplace source's `path` says otherwise; relative entry sources
//!   resolve from the folder holding `.claude-plugin/`, bare names under
//!   `metadata.pluginRoot`;
//!   <https://code.claude.com/docs/en/plugins/marketplace-reference>), then
//!   the Plugin's manifest `.claude-plugin/plugin.json` at its source, and
//!   compares the version that gives with the one recorded. Where the version
//!   would come from something iskillo can't reproduce (a relative entry
//!   with no version, which takes "the commit SHA of the installed
//!   directory"; `git-subdir` without a version; `npm`, `archive`, `command`;
//!   marketplaces not on GitHub), the state is "can't tell", never "up to
//!   date".
//! - **Auto-updating marketplaces** (Q19): "Whether a marketplace
//!   auto-updates follows the first of these that is set: `autoUpdate` on its
//!   `extraKnownMarketplaces` entry in a settings file; `autoUpdate` on its
//!   `known_marketplaces.json` entry; the default: on for Anthropic's
//!   official marketplaces such as `claude-plugins-official`, off for
//!   `knowledge-work-plugins` and `first-party-plugins` [...] and off for
//!   every other marketplace", and `DISABLE_UPDATES`, `DISABLE_AUTOUPDATER`
//!   or `CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC` turn the whole pass off
//!   unless `FORCE_AUTOUPDATE_PLUGINS` is set (loading page, "Which
//!   marketplaces and plugins auto-update"). The official names are the
//!   reserved ones, which only count from `github.com/anthropics/`
//!   (marketplace reference, "Reserved names"). Those Plugins are labelled
//!   "auto-updates via Claude Code" and nothing is fetched for them, except
//!   one whose entry in Claude Code's own copy of the catalog (the
//!   marketplace's `installLocation`) has a `headersHelper`: auto-update
//!   skips those ("Auto-update also skips a plugin whose marketplace entry
//!   declares a `headersHelper`", same section), so it's "can't tell". iskillo reads those variables from the `env` of the user's and
//!   the organization's settings files; a shell's own environment can't be
//!   seen.
//! - Not read yet (follow-ups): marketplaces Claude Code keeps in
//!   `known_marketplaces_claudeai.json`, and a Project's own
//!   `extraKnownMarketplaces`. Their Plugins are checked as if those didn't
//!   exist.
//! - MCP Servers installed by iskillo (#31) and Orchestra's or other
//!   installers' Items get no update detection here: the latter are managed
//!   elsewhere.
//!
//! Network: every request goes through the [`SourceClient`], to
//! `api.github.com` (trees, commits) and `raw.githubusercontent.com`
//! (marketplace and manifest files), both on the allowlist. A request names
//! only a repository, a ref and a path inside it, as the lock or marketplace
//! records them, never anything about the user's machine. Requests carry no
//! account: a private repository is asked about like any other (and fails),
//! so GitHub sees its name. One request per repository and ref.
//!
//! GitHub's API allows 60 requests an hour without an account, shared with
//! the Safety Check (`safety/fetch.rs`, `safety/signals.rs`), so a check
//! spends little of it: at most [`MOST_API_REQUESTS`] API requests, none
//! after the first API request that fails (offline, or the limit already
//! reached), and the launch check runs only when the last one is older than
//! [`ITEM_UPDATES_INTERVAL`] ([`Iskillo::item_updates_due`]). "Check now" is
//! never held back. Items not asked about are unknown, never up to date.
//! The `x-ratelimit-remaining` header isn't read: [`SourceClient`] gives
//! bodies only, and stopping at the first failure already stops a check at
//! the limit.
//!
//! A remote version is used only if it is short (at most
//! [`MOST_VERSION_CHARS`] characters) with no control or direction-changing
//! characters; any other is "can't tell". A result that couldn't be reached
//! keeps what an earlier check found for the same installed version, with
//! the time it was found (`foundAt`).
//!
//! Results are kept in iskillo's data folder ([`ITEM_UPDATES_FILE`]) with
//! the time they were checked, replaced whole through `atomic.rs`. Keeping
//! them is not a change to the user's setup, so it has no Activity entry. A
//! kept result is used only while the version it was about is still the one
//! installed.

use crate::detect::join;
use crate::inventory::{Item, Scope, Source};
use crate::library::{self, SkillLock};
use crate::plugins::claude_code::{self, KNOWN_MARKETPLACES, USER_SETTINGS};
use crate::plugins::{read as plugin_read, split_key};
use crate::{Iskillo, SourceClient, SourceError};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::{BTreeMap, HashMap};
use std::path::{Path, PathBuf};

/// Where the last check's results are kept, inside iskillo's data folder.
pub const ITEM_UPDATES_FILE: &str = "item-updates.json";

/// The kept file's format; any other is ignored (as if never checked).
const FILE_VERSION: u64 = 1;

/// At most this many GitHub API requests per check, a third of GitHub's 60
/// an hour without an account; Items past it are left unknown.
/// `raw.githubusercontent.com` isn't counted against the API limit.
pub const MOST_API_REQUESTS: usize = 20;

/// The launch check is skipped while the last check is younger than this
/// (12 hours), so opening iskillo often doesn't spend GitHub's hourly limit.
pub const ITEM_UPDATES_INTERVAL: std::time::Duration = std::time::Duration::from_secs(12 * 60 * 60);

/// The longest version (or other text from a Source) iskillo keeps or shows.
pub const MOST_VERSION_CHARS: usize = 128;

/// Longer names and paths than these aren't used (nor kept).
const MOST_NAME_BYTES: usize = 512;
const MOST_PATH_BYTES: usize = 1024;

/// Anthropic's official marketplace names that auto-update by default: the
/// reserved official names, less `knowledge-work-plugins` and
/// `first-party-plugins`, which are off by default (module docs).
const OFFICIAL_AUTO_UPDATING: [&str; 12] = [
    "claude-code-marketplace",
    "claude-code-plugins",
    "claude-plugins-official",
    "anthropic-marketplace",
    "anthropic-plugins",
    "agent-skills",
    "anthropic-agent-skills",
    "life-sciences",
    "claude-for-legal",
    "claude-for-financial-services",
    "financial-services-plugins",
    "claude-tag-plugins",
];

/// The variables that turn Claude Code's auto-update pass off, and the one
/// that turns it back on for Plugins.
const UPDATES_OFF: [&str; 3] = [
    "DISABLE_UPDATES",
    "DISABLE_AUTOUPDATER",
    "CLAUDE_CODE_DISABLE_NONESSENTIAL_TRAFFIC",
];
const FORCE_PLUGIN_UPDATES: &str = "FORCE_AUTOUPDATE_PLUGINS";

/// The results of one check.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemUpdates {
    /// When the check ran (RFC 3339).
    pub checked_at: String,
    /// One per installed Skill from `npx skills` and Claude Code Plugin.
    pub items: Vec<ItemUpdate>,
}

/// What one check found for one Item.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ItemUpdate {
    pub item: Updatable,
    /// What is installed, as checked: a Skill's folder hash, a Plugin's
    /// recorded version.
    pub installed: String,
    pub state: UpdateState,
    /// Where to see the Source on GitHub, when known.
    pub link: Option<String>,
    /// When this state was found (RFC 3339): the check's time, or an earlier
    /// check's when this one couldn't reach the Source and kept what that one
    /// found for the same installed version.
    #[serde(default)]
    pub found_at: Option<String>,
    /// The inventory ids this result is about (a Skill's row; a Plugin's row
    /// and its Skills' rows), worked out when results are read. Not kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub item_ids: Vec<String>,
    /// The Harnesses with a pinned copy of this Skill (see [`crate::pins`]),
    /// which an Update of the Library doesn't reach: they keep the frozen
    /// copy. Worked out when results are read. Not kept.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub pinned: Vec<crate::Harness>,
}

/// Which Item a result is about.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Updatable {
    /// A Library Skill, by its folder name (its lock key).
    #[serde(rename_all = "camelCase")]
    Skill { name: String, repository: String },
    /// A Claude Code Plugin, by `<plugin>@<marketplace>`.
    #[serde(rename_all = "camelCase")]
    Plugin { key: String },
}

/// Whether there's a newer version.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "state", rename_all = "kebab-case")]
pub enum UpdateState {
    /// The Source has another version than the one installed: `latest` is
    /// its folder hash (a Skill) or version (a Plugin).
    #[serde(rename_all = "camelCase")]
    Available {
        latest: String,
    },
    /// Claude Code updates it by itself (its marketplace auto-updates).
    AutoUpdates,
    UpToDate,
    /// Couldn't be told. Shown as nothing, never as up to date.
    #[serde(rename_all = "camelCase")]
    Unknown {
        reason: UnknownReason,
    },
}

/// Why an Item's state couldn't be told.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub enum UnknownReason {
    /// The Source didn't answer, or not in a usable way (offline, rate
    /// limit, a cut-off or unreadable answer).
    Unreachable,
    /// What's recorded can't be compared: not on GitHub, no folder hash, a
    /// version iskillo can't work out.
    NotComparable,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ItemUpdatesError {
    #[error("couldn't keep the results in {file}: {reason}")]
    Write { file: PathBuf, reason: String },
}

/// The kept file.
#[derive(Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct Kept {
    version: u64,
    #[serde(flatten)]
    updates: ItemUpdates,
}

impl Iskillo {
    /// Asks each installed Item's Source whether it has a newer version, and
    /// keeps the results in iskillo's data folder. Blocks on the network:
    /// run it off the UI thread. Fails only when the results couldn't be
    /// kept; a Source that doesn't answer leaves its Items unknown.
    pub fn check_item_updates(&self) -> Result<ItemUpdates, ItemUpdatesError> {
        let mut asker = Asker::new(self.environment.sources.as_ref());
        let mut items = self.check_skills(&mut asker);
        items.extend(self.check_plugins(&mut asker));
        drop(asker);
        let checked_at = crate::clock::timestamp(self.environment.clock.now());
        let earlier = self.kept_item_updates();
        for update in &mut items {
            update.found_at = Some(checked_at.clone());
            if update.state != unreachable_state() {
                continue;
            }
            // Offline or rate-limited: keep what an earlier check knew about
            // the same installed version, with the time it found it.
            let known = earlier
                .iter()
                .flat_map(|e| e.items.iter().map(move |u| (u, e.checked_at.as_str())));
            if let Some((before, at)) = known
                .filter(|(u, _)| u.item == update.item && u.installed == update.installed)
                .find(|(u, _)| !matches!(u.state, UpdateState::Unknown { .. }))
            {
                update.state = before.state.clone();
                update.link = before.link.clone().or(update.link.take());
                update.found_at = Some(before.found_at.clone().unwrap_or_else(|| at.to_owned()));
            }
        }
        let updates = ItemUpdates { checked_at, items };
        self.keep_item_updates(&updates)?;
        Ok(updates)
    }

    /// Whether the launch check should run: no check has been kept, or the
    /// last one is at least [`ITEM_UPDATES_INTERVAL`] old (or its time is
    /// ahead of the clock). "Check now" doesn't ask this.
    pub fn item_updates_due(&self) -> bool {
        let Some(checked) = self
            .kept_file()
            .and_then(|kept| crate::clock::parse_timestamp(&kept.updates.checked_at))
        else {
            return true;
        };
        let now = crate::clock::unix_seconds(self.environment.clock.now());
        let age = now - checked;
        age < 0 || age >= ITEM_UPDATES_INTERVAL.as_secs() as i64
    }

    /// The last check's results, without asking anything: `None` when there
    /// has been no check (or its file can't be used). A result about another
    /// version than the one installed now, or an Item no longer installed,
    /// is left out. Each result names the inventory ids it is about.
    pub fn item_updates(&self) -> Option<ItemUpdates> {
        let mut updates = self.kept_item_updates()?;
        let inventory = self.inventory(Scope::Global);
        let library = library_folder(self.home());
        for update in &mut updates.items {
            update.pinned = match &update.item {
                Updatable::Skill { name, .. } => self
                    .pinned_harnesses(&library.join(name))
                    .into_iter()
                    .map(|(harness, _)| harness)
                    .collect(),
                Updatable::Plugin { .. } => Vec::new(),
            };
            update.item_ids = match &update.item {
                Updatable::Skill { name, .. } => inventory
                    .skills
                    .iter()
                    .filter(|group| matches!(group.source, Source::NpxSkills { .. }))
                    .flat_map(|group| &group.items)
                    .filter(|item| library_name(&library, item).as_deref() == Some(name))
                    .map(|item| item.id.clone())
                    .collect(),
                Updatable::Plugin { key } => std::iter::once(format!("claude:{key}"))
                    .chain(
                        inventory
                            .skills
                            .iter()
                            .filter(|group| {
                                matches!(&group.source, Source::Plugin { plugin, marketplace }
                                    if plugin_key(plugin, marketplace) == *key)
                            })
                            .flat_map(|group| &group.items)
                            .map(|item| item.id.clone()),
                    )
                    .collect(),
            };
        }
        Some(updates)
    }

    /// The kept result for the Item `item` (from `source`), if any.
    pub(crate) fn kept_update_for(&self, source: &Source, item: &Item) -> Option<ItemUpdate> {
        let wanted = match source {
            Source::NpxSkills { .. } => {
                let name = library_name(&library_folder(self.home()), item)?;
                Box::new(
                    move |u: &Updatable| matches!(u, Updatable::Skill { name: n, .. } if *n == name),
                ) as Box<dyn Fn(&Updatable) -> bool>
            }
            Source::Plugin {
                plugin,
                marketplace,
            } => {
                let key = plugin_key(plugin, marketplace);
                Box::new(
                    move |u: &Updatable| matches!(u, Updatable::Plugin { key: k } if *k == key),
                )
            }
            _ => return None,
        };
        self.kept_item_updates()?
            .items
            .into_iter()
            .find(|update| wanted(&update.item))
    }

    /// The kept results still about what's installed now.
    fn kept_item_updates(&self) -> Option<ItemUpdates> {
        let kept = self.kept_file()?;
        let skills = installed_skills(self.home(), self.environment.xdg_state_home.as_deref());
        let plugins = installed_plugins(self.home());
        let mut updates = kept.updates;
        updates.items.retain(|update| {
            let now = match &update.item {
                Updatable::Skill { name, .. } => skills.get(name).map(|(_, hash)| hash.clone()),
                Updatable::Plugin { key } => plugins.get(key).map(|(version, _)| version.clone()),
            };
            now.as_deref() == Some(update.installed.as_str())
        });
        for update in &mut updates.items {
            update.item_ids.clear();
            update.pinned.clear();
        }
        Some(updates)
    }

    /// The kept file as it is, in this format.
    fn kept_file(&self) -> Option<Kept> {
        let text = crate::read::settings(&self.item_updates_file()).ok()?;
        let kept: Kept = crate::parse::json(&text).ok()?;
        (kept.version == FILE_VERSION).then_some(kept)
    }

    fn keep_item_updates(&self, updates: &ItemUpdates) -> Result<(), ItemUpdatesError> {
        let file = self.item_updates_file();
        let failed = |e: std::io::Error| ItemUpdatesError::Write {
            file: file.clone(),
            reason: e.to_string(),
        };
        std::fs::create_dir_all(&self.environment.data_dir).map_err(failed)?;
        let kept = Kept {
            version: FILE_VERSION,
            updates: updates.clone(),
        };
        let mut text = serde_json::to_string_pretty(&kept).expect("results serialize");
        text.push('\n');
        crate::atomic::replace_file(&file, text.as_bytes()).map_err(failed)
    }

    fn item_updates_file(&self) -> PathBuf {
        self.environment.data_dir.join(ITEM_UPDATES_FILE)
    }

    fn check_skills(&self, asker: &mut Asker<'_>) -> Vec<ItemUpdate> {
        let skills = installed_skills(self.home(), self.environment.xdg_state_home.as_deref());
        skills
            .into_iter()
            .map(|(name, (entry, installed))| {
                let item = Updatable::Skill {
                    name,
                    repository: entry.source.clone(),
                };
                let (state, link) = check_skill(asker, &entry, &installed);
                ItemUpdate {
                    item,
                    installed,
                    state,
                    link,
                    found_at: None,
                    item_ids: Vec::new(),
                    pinned: Vec::new(),
                }
            })
            .collect()
    }

    fn check_plugins(&self, asker: &mut Asker<'_>) -> Vec<ItemUpdate> {
        let home = self.home();
        let installed = installed_plugins(home);
        if installed.is_empty() {
            return Vec::new();
        }
        let known = plugin_read::json(&join(home, KNOWN_MARKETPLACES))
            .ok()
            .flatten()
            .and_then(|json| json.as_object().cloned())
            .unwrap_or_default();
        let claude = ClaudeSettings::read(home, &self.environment.claude_code_system);
        // Each marketplace's catalog, asked once and lent to its Plugins.
        let mut catalogs: HashMap<String, Result<Value, Failure>> = HashMap::new();
        installed
            .into_iter()
            .map(|(key, (version, commit))| {
                let (name, marketplace) = split_key(&key);
                let known = known.get(marketplace).unwrap_or(&Value::Null);
                let source = known.get("source").unwrap_or(&Value::Null);
                let at = GitHubMarketplace::of(source);
                let marketplace_link = at.as_ref().map(|at| github_link(&at.repo, None, ""));
                let (state, link) = if claude.auto_updates(marketplace, known, source) {
                    if needs_headers_helper(known, source, name) {
                        // Claude Code's auto-update skips it.
                        (not_comparable(), marketplace_link)
                    } else {
                        (UpdateState::AutoUpdates, marketplace_link)
                    }
                } else if version.is_empty() || version == "unknown" {
                    (not_comparable(), marketplace_link)
                } else if let Some(at) = at {
                    let catalog = catalogs
                        .entry(marketplace.to_owned())
                        .or_insert_with(|| asker.json(&at.catalog_url()));
                    check_plugin(
                        asker,
                        &at,
                        catalog.as_ref().map_err(|f| *f),
                        name,
                        &version,
                        commit.as_deref(),
                    )
                } else {
                    (not_comparable(), None)
                };
                ItemUpdate {
                    item: Updatable::Plugin { key },
                    installed: version,
                    state,
                    link,
                    found_at: None,
                    item_ids: Vec::new(),
                    pinned: Vec::new(),
                }
            })
            .collect()
    }
}

/// Whether the Plugin `name`'s entry in Claude Code's own copy of the
/// marketplace (`installLocation` in `known_marketplaces.json`) declares a
/// `headersHelper`.
fn needs_headers_helper(known: &Value, source: &Value, name: &str) -> bool {
    let Some(location) = known.get("installLocation").and_then(Value::as_str) else {
        return false;
    };
    let path = source
        .get("path")
        .and_then(Value::as_str)
        .filter(|p| {
            matches!(
                source.get("source").and_then(Value::as_str),
                Some("github" | "git")
            ) && plain_path(p)
        })
        .unwrap_or(".claude-plugin/marketplace.json");
    let Ok(Some(catalog)) = plugin_read::json(&Path::new(location).join(path)) else {
        return false;
    };
    catalog_entry(&catalog, name).is_some_and(|entry| entry.get("headersHelper").is_some())
}

/// The entry for the Plugin `name` in a marketplace catalog.
fn catalog_entry<'a>(catalog: &'a Value, name: &str) -> Option<&'a Value> {
    catalog
        .get("plugins")
        .and_then(Value::as_array)?
        .iter()
        .find(|p| p.get("name").and_then(Value::as_str) == Some(name))
}

fn not_comparable() -> UpdateState {
    UpdateState::Unknown {
        reason: UnknownReason::NotComparable,
    }
}

fn unreachable_state() -> UpdateState {
    UpdateState::Unknown {
        reason: UnknownReason::Unreachable,
    }
}

/// Whether `text` from a Source (a version) may be kept and shown: short,
/// with no control, invisible or direction-changing characters, which could
/// make "Version …" read as something it isn't.
fn usable_text(text: &str) -> bool {
    text.chars().count() <= MOST_VERSION_CHARS
        && !text.chars().any(|c| {
            c.is_control()
                || matches!(c,
                    '\u{061C}' | '\u{180E}' | '\u{200B}'..='\u{200F}' | '\u{2028}'..='\u{202E}'
                    | '\u{2060}'..='\u{206F}' | '\u{FEFF}' | '\u{FFF9}'..='\u{FFFB}')
        })
}

/// `text` if it is [`usable_text`], else empty (as if not recorded).
fn usable_or_empty(text: String) -> String {
    if usable_text(&text) {
        text
    } else {
        String::new()
    }
}

fn plugin_key(plugin: &str, marketplace: &str) -> String {
    if marketplace.is_empty() {
        plugin.to_owned()
    } else {
        format!("{plugin}@{marketplace}")
    }
}

/// The Library folder, resolved.
fn library_folder(home: &Path) -> PathBuf {
    let library = join(home, library::FOLDER);
    dunce::canonicalize(&library).unwrap_or(library)
}

/// The Library folder name (lock key) of a Library Skill `item`.
pub(crate) fn library_name(library: &Path, item: &Item) -> Option<String> {
    let rel = item.folder.path.strip_prefix(library).ok()?;
    Some(
        rel.components()
            .next()?
            .as_os_str()
            .to_string_lossy()
            .into_owned(),
    )
}

/// Each Skill installed in the Library with a lock record: its record and
/// its folder hash (empty when it has none), by folder name.
fn installed_skills(
    home: &Path,
    xdg_state_home: Option<&Path>,
) -> BTreeMap<String, (library::LockEntry, String)> {
    let Ok(text) = crate::read::settings(&library::lock_path(home, xdg_state_home)) else {
        return BTreeMap::new();
    };
    let Ok(lock) = SkillLock::parse(&text) else {
        return BTreeMap::new();
    };
    let folder = join(home, library::FOLDER);
    lock.skills
        .keys()
        .filter(|name| {
            name.len() <= MOST_NAME_BYTES
                && is_segment(name)
                && folder.join(name.as_str()).symlink_metadata().is_ok()
        })
        .filter_map(|name| {
            let mut entry = lock.entry(name)?;
            if !is_repo(&entry.source) {
                entry.source.clear();
            }
            let hash =
                usable_or_empty(text_field(&entry.other, "skillFolderHash").unwrap_or_default());
            Some((name.clone(), (entry, hash)))
        })
        .collect()
}

/// Each installed Claude Code Plugin: the version and commit its install
/// records (the user's install, else the first), by key.
fn installed_plugins(home: &Path) -> BTreeMap<String, (String, Option<String>)> {
    let mut installed: BTreeMap<String, (String, Option<String>, bool)> = BTreeMap::new();
    for record in claude_code::records(home, &mut Vec::new()) {
        if record.key.len() > MOST_NAME_BYTES {
            continue;
        }
        let user = record.scope == "user";
        let found = (
            usable_or_empty(record.version.clone().unwrap_or_default()),
            record.commit.clone(),
            user,
        );
        match installed.get(&record.key) {
            Some((_, _, true)) => {}
            Some(_) if !user => {}
            _ => {
                installed.insert(record.key.clone(), found);
            }
        }
    }
    installed
        .into_iter()
        .map(|(key, (version, commit, _))| (key, (version, commit)))
        .collect()
}

fn text_field(fields: &Map<String, Value>, key: &str) -> Option<String> {
    fields
        .get(key)
        .and_then(Value::as_str)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// One Skill against its folder on GitHub now.
fn check_skill(
    asker: &mut Asker<'_>,
    entry: &library::LockEntry,
    installed: &str,
) -> (UpdateState, Option<String>) {
    let repo = entry.source.as_str();
    let folder = text_field(&entry.other, "skillPath").and_then(|path| skill_folder(&path));
    let reference = text_field(&entry.other, "ref");
    let (Some(folder), true, true, true) = (
        folder,
        entry.source_type.as_deref() == Some("github"),
        is_repo(repo),
        is_sha(installed),
    ) else {
        return (not_comparable(), None);
    };
    let link = Some(github_link(repo, reference.as_deref(), &folder));
    let url = format!(
        "https://api.github.com/repos/{repo}/git/trees/{}?recursive=1",
        encode(reference.as_deref().unwrap_or("HEAD"))
    );
    let tree = match asker.tree(&url) {
        Ok(tree) => tree,
        Err(_) => return (unreachable_state(), link),
    };
    let latest = if folder.is_empty() {
        Some(tree.sha.as_str())
    } else {
        tree.folders.get(&folder).map(String::as_str)
    };
    let state = match latest {
        Some(latest) if latest.eq_ignore_ascii_case(installed) => UpdateState::UpToDate,
        Some(latest) => UpdateState::Available {
            latest: latest.to_owned(),
        },
        None if tree.truncated => unreachable_state(),
        None => not_comparable(),
    };
    (state, link)
}

/// A Trees API answer.
#[derive(Deserialize)]
struct Tree {
    sha: String,
    #[serde(default)]
    truncated: bool,
    #[serde(default)]
    tree: Vec<TreeEntry>,
}

#[derive(Deserialize)]
struct TreeEntry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    sha: String,
}

/// What a check keeps of a Trees API answer: the root's tree SHA and each
/// folder's, nothing else.
struct TreeIndex {
    sha: String,
    truncated: bool,
    folders: HashMap<String, String>,
}

impl TreeIndex {
    /// `None` when an answer's SHAs aren't SHAs.
    fn of(tree: Tree) -> Option<TreeIndex> {
        if !is_sha(&tree.sha) {
            return None;
        }
        let folders = tree
            .tree
            .into_iter()
            .filter(|e| e.kind == "tree" && is_sha(&e.sha) && e.path.len() <= MOST_PATH_BYTES)
            .map(|e| (e.path, e.sha))
            .collect();
        Some(TreeIndex {
            sha: tree.sha,
            truncated: tree.truncated,
            folders,
        })
    }
}

/// The folder of a `skillPath` as `npx skills` works it out: without a
/// trailing `SKILL.md` (any case) or `/`; empty for a Skill at the root.
/// `None` when it isn't a plain path inside the repository.
fn skill_folder(skill_path: &str) -> Option<String> {
    let path = skill_path.replace('\\', "/");
    let lower = path.to_ascii_lowercase();
    let folder = if lower.ends_with("skill.md") {
        &path[..path.len() - "skill.md".len()]
    } else {
        &path[..]
    };
    let folder = folder.trim_end_matches('/');
    if folder.is_empty() {
        return Some(String::new());
    }
    plain_path(folder).then(|| folder.to_owned())
}

/// Whether `path` is `/`-separated plain names: nothing empty, `.` or `..`,
/// and not too long to be one.
fn plain_path(path: &str) -> bool {
    path.len() <= MOST_PATH_BYTES && path.split('/').all(is_segment)
}

fn is_segment(name: &str) -> bool {
    !name.is_empty()
        && name != "."
        && name != ".."
        && !name.contains(['/', '\\', '?', '#', '%'])
        && !name.chars().any(char::is_control)
}

/// Whether `repo` is a GitHub `owner/repo`.
fn is_repo(repo: &str) -> bool {
    let mut parts = repo.split('/');
    let ok = |part: Option<&str>| {
        part.is_some_and(|p| {
            !p.is_empty()
                && p != "."
                && p != ".."
                && p.chars()
                    .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        })
    };
    ok(parts.next()) && ok(parts.next()) && parts.next().is_none()
}

fn is_sha(text: &str) -> bool {
    text.len() == 40 && text.chars().all(|c| c.is_ascii_hexdigit())
}

/// `text` with everything but unreserved characters percent-encoded, like
/// JavaScript's `encodeURIComponent` for refs.
fn encode(text: &str) -> String {
    let mut out = String::new();
    for byte in text.bytes() {
        if byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~') {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

/// `path` with each segment encoded.
fn encode_path(path: &str) -> String {
    path.split('/').map(encode).collect::<Vec<_>>().join("/")
}

/// The page for `repo` on GitHub: the repository, or a folder at `reference`
/// (`HEAD` when none).
fn github_link(repo: &str, reference: Option<&str>, folder: &str) -> String {
    if folder.is_empty() && reference.is_none() {
        return format!("https://github.com/{repo}");
    }
    let mut link = format!(
        "https://github.com/{repo}/tree/{}",
        encode(reference.unwrap_or("HEAD"))
    );
    if !folder.is_empty() {
        link.push('/');
        link.push_str(&encode_path(folder));
    }
    link
}

/// A raw file in `repo` at `reference`.
fn raw_url(repo: &str, reference: &str, path: &str) -> String {
    format!(
        "https://raw.githubusercontent.com/{repo}/{}/{}",
        encode(reference),
        encode_path(path)
    )
}

/// What Claude Code's settings say about auto-update: each marketplace's
/// `autoUpdate` in `extraKnownMarketplaces` (the organization's files first,
/// then the user's) and whether the pass is off.
struct ClaudeSettings {
    extra: Map<String, Value>,
    pass_off: bool,
}

impl ClaudeSettings {
    fn read(home: &Path, system: &Path) -> ClaudeSettings {
        let mut files = claude_code::managed_files(system);
        files.push(join(home, USER_SETTINGS));
        let mut extra = Map::new();
        let mut env = Map::new();
        // Lowest first, so the organization's override the user's.
        for file in files.iter().rev() {
            let Ok(Some(json)) = plugin_read::json(file) else {
                continue;
            };
            if let Some(found) = json
                .get("extraKnownMarketplaces")
                .and_then(Value::as_object)
            {
                for (name, entry) in found {
                    if entry.get("autoUpdate").and_then(Value::as_bool).is_some() {
                        extra.insert(name.clone(), entry.clone());
                    }
                }
            }
            if let Some(found) = json.get("env").and_then(Value::as_object) {
                env.extend(found.clone());
            }
        }
        let set = |name: &str| {
            env.get(name).is_some_and(|value| match value {
                Value::String(s) => !s.is_empty() && s != "0" && !s.eq_ignore_ascii_case("false"),
                Value::Bool(b) => *b,
                Value::Number(n) => n.as_f64() != Some(0.0),
                _ => false,
            })
        };
        let pass_off = UPDATES_OFF.iter().any(|name| set(name)) && !set(FORCE_PLUGIN_UPDATES);
        ClaudeSettings { extra, pass_off }
    }

    /// Whether Claude Code updates the marketplace `name` by itself.
    fn auto_updates(&self, name: &str, known: &Value, source: &Value) -> bool {
        if self.pass_off {
            return false;
        }
        if let Some(on) = self
            .extra
            .get(name)
            .and_then(|entry| entry.get("autoUpdate"))
            .and_then(Value::as_bool)
        {
            return on;
        }
        if let Some(on) = known.get("autoUpdate").and_then(Value::as_bool) {
            return on;
        }
        OFFICIAL_AUTO_UPDATING.contains(&name)
            && GitHubMarketplace::of(source).is_some_and(|at| {
                at.repo
                    .split('/')
                    .next()
                    .is_some_and(|owner| owner.eq_ignore_ascii_case("anthropics"))
            })
    }
}

/// A marketplace kept in a GitHub repository.
struct GitHubMarketplace {
    repo: String,
    reference: Option<String>,
    /// The catalog's path in the repository.
    path: String,
}

impl GitHubMarketplace {
    /// A `github` source, or a `git` one whose URL is on github.com.
    fn of(source: &Value) -> Option<GitHubMarketplace> {
        let text = |key: &str| {
            source
                .get(key)
                .and_then(Value::as_str)
                .filter(|s| !s.is_empty())
                .map(str::to_owned)
        };
        let repo = match source.get("source").and_then(Value::as_str)? {
            "github" => text("repo")?,
            "git" => github_repo_of(&text("url")?)?,
            _ => return None,
        };
        let path = text("path").unwrap_or_else(|| ".claude-plugin/marketplace.json".to_owned());
        (is_repo(&repo) && plain_path(&path)).then(|| GitHubMarketplace {
            repo,
            reference: text("ref"),
            path,
        })
    }

    fn reference(&self) -> &str {
        self.reference.as_deref().unwrap_or("HEAD")
    }

    fn catalog_url(&self) -> String {
        raw_url(&self.repo, self.reference(), &self.path)
    }

    /// The marketplace root (the folder holding `.claude-plugin/`), relative
    /// to the repository root, when the catalog is where Claude Code expects.
    fn root(&self) -> Option<String> {
        let parent = self.path.rsplit_once('/').map(|(dir, _)| dir)?;
        if parent == ".claude-plugin" {
            return Some(String::new());
        }
        parent.strip_suffix("/.claude-plugin").map(str::to_owned)
    }
}

/// `owner/repo` of an `https://github.com/owner/repo(.git)` address.
fn github_repo_of(url: &str) -> Option<String> {
    let rest = url.strip_prefix("https://github.com/")?;
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    is_repo(rest).then(|| rest.to_owned())
}

/// One Plugin against its marketplace's entry now.
fn check_plugin(
    asker: &mut Asker<'_>,
    at: &GitHubMarketplace,
    catalog: Result<&Value, Failure>,
    name: &str,
    installed: &str,
    commit: Option<&str>,
) -> (UpdateState, Option<String>) {
    let marketplace_link = Some(github_link(&at.repo, None, ""));
    let Ok(catalog) = catalog else {
        return (unreachable_state(), marketplace_link);
    };
    let Some(entry) = catalog_entry(catalog, name) else {
        return (not_comparable(), marketplace_link);
    };
    let Some(place) = PluginPlace::of(at, catalog, entry) else {
        return (not_comparable(), marketplace_link);
    };
    let link = Some(place.link.clone());
    let entry_version = match entry.get("version").and_then(Value::as_str) {
        Some("") | None => None,
        Some(version) if usable_text(version) => Some(version.to_owned()),
        Some(_) => return (not_comparable(), link),
    };
    // Where the manifest is: in the marketplace's own repository (whose
    // catalog just answered), or in another one at the commit it is at now,
    // so that a 404 means "no manifest", not "private" or "no such ref".
    let (manifest_url, sha) = match &place.at {
        At::Marketplace { manifest_url } => (manifest_url.clone(), None),
        At::Repo {
            repo, rev, path, ..
        } => {
            let sha = match rev {
                Rev::Sha(sha) => sha.clone(),
                Rev::Ref(reference) => match asker.commit(repo, reference.as_deref()) {
                    Ok(sha) => sha,
                    Err(_) => return (unreachable_state(), link),
                },
            };
            (raw_url(repo, &sha, &manifest_path(path)), Some(sha))
        }
    };
    // The manifest first, then the entry, then the source's commit.
    let latest = match asker.json(&manifest_url) {
        Ok(manifest) => match manifest.get("version").and_then(Value::as_str) {
            Some("") | None => entry_version,
            Some(version) if usable_text(version) => Some(version.to_owned()),
            Some(_) => return (not_comparable(), link),
        },
        Err(Failure::NotFound) => entry_version,
        Err(Failure::Unreachable) => return (unreachable_state(), link),
    };
    let (latest, from_commit) = match (latest, &place.at, sha) {
        (Some(version), _, _) => (version, false),
        (
            None,
            At::Repo {
                commit_version: true,
                ..
            },
            Some(sha),
        ) => (sha[..12].to_owned(), true),
        // A relative entry's version would be its folder's commit, and a
        // `git-subdir` one's carries a hash of its path: not reproducible.
        (None, _, _) => return (not_comparable(), link),
    };
    let same = latest == installed
        || (from_commit
            && commit.is_some_and(|c| {
                c.to_ascii_lowercase()
                    .starts_with(&latest.to_ascii_lowercase())
            }));
    let state = if same {
        UpdateState::UpToDate
    } else {
        UpdateState::Available { latest }
    };
    (state, link)
}

/// Where a marketplace entry's Plugin is on GitHub.
struct PluginPlace {
    at: At,
    link: String,
}

enum At {
    /// Inside the marketplace's repository, at the catalog's ref.
    Marketplace { manifest_url: String },
    /// In a repository of its own (`github`, `url`), or a folder of one
    /// (`git-subdir`).
    Repo {
        repo: String,
        rev: Rev,
        path: String,
        /// Whether, with no version set, the commit gives the version.
        commit_version: bool,
    },
}

enum Rev {
    /// A pinned commit.
    Sha(String),
    /// A branch or tag, or the default branch.
    Ref(Option<String>),
}

impl PluginPlace {
    fn of(at: &GitHubMarketplace, catalog: &Value, entry: &Value) -> Option<PluginPlace> {
        match entry.get("source")? {
            Value::String(relative) => {
                let rel = relative_dir(catalog, relative)?;
                let root = at.root()?;
                let dir = [root.as_str(), rel.as_str()]
                    .iter()
                    .filter(|part| !part.is_empty())
                    .copied()
                    .collect::<Vec<_>>()
                    .join("/");
                Some(PluginPlace {
                    at: At::Marketplace {
                        manifest_url: raw_url(&at.repo, at.reference(), &manifest_path(&dir)),
                    },
                    link: github_link(&at.repo, Some(at.reference()), &dir),
                })
            }
            source @ Value::Object(_) => {
                let text = |key: &str| {
                    source
                        .get(key)
                        .and_then(Value::as_str)
                        .filter(|s| !s.is_empty() && s.len() <= MOST_PATH_BYTES)
                        .map(str::to_owned)
                };
                let reference = text("ref");
                let rev = match text("sha").filter(|s| is_sha(s)) {
                    Some(sha) => Rev::Sha(sha.to_ascii_lowercase()),
                    None => Rev::Ref(reference.clone()),
                };
                match text("source")?.as_str() {
                    kind @ ("github" | "url") => {
                        let repo = if kind == "github" {
                            text("repo").filter(|r| is_repo(r))?
                        } else {
                            github_repo_of(&text("url")?)?
                        };
                        Some(PluginPlace {
                            link: github_link(&repo, reference.as_deref(), ""),
                            at: At::Repo {
                                repo,
                                rev,
                                path: String::new(),
                                commit_version: true,
                            },
                        })
                    }
                    "git-subdir" => {
                        let url = text("url")?;
                        let repo = if is_repo(&url) {
                            url
                        } else {
                            github_repo_of(&url)?
                        };
                        let path = text("path")?;
                        let path = path.trim_matches('/');
                        if !plain_path(path) {
                            return None;
                        }
                        Some(PluginPlace {
                            link: github_link(
                                &repo,
                                Some(reference.as_deref().unwrap_or("HEAD")),
                                path,
                            ),
                            at: At::Repo {
                                repo,
                                rev,
                                path: path.to_owned(),
                                // Its version carries a hash of the path too.
                                commit_version: false,
                            },
                        })
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

fn manifest_path(dir: &str) -> String {
    if dir.is_empty() {
        ".claude-plugin/plugin.json".to_owned()
    } else {
        format!("{dir}/.claude-plugin/plugin.json")
    }
}

/// The folder a relative entry source names, from the marketplace root:
/// `./x/y` or `.` (the root), or a bare name under `metadata.pluginRoot`.
fn relative_dir(catalog: &Value, source: &str) -> Option<String> {
    let rel = if source == "." || source == "./" {
        String::new()
    } else if let Some(rest) = source.strip_prefix("./") {
        rest.trim_end_matches('/').to_owned()
    } else if !source.contains('/') {
        let root = catalog
            .get("metadata")
            .and_then(|m| m.get("pluginRoot"))
            .and_then(Value::as_str)?;
        let root = root
            .strip_prefix("./")
            .unwrap_or(root)
            .trim_end_matches('/');
        if root.is_empty() || root == "." {
            source.to_owned()
        } else {
            format!("{root}/{source}")
        }
    } else {
        return None;
    };
    (rel.is_empty() || plain_path(&rel)).then_some(rel)
}

/// Why a request gave nothing usable.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Failure {
    /// The Source said there's nothing there.
    NotFound,
    /// Anything else: offline, refused, the request budget spent, a body
    /// that isn't JSON.
    Unreachable,
}

/// The [`SourceClient`] for one check: at most [`MOST_API_REQUESTS`] to the
/// GitHub API, and none after one fails. Answers are parsed as they come
/// and only what's needed is kept: each repository's tree index and commit,
/// asked once. Catalogs are kept by the caller, one per marketplace.
struct Asker<'a> {
    sources: &'a dyn SourceClient,
    api_requests: usize,
    /// An API request failed (offline, or the hourly limit reached).
    api_failed: bool,
    trees: HashMap<String, Result<TreeIndex, Failure>>,
    commits: HashMap<String, Result<String, Failure>>,
}

const GITHUB_API: &str = "https://api.github.com/";

impl<'a> Asker<'a> {
    fn new(sources: &'a dyn SourceClient) -> Asker<'a> {
        Asker {
            sources,
            api_requests: 0,
            api_failed: false,
            trees: HashMap::new(),
            commits: HashMap::new(),
        }
    }

    fn get(&mut self, url: &str) -> Result<Vec<u8>, Failure> {
        let api = url.starts_with(GITHUB_API);
        if api {
            if self.api_failed || self.api_requests >= MOST_API_REQUESTS {
                return Err(Failure::Unreachable);
            }
            self.api_requests += 1;
        }
        let answer = self.sources.get(url).map_err(|e| match e {
            SourceError::NotFound { .. } => Failure::NotFound,
            _ => Failure::Unreachable,
        });
        if api && answer == Err(Failure::Unreachable) {
            self.api_failed = true;
        }
        answer
    }

    /// A JSON answer; a body that isn't JSON counts as unreachable.
    fn json(&mut self, url: &str) -> Result<Value, Failure> {
        let body = self.get(url)?;
        crate::parse::json_bytes(&body).map_err(|_| Failure::Unreachable)
    }

    /// A Trees API answer's index, asked once per address.
    fn tree(&mut self, url: &str) -> Result<&TreeIndex, Failure> {
        if !self.trees.contains_key(url) {
            let index = self.get(url).and_then(|body| {
                crate::parse::json_bytes::<Tree>(&body)
                    .ok()
                    .and_then(TreeIndex::of)
                    .ok_or(Failure::Unreachable)
            });
            self.trees.insert(url.to_owned(), index);
        }
        self.trees[url].as_ref().map_err(|f| *f)
    }

    /// The commit `repo` is at on `reference` (its default branch when
    /// none), asked once per repository and ref.
    fn commit(&mut self, repo: &str, reference: Option<&str>) -> Result<String, Failure> {
        let url = format!(
            "{GITHUB_API}repos/{repo}/commits/{}",
            encode(reference.unwrap_or("HEAD"))
        );
        if let Some(answer) = self.commits.get(&url) {
            return answer.clone();
        }
        let answer =
            self.json(&url)
                .and_then(|commit| match commit.get("sha").and_then(Value::as_str) {
                    Some(sha) if is_sha(sha) => Ok(sha.to_ascii_lowercase()),
                    _ => Err(Failure::Unreachable),
                });
        self.commits.insert(url, answer.clone());
        answer
    }
}
