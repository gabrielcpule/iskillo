//! What a front end watches to notice outside edits (story 70): every file
//! and Skills folder the inventory reads, for every Harness, plus the
//! Library's lock file and the hook and instruction files Bundles read.
//! Another installer (`npx skills`, Orchestra) or a person may change any of
//! them while iskillo is open; when one changes, the front end reads the
//! inventory again.
//!
//! Paths for Harnesses that aren't set up yet are listed too: their files may
//! appear later. The home folder itself is never listed.

use crate::detect::{Homes, description, join, shown_from_home};
use crate::inventory::{claude_code, project};
use crate::read::Fence;
use crate::{Harness, Platform, ShownPath, library, opencode};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// A file or folder iskillo reads that another tool or a person may change.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct WatchedPath {
    pub path: ShownPath,
    pub kind: WatchedKind,
}

/// Whether a watched path is one file or a folder whose whole contents count.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum WatchedKind {
    File,
    Folder,
}

/// Every path to watch, in Harness order then the lock, each listed once.
pub(crate) fn watched_paths(
    home: &Homes,
    xdg_state_home: Option<&Path>,
    data_dir: &Path,
) -> Vec<WatchedPath> {
    let mut paths: Vec<(PathBuf, WatchedKind)> = Vec::new();
    let mut add = |path: PathBuf, kind: WatchedKind| {
        if !paths.iter().any(|(listed, _)| *listed == path) {
            paths.push((path, kind));
        }
    };
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        let description = description(harness);
        // Its settings files, then the Skills folders it reads.
        let files = match harness {
            Harness::ClaudeCode => vec![
                home.join(description.skill_switches),
                home.join(claude_code::INSTALLED_PLUGINS),
                // The Plugins iskillo installed in its own marketplace.
                home.join(crate::install_plugin::MARKETPLACE_FOLDER)
                    .join(".claude-plugin")
                    .join("marketplace.json"),
                // MCP Servers and their per-Project off switches.
                home.join(crate::mcp::CLAUDE_STATE_FILE),
            ],
            Harness::Codex => vec![home.join(description.skill_switches)],
            Harness::OpenCode => {
                let mut files = opencode::every_settings_file(home);
                // Whether OpenCode reads Claude Code's Skills folder.
                files.push(home.join(opencode::SERVICE_FILE));
                files
            }
        };
        for file in files {
            add(file, WatchedKind::File);
        }
        for folder in description.skill_folders {
            add(home.join(folder), WatchedKind::Folder);
        }
    }
    // Plugins Codex and OpenCode find in folders (their settings files are
    // listed above).
    for folder in crate::plugins::watched_folders(home) {
        add(folder, WatchedKind::Folder);
    }
    // Hook and instruction files a Bundle's outside parts are in.
    for file in crate::bundles::watched_files(home, None) {
        add(file, WatchedKind::File);
    }
    // iskillo's own records the inventory reads, written by the CLI or
    // another window too: Pins and Codex's made-available links.
    add(data_dir.join(crate::pins::PINS_FILE), WatchedKind::File);
    add(
        data_dir.join(crate::make_available::MADE_AVAILABLE_FILE),
        WatchedKind::File,
    );
    add(library::lock_path(home, xdg_state_home), WatchedKind::File);
    shown(home, paths)
}

/// Every file and Skills folder the inventory reads in the Project in
/// `project`: Claude Code's shared and Just-me settings, OpenCode's Project
/// settings files, and each Harness's Project Skills folders. The Project
/// folder itself is never listed.
pub(crate) fn project_paths(home: &Homes, project: &Path, platform: Platform) -> Vec<WatchedPath> {
    let mut paths: Vec<(PathBuf, WatchedKind)> = Vec::new();
    let mut add = |path: PathBuf, kind: WatchedKind| {
        if !paths.iter().any(|(listed, _)| *listed == path) {
            paths.push((path, kind));
        }
    };
    add(project::claude_shared_settings(project), WatchedKind::File);
    add(
        project::claude_local_settings(home, project, platform),
        WatchedKind::File,
    );
    add(
        join(project, ".claude/settings.local.json"),
        WatchedKind::File,
    );
    for file in opencode::every_project_settings_file(project) {
        add(file, WatchedKind::File);
    }
    for file in crate::mcp::project_files(project) {
        add(file, WatchedKind::File);
    }
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        for folder in project::skill_folders(harness) {
            add(join(project, folder), WatchedKind::Folder);
        }
    }
    for (path, kind) in crate::plugins::watched_in_project(project) {
        add(path, kind);
    }
    for file in crate::bundles::watched_files(home, Some(project)) {
        add(file, WatchedKind::File);
    }
    // A folder that is a link (a committed link to `/`, or to the Project's
    // own top) is watched only for appearing or going: never walked. What it
    // leads to inside the Project is listed on its own.
    let fence = Fence::of(home, project);
    for (path, kind) in &mut paths {
        let linked = std::fs::symlink_metadata(&*path).is_ok_and(|m| m.is_symlink());
        if *kind == WatchedKind::Folder && (linked || fence.check(path).is_err()) {
            *kind = WatchedKind::File;
        }
    }
    shown(home, paths)
}

fn shown(home: &Path, paths: Vec<(PathBuf, WatchedKind)>) -> Vec<WatchedPath> {
    paths
        .into_iter()
        .map(|(path, kind)| WatchedPath {
            path: ShownPath {
                shown: shown_from_home(home, &path),
                path,
            },
            kind,
        })
        .collect()
}
