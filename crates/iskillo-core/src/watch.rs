//! What a front end watches to notice outside edits (story 70): every file
//! and Skills folder the inventory reads, for every Harness, plus the
//! Library's lock file. Another installer (`npx skills`, Orchestra) or a
//! person may change any of them while iskillo is open; when one changes, the
//! front end reads the inventory again.
//!
//! Paths for Harnesses that aren't set up yet are listed too: their files may
//! appear later. The home folder itself is never listed.

use crate::detect::{description, join, shown_from_home};
use crate::inventory::claude_code;
use crate::{Harness, ShownPath, library, opencode};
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
pub(crate) fn watched_paths(home: &Path, xdg_state_home: Option<&Path>) -> Vec<WatchedPath> {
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
                join(home, description.skill_switches),
                join(home, claude_code::INSTALLED_PLUGINS),
            ],
            Harness::Codex => vec![join(home, description.skill_switches)],
            Harness::OpenCode => opencode::every_settings_file(home),
        };
        for file in files {
            add(file, WatchedKind::File);
        }
        for folder in description.skill_folders {
            add(join(home, folder), WatchedKind::Folder);
        }
    }
    add(library::lock_path(home, xdg_state_home), WatchedKind::File);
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
