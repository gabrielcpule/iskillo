//! Plugins: what each Harness has installed, where from (its marketplace),
//! its version, what it contains, and whether it's on, Everywhere or in a
//! Project.
//!
//! Built fresh from the native files on every call (ADR 0004), like the
//! Skills inventory. Each Harness adapter reports its own Plugins; a Plugin
//! is always one Harness's (a Claude Code Plugin and a Codex Plugin of the
//! same name are two Plugins). Turning one on or off writes that Harness's
//! own switch ([`crate::plugins::turn`], ADR 0002); where a Harness has none,
//! the Plugin says why ([`Plugin::no_switch`]).

pub(crate) mod claude_code;
pub(crate) mod codex;
pub(crate) mod opencode;
pub(crate) mod read;
mod turn;

use crate::inventory::folder;
use crate::inventory::{GroupCount, Problem, ProjectSetting, Scope, State};
use crate::{Harness, Iskillo, ShownPath};
use serde::Serialize;
use std::path::Path;

pub use turn::PluginTurnError;

/// The Plugins the Harnesses have in one Scope.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugins {
    pub scope: Scope,
    /// The Harnesses on this machine, in [`Harness`] order: one column each.
    pub harnesses: Vec<Harness>,
    /// One group per Harness and marketplace, Harness by Harness.
    pub groups: Vec<PluginGroup>,
    /// Things that couldn't be read. Reported, never fatal.
    pub problems: Vec<Problem>,
}

impl Plugins {
    /// Every Plugin, group by group.
    pub fn all(&self) -> impl Iterator<Item = &Plugin> {
        self.groups.iter().flat_map(|group| &group.plugins)
    }

    /// How many Plugins are on in each Harness, over every group.
    pub fn counts(&self) -> Vec<GroupCount> {
        counts(&self.harnesses, self.all())
    }
}

/// The Plugins one Harness installed from one marketplace.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct PluginGroup {
    /// Stable and unique: `<harness>:<marketplace>`, like `claude:acme-tools`.
    pub id: String,
    pub harness: Harness,
    pub marketplace: String,
    /// Where the marketplace comes from, such as `owner/repo` on GitHub,
    /// when the Harness recorded it.
    pub repository: Option<String>,
    /// Sorted by name.
    pub plugins: Vec<Plugin>,
    /// "x of y on", one per Harness in [`Plugins::harnesses`].
    pub counts: Vec<GroupCount>,
}

/// One installed Plugin of one Harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Plugin {
    /// Stable and unique: `<harness>:<key>`, like
    /// `claude:commit-helper@acme-tools`.
    pub id: String,
    /// The Harness's own name for it, which its switch is keyed by: for
    /// Claude Code and Codex `<plugin>@<marketplace>`, for OpenCode the
    /// package or file it loads.
    pub key: String,
    pub name: String,
    pub marketplace: String,
    pub harness: Harness,
    pub description: Option<String>,
    /// Its manifest's version, else a short commit, else what the Harness
    /// recorded.
    pub version: Option<String>,
    /// Where its files are.
    pub folder: Option<ShownPath>,
    /// How many of each part it brings.
    pub contents: Contents,
    /// The events its hooks run commands on, such as `SessionStart`. Hooks
    /// are shown, never managed here (that's later, #6).
    pub hook_events: Vec<String>,
    /// Whether it runs commands or code of its own when it's on: hooks, or
    /// an OpenCode Plugin (which is code OpenCode runs).
    pub runs_code: bool,
    pub state: State,
    /// Whether `state` can't be told: an OpenCode setting may or may not be
    /// about this Plugin, whose id iskillo can't read. `state` is then the
    /// cautious answer, on.
    pub state_unknown: bool,
    /// Who installed it for where.
    pub installed: Installed,
    /// Why it can't be turned on or off here; `None` when it can.
    pub no_switch: Option<NoSwitch>,
    /// In a Project: whether it follows Everywhere or the Project has its
    /// own setting, and how a switch here saves. `None` Everywhere.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub project: Option<ProjectSetting>,
}

/// How many of each part a Plugin brings.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Contents {
    pub skills: usize,
    pub mcp_servers: usize,
    pub commands: usize,
    pub agents: usize,
    /// Hook commands, each run by the Harness on some event.
    pub hooks: usize,
}

/// Where a Plugin was installed for.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Installed {
    /// For the user, everywhere.
    User,
    /// For one Project, recorded in its shared settings (Claude Code's
    /// `--scope project`).
    #[serde(rename_all = "camelCase")]
    Project { project: ShownPath },
    /// For one Project, just for the user (Claude Code's `--scope local`).
    #[serde(rename_all = "camelCase")]
    Local { project: ShownPath },
}

/// Why a Plugin can't be turned on or off here. The UI words each one.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NoSwitch {
    /// Codex loads it because it was installed from the user's ChatGPT
    /// account (`.codex-remote-plugin-install.json` beside its versions), not
    /// from a `[plugins."<id>"]` entry iskillo could switch.
    CodexRemotePlugin,
    /// OpenCode's off switch names the id a Plugin's code exports, and
    /// iskillo can't read this one's without running it.
    OpenCodeIdUnknown,
    /// OpenCode turns it off with an entry outside the settings file a switch
    /// here would write, or with a wildcard. Only adding its id could turn it
    /// on, and OpenCode installs an added name it doesn't know from npm.
    OpenCodeOffElsewhere,
    /// `[features] plugins = false` turns every Plugin off in Codex.
    CodexPluginsOff,
    /// The organization's settings decide, over every other file.
    Organization,
}

/// A Plugin one adapter found, before grouping.
pub(crate) struct Found {
    pub(crate) repository: Option<String>,
    pub(crate) plugin: Plugin,
}

impl Iskillo {
    /// Every Plugin the Harnesses have in `scope`, grouped by Harness and
    /// marketplace, with what each contains and whether it's on. In a
    /// Project, also the Plugins installed only for it, and for each whether
    /// it follows Everywhere there. Reads only; changes nothing.
    pub fn plugins(&self, scope: Scope) -> Plugins {
        let home = folder::canonical(self.home()).unwrap_or_else(|_| self.home().to_path_buf());
        let project = match &scope {
            Scope::Project(folder) => {
                Some(folder::canonical(folder).unwrap_or_else(|_| folder.clone()))
            }
            Scope::Global => None,
        };
        let mut problems = Vec::new();
        let mut harnesses = vec![Harness::ClaudeCode];
        let mut found = claude_code::plugins(
            &claude_code::Where {
                home: &home,
                system: &self.environment.claude_code_system,
                project: project.as_deref(),
                platform: self.platform(),
            },
            &mut problems,
        );
        if codex::on_machine(&home) {
            harnesses.push(Harness::Codex);
            found.extend(codex::plugins(&home, project.as_deref(), &mut problems));
        }
        if opencode::on_machine(&home) {
            harnesses.push(Harness::OpenCode);
            found.extend(opencode::plugins(&home, project.as_deref(), &mut problems));
        }
        Plugins {
            groups: group(&harnesses, found),
            scope,
            harnesses,
            problems,
        }
    }
}

fn group(harnesses: &[Harness], found: Vec<Found>) -> Vec<PluginGroup> {
    let mut groups: Vec<PluginGroup> = Vec::new();
    for found in found {
        let id = format!(
            "{}:{}",
            harness_id(found.plugin.harness),
            found.plugin.marketplace
        );
        match groups.iter_mut().find(|g| g.id == id) {
            Some(group) => {
                if group.repository.is_none() {
                    group.repository = found.repository;
                }
                group.plugins.push(found.plugin);
            }
            None => groups.push(PluginGroup {
                id,
                harness: found.plugin.harness,
                marketplace: found.plugin.marketplace.clone(),
                repository: found.repository,
                plugins: vec![found.plugin],
                counts: Vec::new(),
            }),
        }
    }
    for group in &mut groups {
        group
            .plugins
            .sort_by(|a, b| a.name.cmp(&b.name).then(a.id.cmp(&b.id)));
        group.counts = counts(harnesses, &group.plugins);
    }
    groups.sort_by(|a, b| {
        a.harness
            .cmp(&b.harness)
            .then(a.marketplace.cmp(&b.marketplace))
    });
    groups
}

/// "x of y on" per Harness. A Plugin without a switch here counts as
/// managed elsewhere.
fn counts<'a>(
    harnesses: &[Harness],
    plugins: impl IntoIterator<Item = &'a Plugin>,
) -> Vec<GroupCount> {
    let mut counts: Vec<GroupCount> = harnesses
        .iter()
        .map(|&harness| GroupCount::new(harness, 0, 0, 0))
        .collect();
    for plugin in plugins {
        let Some(count) = counts.iter_mut().find(|c| c.harness == plugin.harness) else {
            continue;
        };
        if plugin.no_switch.is_some() {
            count.managed_elsewhere += 1;
        } else {
            count.of += 1;
            if plugin.state == State::On && !plugin.state_unknown {
                count.on += 1;
            }
        }
    }
    counts
}

/// The short id the UI and Plugin ids use for a Harness.
pub(crate) fn harness_id(harness: Harness) -> &'static str {
    match harness {
        Harness::ClaudeCode => "claude",
        Harness::Codex => "codex",
        Harness::OpenCode => "opencode",
    }
}

/// `<plugin>@<marketplace>` split in two; no marketplace when there's no `@`.
pub(crate) fn split_key(key: &str) -> (&str, &str) {
    key.rsplit_once('@').unwrap_or((key, ""))
}

/// The first 7 characters of a commit, as people usually see one.
pub(crate) fn short_commit(sha: &str) -> String {
    sha.chars().take(7).collect()
}

/// Whether `path` is inside `root` once both are resolved, so a manifest
/// can't point a count outside its Plugin.
pub(crate) fn inside(root: &Path, path: &Path) -> bool {
    match (folder::canonical(root), folder::canonical(path)) {
        (Ok(root), Ok(path)) => path.starts_with(root),
        _ => false,
    }
}

/// The folders Harnesses find Plugins in on their own, for the app to watch:
/// Codex's Plugin cache and OpenCode's `plugin(s)` folders.
pub(crate) fn watched_folders(home: &Path) -> Vec<std::path::PathBuf> {
    let mut folders = vec![crate::detect::join(home, codex::CACHE)];
    folders.extend(opencode::folders(&crate::detect::join(
        home,
        crate::opencode::FOLDER,
    )));
    folders
}

/// The Plugin files and folders of a Project: its Codex config and its
/// OpenCode `plugin(s)` folders.
pub(crate) fn watched_in_project(project: &Path) -> Vec<(std::path::PathBuf, crate::WatchedKind)> {
    let mut paths = vec![(codex::project_config(project), crate::WatchedKind::File)];
    paths.extend(
        opencode::folders(&project.join(".opencode"))
            .into_iter()
            .map(|f| (f, crate::WatchedKind::Folder)),
    );
    paths
}

/// `address` with passwords and query values hidden, and nothing at all of
/// one that holds a well-known kind of key.
pub(crate) fn masked(address: &str) -> String {
    let shown = crate::mcp::mask::url(address);
    if crate::mcp::mask::holds_a_key(&shown) {
        return crate::mcp::mask::HIDDEN.to_owned();
    }
    shown
}
