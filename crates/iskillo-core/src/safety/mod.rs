//! The Safety Check: fetch one exact commit of a Source into an isolated
//! folder, take an inventory, scan it with the rules in `rules/safety/`,
//! combine related Findings, read the Source signals, and return a Safety
//! Report. Nothing fetched is ever run (ADR 0007).

mod fetch;
mod inventory;
mod link;
mod report;
mod tree;

pub use fetch::CheckedCopy;
pub use report::{
    CheckedSource, HookEntry, Inventory, McpServerEntry, McpTransport, PluginEntry, SafetyReport,
    SkillEntry,
};

use crate::{Iskillo, SourceError};
use link::GitHubLink;
use tree::Tree;

/// A finished Safety Check: the report, and the checked copy that Install
/// works from.
#[derive(Debug)]
pub struct SafetyCheck {
    pub report: SafetyReport,
    pub copy: CheckedCopy,
}

/// Why a Safety Check couldn't run.
#[derive(Debug, thiserror::Error)]
pub enum CheckError {
    #[error("{0} isn't a link to a GitHub repository")]
    NotAGitHubLink(String),
    #[error(transparent)]
    Source(#[from] SourceError),
    #[error("unexpected answer from {url}: {reason}")]
    BadAnswer { url: String, reason: String },
    #[error("there's no folder {folder} in commit {commit}")]
    FolderNotFound { folder: String, commit: String },
    #[error("couldn't use the temporary folder: {0}")]
    Io(String),
}

impl Iskillo {
    /// Runs a Safety Check on the GitHub repository at `link`: resolves it to
    /// one commit SHA, fetches that commit into an isolated temporary folder
    /// and reports on it. Nothing fetched is run.
    pub fn check_source(&self, link: &str) -> Result<SafetyCheck, CheckError> {
        let link = GitHubLink::parse(link)?;
        let fetched = fetch::fetch(self.environment.sources.as_ref(), &link)?;
        let tree = Tree::read(fetched.copy.path()).map_err(|e| CheckError::Io(e.to_string()))?;
        let report = SafetyReport {
            source: CheckedSource {
                link: format!("https://github.com/{}", fetched.meta.full_name),
                repository: fetched.meta.full_name.clone(),
                reference: fetched.reference.clone(),
                commit: fetched.commit.sha.clone(),
                subfolder: link.subfolder.clone(),
            },
            inventory: inventory::inventory(&tree),
        };
        Ok(SafetyCheck {
            report,
            copy: fetched.copy,
        })
    }
}
