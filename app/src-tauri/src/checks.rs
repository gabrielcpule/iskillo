//! The Safety Checks the app has run, each kept under an id with its checked
//! copy, so later steps (Install, Explain this) work from exactly the files
//! that were checked (ADR 0005). Only the most recent few are kept; dropping
//! one deletes its folder.

use iskillo_core::safety::{FileContents, ReadFileError};
use iskillo_core::{CheckError, CheckedCopy, Iskillo, SafetyReport, SourceError};
use serde::Serialize;
use std::collections::VecDeque;
use std::sync::{Arc, Mutex};

/// How many checks (and their copies) are kept at once.
pub const KEPT_CHECKS: usize = 8;

/// What the `check_source` command returns.
#[derive(Debug, Serialize)]
pub struct CheckResult {
    /// Names this check's copy in later commands.
    pub id: String,
    pub report: SafetyReport,
    /// Every file in the checked copy, for "View all files".
    pub files: Vec<String>,
}

/// Why a check couldn't run, as kinds the UI words itself.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum CheckFailure {
    #[serde(rename = "not-a-github-link")]
    NotAGitHubLink {
        link: String,
    },
    RepositoryNotFound {
        repository: String,
    },
    ReferenceNotFound {
        repository: String,
        reference: String,
    },
    FolderNotFound {
        folder: String,
    },
    Network {
        message: String,
    },
    /// Anything else, such as an unexpected answer from GitHub.
    Other {
        message: String,
    },
}

impl From<CheckError> for CheckFailure {
    fn from(error: CheckError) -> Self {
        match error {
            CheckError::NotAGitHubLink(link) => CheckFailure::NotAGitHubLink { link },
            CheckError::RepositoryNotFound(repository) => {
                CheckFailure::RepositoryNotFound { repository }
            }
            CheckError::ReferenceNotFound {
                repository,
                reference,
            } => CheckFailure::ReferenceNotFound {
                repository,
                reference,
            },
            CheckError::FolderNotFound { folder, .. } => CheckFailure::FolderNotFound { folder },
            error @ CheckError::Source(SourceError::Unreachable { .. }) => CheckFailure::Network {
                message: error.to_string(),
            },
            other => CheckFailure::Other {
                message: other.to_string(),
            },
        }
    }
}

/// Why `read_checked_file` couldn't read a file.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ReadFailure {
    /// The check isn't kept any more (or never was).
    UnknownCheck,
    /// The path could point outside the checked copy, so it isn't followed.
    OutsideCopy,
    NotFound,
    Other {
        message: String,
    },
}

impl From<ReadFileError> for ReadFailure {
    fn from(error: ReadFileError) -> Self {
        match error {
            ReadFileError::OutsideCopy(_) => ReadFailure::OutsideCopy,
            ReadFileError::NotFound(_) => ReadFailure::NotFound,
            other => ReadFailure::Other {
                message: other.to_string(),
            },
        }
    }
}

/// The checks the app holds on to, newest last.
#[derive(Default)]
pub struct Checks {
    kept: Mutex<Kept>,
}

#[derive(Default)]
struct Kept {
    next: u64,
    copies: VecDeque<(String, Arc<CheckedCopy>)>,
}

impl Checks {
    /// Runs a Safety Check on `link` and keeps its copy. Blocks while it
    /// fetches; call it off the UI thread.
    pub fn run(&self, iskillo: &Iskillo, link: &str) -> Result<CheckResult, CheckFailure> {
        let check = iskillo.check_source(link)?;
        let files = check.copy.files().map_err(|e| CheckFailure::Other {
            message: e.to_string(),
        })?;
        let mut kept = self.lock();
        kept.next += 1;
        let id = format!("check-{}", kept.next);
        kept.copies.push_back((id.clone(), Arc::new(check.copy)));
        while kept.copies.len() > KEPT_CHECKS {
            kept.copies.pop_front();
        }
        Ok(CheckResult {
            id,
            report: check.report,
            files,
        })
    }

    /// Reads one file from the copy of check `id`, read-only.
    pub fn read_file(&self, id: &str, path: &str) -> Result<FileContents, ReadFailure> {
        self.with_copy(id, |copy| copy.read_file(path))
            .ok_or(ReadFailure::UnknownCheck)?
            .map_err(ReadFailure::from)
    }

    /// Runs `f` on the copy of check `id`, if it's still kept. The list isn't
    /// held while `f` runs.
    pub fn with_copy<R>(&self, id: &str, f: impl FnOnce(&CheckedCopy) -> R) -> Option<R> {
        self.copy(id).map(|copy| f(&copy))
    }

    /// The copy of check `id`, if it's still kept, held apart from the list,
    /// for long work (Explain this) that mustn't block other commands. Its
    /// folder lives until the last holder lets go, even if the check is
    /// dropped from the list meanwhile.
    pub fn copy(&self, id: &str) -> Option<Arc<CheckedCopy>> {
        let kept = self.lock();
        kept.copies
            .iter()
            .find(|(kept_id, _)| kept_id == id)
            .map(|(_, copy)| Arc::clone(copy))
    }

    fn lock(&self) -> std::sync::MutexGuard<'_, Kept> {
        // A panic while holding the lock leaves the list itself intact.
        self.kept.lock().unwrap_or_else(|e| e.into_inner())
    }
}
