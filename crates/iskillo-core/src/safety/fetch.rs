//! Fetching one exact commit of a GitHub repository into an isolated folder.
//!
//! The link is resolved to a full commit SHA first, and the tarball is then
//! downloaded by that SHA, never by branch name, so what gets checked (and
//! later installed) can't move underneath us (ADR 0005). Extraction writes
//! plain files only: no links, nothing outside the folder, no set-id bits.
//! Nothing fetched is ever run (ADR 0007).

use super::link::GitHubLink;
use super::shown;
use super::{CheckError, SafetyReport};
use crate::{SourceClient, SourceError};
use flate2::read::GzDecoder;
use serde::Deserialize;
use std::collections::BTreeMap;
use std::fs;
use std::io::{self, Read};
use std::path::{Component, Path, PathBuf};
use tempfile::TempDir;

/// Refuse tarballs bigger than this once unpacked.
const MAX_UNPACKED_BYTES: u64 = 256 * 1024 * 1024;
/// Refuse tarballs with more entries than this.
const MAX_ENTRIES: usize = 50_000;

/// The local copy of the exact commit a Safety Check looked at. Install works
/// from this copy, so what gets installed is what was checked (ADR 0005).
/// The folder is deleted when this is dropped.
#[derive(Debug)]
pub struct CheckedCopy {
    _dir: TempDir,
    root: PathBuf,
    commit: String,
    /// The Safety Report about exactly these files, so Install knows what it
    /// installs (its Skills, its Source) and whether it has high-risk
    /// Findings.
    report: SafetyReport,
    /// The git tree hash of every folder in it, by path from its folder, from
    /// before it was scanned. Install copies a folder only while it still has
    /// this hash (ADR 0005).
    hashes: BTreeMap<String, String>,
}

impl CheckedCopy {
    /// The folder holding the checked files: the repository, or the folder
    /// inside it that the link pointed to.
    pub fn path(&self) -> &Path {
        &self.root
    }

    /// The full commit SHA these files come from.
    pub fn commit(&self) -> &str {
        &self.commit
    }

    /// The Safety Report about these files.
    pub fn report(&self) -> &SafetyReport {
        &self.report
    }

    /// The git tree hash the folder at `path` (from the copy's folder, `""`
    /// for itself) had when it was checked.
    pub(crate) fn hash_of(&self, path: &str) -> Option<&str> {
        self.hashes.get(path).map(String::as_str)
    }

    pub(crate) fn new(
        fetched: Fetched,
        hashes: BTreeMap<String, String>,
        report: SafetyReport,
    ) -> CheckedCopy {
        CheckedCopy {
            _dir: fetched.dir,
            root: fetched.root,
            commit: fetched.commit.sha,
            report,
            hashes,
        }
    }
}

/// Files in more folders than this, one in another, aren't copied.
const MAX_DEPTH: usize = 64;

/// What GitHub says about the repository itself.
#[derive(Debug, Clone, Deserialize)]
pub(crate) struct RepoMeta {
    pub name: String,
    pub full_name: String,
    pub owner: OwnerRef,
    pub default_branch: String,
    #[serde(default)]
    pub stargazers_count: Option<u64>,
    #[serde(default)]
    pub created_at: Option<String>,
    #[serde(default)]
    pub license: Option<LicenseRef>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct OwnerRef {
    pub login: String,
    #[serde(rename = "type", default)]
    pub kind: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LicenseRef {
    #[serde(default)]
    pub spdx_id: Option<String>,
    #[serde(default)]
    pub name: Option<String>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CommitMeta {
    pub sha: String,
    pub commit: CommitDetail,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct CommitDetail {
    pub committer: Option<Signature>,
}

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct Signature {
    pub date: Option<String>,
}

/// A repository fetched at one commit.
pub(crate) struct Fetched {
    /// Files in the download that were left out of the copy, by path from
    /// the checked folder.
    pub left_out: Vec<String>,
    pub meta: RepoMeta,
    pub reference: String,
    pub commit: CommitMeta,
    /// The temporary folder holding the fetched files.
    pub dir: TempDir,
    /// The folder the link pointed to inside `dir`.
    pub root: PathBuf,
}

pub(crate) fn fetch(sources: &dyn SourceClient, link: &GitHubLink) -> Result<Fetched, CheckError> {
    let api = format!("https://api.github.com/repos/{}/{}", link.owner, link.repo);
    let meta: RepoMeta = get_json(sources, &api).map_err(|e| match e {
        CheckError::Source(SourceError::NotFound { .. }) => {
            CheckError::RepositoryNotFound(format!("{}/{}", link.owner, link.repo))
        }
        other => other,
    })?;
    let reference = link
        .reference
        .clone()
        .unwrap_or_else(|| meta.default_branch.clone());
    let commit: CommitMeta =
        get_json(sources, &format!("{api}/commits/{reference}")).map_err(|e| match e {
            CheckError::Source(SourceError::NotFound { .. }) => CheckError::ReferenceNotFound {
                repository: meta.full_name.clone(),
                reference: reference.clone(),
            },
            other => other,
        })?;
    if !is_full_sha(&commit.sha) {
        return Err(CheckError::BadAnswer {
            url: format!("{api}/commits/{reference}"),
            reason: format!("{:?} isn't a commit SHA", commit.sha),
        });
    }
    if let Some(asked) = &link.reference
        && is_hex(asked)
        && !commit.sha.starts_with(&asked.to_lowercase())
    {
        return Err(CheckError::BadAnswer {
            url: format!("{api}/commits/{reference}"),
            reason: format!("asked for commit {asked}, got {}", commit.sha),
        });
    }

    let tarball_url = format!(
        "https://codeload.github.com/{}/{}/tar.gz/{}",
        link.owner, link.repo, commit.sha
    );
    let tarball = sources.get(&tarball_url)?;
    let dir = tempfile::Builder::new()
        .prefix("iskillo-check-")
        .tempdir()
        .map_err(|e| CheckError::Io(e.to_string()))?;
    let top = format!("{}-{}", meta.name, commit.sha);
    let mut left_out =
        unpack(&tarball, &top, dir.path()).map_err(|reason| CheckError::BadAnswer {
            url: tarball_url.clone(),
            reason,
        })?;

    let mut root = dir.path().to_path_buf();
    if let Some(subfolder) = &link.subfolder {
        left_out = left_out
            .iter()
            .filter_map(|path| path.strip_prefix(subfolder)?.strip_prefix('/'))
            .map(str::to_string)
            .collect();
        root = subfolder
            .split('/')
            .fold(root, |path, part| path.join(part));
        if !root.is_dir() {
            return Err(CheckError::FolderNotFound {
                folder: subfolder.clone(),
                commit: commit.sha.clone(),
            });
        }
    }
    Ok(Fetched {
        left_out,
        meta,
        reference,
        commit,
        dir,
        root,
    })
}

pub(crate) fn get_json<T: serde::de::DeserializeOwned>(
    sources: &dyn SourceClient,
    url: &str,
) -> Result<T, CheckError> {
    let body = sources.get(url)?;
    crate::parse::json_bytes(&body).map_err(|e| CheckError::BadAnswer {
        url: url.to_string(),
        reason: e.to_string(),
    })
}

fn is_hex(text: &str) -> bool {
    text.len() >= 7 && text.chars().all(|c| c.is_ascii_hexdigit())
}

fn is_full_sha(text: &str) -> bool {
    text.len() == 40 && is_hex(text)
}

/// Unpacks a GitHub tarball into `into`, dropping its single top folder,
/// which must be named `top` (`<repo>-<sha>`), so a tarball of some other
/// commit is refused. Returns what it left out.
fn unpack(tarball: &[u8], top: &str, into: &Path) -> Result<Vec<String>, String> {
    // Long names and the like are kept in memory, so they count towards the
    // limit too.
    let most = MAX_UNPACKED_BYTES + MAX_ENTRIES as u64 * 1024;
    let mut archive = tar::Archive::new(GzDecoder::new(tarball).take(most));
    let mut unpacked: u64 = 0;
    let mut left_out = Vec::new();
    let mut saw_top = false;
    let entries = archive.entries().map_err(describe)?;
    for (count, entry) in entries.enumerate() {
        if count >= MAX_ENTRIES {
            return Err(format!("more than {MAX_ENTRIES} files"));
        }
        let mut entry = entry.map_err(describe)?;
        let kind = entry.header().entry_type();
        if kind.is_pax_global_extensions() || kind.is_pax_local_extensions() {
            continue;
        }
        let path = entry.path().map_err(describe)?.into_owned();
        let shown = || shown::one_line(&path.to_string_lossy(), 200);
        let mut parts = path.components();
        let first = match parts.next() {
            Some(Component::Normal(first)) => first.to_string_lossy().into_owned(),
            _ => return Err(format!("unexpected path {}", shown())),
        };
        if !first.eq_ignore_ascii_case(top) {
            return Err(format!(
                "expected everything under {top}/, found {}",
                shown()
            ));
        }
        saw_top = true;
        let rest: PathBuf = parts.as_path().to_path_buf();
        if rest.as_os_str().is_empty() {
            continue;
        }
        if !rest.components().all(|c| matches!(c, Component::Normal(_))) {
            return Err(format!("unsafe path {}", shown()));
        }
        let plain_name = rest.components().count() <= MAX_DEPTH
            && rest.components().all(|c| is_plain_name(c.as_os_str()));
        let target = into.join(&rest);
        if !plain_name {
            if !kind.is_dir() {
                left_out.push(with_slashes(&rest));
            }
        } else if kind.is_dir() {
            fs::create_dir_all(&target).map_err(describe)?;
        } else if kind.is_file() {
            unpacked += entry.header().size().map_err(describe)?;
            if unpacked > MAX_UNPACKED_BYTES {
                return Err(format!("bigger than {MAX_UNPACKED_BYTES} bytes unpacked"));
            }
            if let Some(parent) = target.parent() {
                fs::create_dir_all(parent).map_err(describe)?;
            }
            let mode = entry.header().mode().unwrap_or(0o644);
            let mut contents = Vec::new();
            entry.read_to_end(&mut contents).map_err(describe)?;
            write_new(&target, &contents, mode).map_err(describe)?;
        } else {
            // Links, devices and anything else are left out: a link could
            // point anywhere on the user's machine.
            left_out.push(with_slashes(&rest));
        }
    }
    if !saw_top {
        return Err("the download is empty".to_string());
    }
    left_out.sort();
    Ok(left_out)
}

/// Whether a file or folder by this name is copied. A `.git` folder never
/// ships with a commit and would hold settings git acts on. A name with
/// characters that change how it's shown can't be told from another. On
/// Windows, some names write to somewhere other than they say (`a:b` is a
/// hidden part of `a`, and `a.` is `a`), where the check wouldn't see them.
fn is_plain_name(name: &std::ffi::OsStr) -> bool {
    let name = name.to_string_lossy();
    let odd_on_windows =
        name.contains([':', '<', '>', '"', '|', '?', '*']) || name.ends_with(['.', ' ']);
    let refused = name.eq_ignore_ascii_case(".git")
        || !shown::is_plain(&name)
        || (cfg!(windows) && odd_on_windows);
    !refused
}

fn with_slashes(path: &Path) -> String {
    let parts: Vec<String> = path
        .components()
        .map(|c| c.as_os_str().to_string_lossy().into_owned())
        .collect();
    parts.join("/")
}

fn write_new(path: &Path, contents: &[u8], mode: u32) -> io::Result<()> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        // Keep the executable bit so scripts still work once installed, but
        // never set-id or sticky bits.
        options.mode(if mode & 0o111 != 0 { 0o755 } else { 0o644 });
    }
    #[cfg(not(unix))]
    let _ = mode;
    io::Write::write_all(&mut options.open(path)?, contents)
}

fn describe(error: impl std::fmt::Display) -> String {
    error.to_string()
}
