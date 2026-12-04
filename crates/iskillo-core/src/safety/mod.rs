//! The Safety Check: fetch one exact commit of a Source into an isolated
//! folder, take an inventory, scan it with the rules in `rules/safety/`,
//! combine related Findings, read the Source signals, and return a Safety
//! Report. Nothing fetched is ever run (ADR 0007).

mod bytes;
mod fetch;
mod files;
pub(crate) mod inventory;
pub(crate) mod link;
mod places;
mod prose;
mod reading;
mod report;
pub(crate) mod rules;
mod settings;
mod shown;
mod signals;
#[cfg(test)]
mod timing;
pub(crate) mod tree;

pub(crate) use places::not_checked;

pub use fetch::CheckedCopy;
pub use files::{FileContents, ReadFileError};
pub use report::{
    Capability, CheckedSource, Coverage, Finding, HookEntry, Inventory, Location, McpServerEntry,
    McpTransport, NotChecked, OwnerSignal, PluginEntry, Rating, Reason, RegistryListing,
    SafetyReport, Severity, SignalRow, SkillEntry, SourceSignals, Verdict,
};

use crate::clock::unix_seconds;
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
    #[error("there's no public GitHub repository {0}")]
    RepositoryNotFound(String),
    #[error("{repository} has no branch, tag or commit {reference}")]
    ReferenceNotFound {
        repository: String,
        reference: String,
    },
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
        // Before anything is read for the scan: what's installed has these.
        let hashes = crate::folders::tree_hashes(&fetched.root)
            .map_err(|e| CheckError::Io(e.to_string()))?;
        let mut tree = Tree::read(&fetched.root).map_err(|e| CheckError::Io(e.to_string()))?;
        tree.left_out = fetched.left_out.clone();
        let inventory = inventory::inventory(&tree);
        let license_file = license_file(&tree);
        let has_license = fetched.meta.license.is_some() || license_file.is_some();
        let rules = rules::RuleSet::builtin();
        let raws = rules::combine(rules, rules::scan(rules, &tree, &inventory, has_license));
        let findings = rules::findings(rules, raws);
        let coverage = reading::coverage(&tree);
        let nothing_runs = reading::nothing_runs(&tree, &inventory, &coverage);
        let can_do = reading::can_do(rules, &findings, &inventory, nothing_runs);
        let findings: Vec<Finding> = findings.into_iter().map(|(f, _)| f).collect();
        let signals = signals::read(
            self.environment.sources.as_ref(),
            &link,
            &fetched,
            !inventory.mcp_servers.is_empty(),
            license_file,
            unix_seconds(self.environment.clock.now()),
        );
        let mut report = SafetyReport {
            verdict: reading::verdict(&findings, &inventory, &coverage),
            can_do,
            findings,
            checked: reading::checked(&coverage),
            coverage,
            source: CheckedSource {
                link: format!("https://github.com/{}", fetched.meta.full_name),
                repository: fetched.meta.full_name.clone(),
                reference: fetched.reference.clone(),
                commit: fetched.commit.sha.clone(),
                subfolder: link.subfolder.clone(),
            },
            inventory,
            signals,
        };
        shown::report(&mut report);
        Ok(SafetyCheck {
            copy: CheckedCopy::new(fetched, hashes, report.clone()),
            report,
        })
    }
}

/// The name of the licence file at the top of the checked folder, if any.
fn license_file(tree: &Tree) -> Option<&str> {
    tree.files
        .iter()
        .find(|file| {
            let name = file.path.to_ascii_uppercase();
            !name.contains('/')
                && ["LICENSE", "LICENCE", "COPYING", "UNLICENSE"]
                    .iter()
                    .any(|stem| name.starts_with(stem))
        })
        .map(|file| file.path.as_str())
}
