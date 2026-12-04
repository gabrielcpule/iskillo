//! Keeping a Just-me file out of git, decided without running git.
//!
//! A Just-me setting (ADR 0006) lives in Claude Code's
//! `.claude/settings.local.json`. Claude Code keeps that file out of git by
//! itself, but a file iskillo creates isn't, so before a Just-me write iskillo
//! asks what git would do with it ([`Iskillo::just_me_in_git`]):
//!
//! - outside a git working tree, nothing;
//! - tracked: it's shared with everyone who clones the repo, so it can't hold
//!   a Just-me setting;
//! - ignored already by the repo's own files: nothing to do;
//! - otherwise: one exact line in the repo's own `info/exclude` (in the
//!   common git folder, which every worktree reads, and never committed)
//!   keeps it out. A tracked `.gitignore` is never changed. When a
//!   `.gitignore` brings the file back (`!settings.local.json`) it outranks
//!   that line, so the project means to share the file: it counts as shared.
//!
//! The repo is the one the bytes land in: links on the way are followed
//! first, and a `.git` git itself wouldn't accept is skipped, as git does. A
//! `.git` file that names a git folder somewhere else, which git didn't make
//! for this working tree, refuses the write (see [`crate::read::git_dirs`]),
//! and so does a `.git` that isn't a file iskillo can read.
//!
//! When in doubt iskillo errs towards keeping the file out. A spare line in
//! `info/exclude` is harmless; a leak isn't:
//!
//! - Only the repo's own `.gitignore` files and `info/exclude` count as
//!   ignoring it. Which global excludes file git uses depends on config from
//!   many places (system, included, per worktree), so none is relied on.
//! - A `.gitignore` that is a link doesn't count: git doesn't follow it.
//! - A pattern only counts if it matches whether or not git ignores case.
//! - Anything in the index by that name counts as tracked, in any case and at
//!   any merge stage, and so does a file in a folder a sparse index collapsed.
//! - An index that can't be read refuses the write.
//!
//! Patterns are matched with `gix-ignore`, the index is read with
//! `gix-index`. Nothing outside the repo is read.
//!
//! [`check`] asks again right before a plan is written, since the repo may
//! have changed since planning. Undo asks too before it puts a Just-me value
//! back ([`Iskillo::keep_undo_out_of_git`]), and takes the line out again
//! only once nothing Just me depends on it (see [`crate::writes`]).

use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::shown_from_home;
use crate::plan::{FileWrite, Plan, Sharing};
use crate::read;
use crate::{Iskillo, ShownPath, WriteError};
use gix_ignore::glob::pattern::Case;
use gix_ignore::search::Ignore;
use std::path::{Path, PathBuf};

/// The largest index iskillo reads (a very large repo's is tens of MB).
const INDEX_MOST: u64 = 512 * 1024 * 1024;

/// The end of every path to a Just-me file a repo could hold.
const JUST_ME_FILE: &str = ".claude/settings.local.json";

/// What a Just-me write to a file needs first (see
/// [`Iskillo::just_me_in_git`]).
// Made once per plan and taken apart at once, so its size doesn't matter.
#[allow(clippy::large_enum_variant)]
pub(crate) enum KeepOut {
    /// Nothing: it's not in a git repo, or the repo ignores it already.
    Nothing,
    /// One line added to the repo's `info/exclude`: `file`, read as `before`,
    /// with `doc` holding its text after `edit`. Written in the same plan as
    /// the Just-me file, and kept out of the plan's steps.
    Exclude {
        file: ShownPath,
        before: Option<String>,
        doc: Box<ConfigDoc>,
        edit: KeyEdit,
    },
    /// It's shared with the team, so it can't be Just me.
    SharedThroughGit,
}

impl Iskillo {
    /// Before a Just-me write to `file` (Claude Code's
    /// `settings.local.json`): what keeps it out of git (see the module
    /// docs). Fails, with the file and why, only when something it has to
    /// read can't be read.
    pub(crate) fn just_me_in_git(&self, file: &Path) -> Result<KeepOut, (ShownPath, String)> {
        let shown = |path: PathBuf| ShownPath {
            shown: shown_from_home(self.home(), &path),
            path,
        };
        let found = status(file).map_err(|(path, reason)| (shown(path), reason))?;
        match found {
            GitStatus::NotInRepo | GitStatus::Ignored => Ok(KeepOut::Nothing),
            GitStatus::SharedThroughGit => Ok(KeepOut::SharedThroughGit),
            GitStatus::NotIgnored { exclude, line } => {
                let file = shown(exclude);
                let unreadable = |reason: String| (file.clone(), reason);
                let before = self
                    .read_planned(&file.path)
                    .map_err(|e| unreadable(e.to_string()))?;
                // Another part of the change being planned (an earlier Skill of
                // a bulk change) already adds the line.
                if self.is_planned(&file.path)
                    && before
                        .as_deref()
                        .is_some_and(|text| text.lines().any(|l| l.trim_end_matches('\r') == line))
                {
                    return Ok(KeepOut::Nothing);
                }
                let doc = ConfigDoc::parse(Format::Lines, before.as_deref()).map_err(unreadable)?;
                let edit = doc.add_line(&line).map_err(unreadable)?;
                Ok(KeepOut::Exclude {
                    file,
                    before,
                    doc: Box::new(doc),
                    edit,
                })
            }
        }
    }

    /// For an Undo plan that puts a Just-me value back: adds the line that
    /// keeps it out of git when git would offer the file by now. Refused when
    /// the file is shared through git by now.
    pub(crate) fn keep_undo_out_of_git(&self, plan: &mut Plan) -> Result<(), WriteError> {
        let mut lines = Vec::new();
        for write in just_me_writes(plan) {
            let keep_out = self
                .just_me_in_git(&write.file.path)
                .map_err(|(file, reason)| WriteError::Io {
                    file: file.shown,
                    reason,
                })?;
            match keep_out {
                KeepOut::Nothing => {}
                KeepOut::SharedThroughGit => {
                    return Err(WriteError::SharedThroughGit {
                        file: write.file.shown.clone(),
                    });
                }
                KeepOut::Exclude {
                    file,
                    before,
                    doc,
                    edit,
                } => lines.push(FileWrite {
                    file,
                    format: Format::Lines,
                    before,
                    after: Some(doc.text()),
                    edits: vec![edit],
                }),
            }
        }
        for line in lines {
            plan.files.retain(|write| write.file != line.file);
            plan.files.insert(0, line);
        }
        Ok(())
    }
}

/// Checks, right before `plan` is written, that git still won't share the
/// Just-me values it writes: no file it writes them to is tracked, and each
/// is ignored, by now or by the line the plan adds.
pub(crate) fn check(plan: &Plan) -> Result<(), WriteError> {
    for write in just_me_writes(plan) {
        let found = status(&write.file.path).map_err(|(path, reason)| WriteError::Io {
            file: path.display().to_string(),
            reason,
        })?;
        match found {
            GitStatus::NotInRepo | GitStatus::Ignored => {}
            GitStatus::SharedThroughGit => {
                return Err(WriteError::SharedThroughGit {
                    file: write.file.shown.clone(),
                });
            }
            GitStatus::NotIgnored { exclude, line } => {
                let added = plan.files.iter().any(|other| {
                    other.file.path == exclude
                        && other
                            .after
                            .as_deref()
                            .is_some_and(|text| text.lines().any(|l| l == line))
                });
                if !added {
                    return Err(WriteError::ChangedSincePlanned {
                        file: write.file.shown.clone(),
                    });
                }
            }
        }
    }
    Ok(())
}

/// Whether `write` puts a value in its file, rather than only taking some out.
pub(crate) fn puts_value(write: &FileWrite) -> bool {
    write.after.is_some() && write.edits.iter().any(|edit| edit.after.is_some())
}

/// The writes of `plan` that have to stay out of git: those that put a value
/// in a Project's Just-me file. Taking one out ("Use Everywhere setting", a
/// Shared via git change clearing the Just-me value, Undo) leaks nothing, so
/// it's fine in a shared file too; a Just-me change that takes one out is
/// only refused when planned.
fn just_me_writes(plan: &Plan) -> Vec<&FileWrite> {
    plan.files
        .iter()
        .filter(|write| write.file.path.ends_with(JUST_ME_FILE) && puts_value(write))
        .filter(|write| {
            plan.steps
                .iter()
                .any(|step| step.sharing == Some(Sharing::JustMe) && step.file == write.file)
        })
        .collect()
}

/// What git would do with a file (see the module docs).
enum GitStatus {
    NotInRepo,
    /// Tracked, or brought back by a `.gitignore` no `info/exclude` line
    /// can overrule.
    SharedThroughGit,
    Ignored,
    /// Adding `line` to `exclude` (the repo's `info/exclude`) makes git
    /// ignore it.
    NotIgnored {
        exclude: PathBuf,
        line: String,
    },
}

/// What git would do with `file` (which may not exist yet). Fails, with the
/// file and why, when the repo's index is there but can't be read.
fn status(file: &Path) -> Result<GitStatus, (PathBuf, String)> {
    let Some(file) = landing(file) else {
        return Ok(GitStatus::NotInRepo);
    };
    let Some(repo) = Repo::containing(&file)? else {
        return Ok(GitStatus::NotInRepo);
    };
    repo.no_links_in_own_files()?;
    let Ok(relative) = file.strip_prefix(&repo.workdir) else {
        return Ok(GitStatus::NotInRepo);
    };
    let mut parts = Vec::new();
    for part in relative.components() {
        match part.as_os_str().to_str() {
            Some(part) => parts.push(part),
            None => return Err((file.clone(), "its path isn't UTF-8 text".to_owned())),
        }
    }
    if parts.first() == Some(&".git") {
        return Ok(GitStatus::NotInRepo);
    }
    let relative = parts.join("/");
    if repo.tracks(&relative)? {
        return Ok(GitStatus::SharedThroughGit);
    }
    if repo.ignores(&relative, "") {
        return Ok(GitStatus::Ignored);
    }
    let line = exclude_line(&relative);
    if !repo.ignores(&relative, &line) {
        return Ok(GitStatus::SharedThroughGit);
    }
    Ok(GitStatus::NotIgnored {
        exclude: repo.exclude_file(),
        line,
    })
}

/// The `info/exclude` of the repo a write to `file` lands in.
pub(crate) fn exclude_file_for(file: &Path) -> Option<PathBuf> {
    Repo::containing(&landing(file)?)
        .ok()
        .flatten()
        .map(|repo| repo.exclude_file())
}

/// Where a write to `path` really lands: links on the way, and `path` itself
/// when it's a link, are followed. The end of the path may not exist yet.
fn landing(path: &Path) -> Option<PathBuf> {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if let Some(mut real) = canonical(at) {
            real.extend(rest.iter().rev());
            return Some(real);
        }
        rest.push(at.file_name()?);
        at = at.parent()?;
    }
}

/// A git working tree.
struct Repo {
    /// The folder with the `.git` in it.
    workdir: PathBuf,
    /// Its git folder: `.git`, or for a linked worktree the folder its `.git`
    /// file names (which holds its own index).
    git_dir: PathBuf,
    /// The repo's shared git folder (`commondir`): config and `info/exclude`.
    common_dir: PathBuf,
}

impl Repo {
    /// The working tree `file` is in: the nearest folder above it with a
    /// `.git` git accepts. A `.git` it doesn't (an empty folder, a file that
    /// leads nowhere) doesn't hide the repo around it. A `.git` that can't be
    /// read, or names another repo's git folder, is refused with the reason.
    fn containing(file: &Path) -> Result<Option<Repo>, (PathBuf, String)> {
        for folder in file.ancestors().skip(1) {
            match Repo::at(folder) {
                Ok(Some(repo)) => return Ok(Some(repo)),
                Ok(None) => {}
                Err(reason) => return Err((folder.join(".git"), reason)),
            }
        }
        Ok(None)
    }

    /// The working tree whose top is `folder`.
    fn at(folder: &Path) -> Result<Option<Repo>, String> {
        let Some(dirs) = read::git_dirs(folder).map_err(|refused| refused.to_string())? else {
            return Ok(None);
        };
        let (git_dir, common_dir) = (dirs.git_dir, dirs.common_dir);
        // What git itself asks of a git folder (gitrepository-layout(5)).
        let accepted = has_head(&git_dir)
            && common_dir.join("objects").is_dir()
            && common_dir.join("refs").is_dir();
        Ok(accepted.then(|| Repo {
            workdir: folder.to_path_buf(),
            git_dir,
            common_dir,
        }))
    }

    /// Refuses a repo whose own files iskillo reads or writes (its exclude
    /// list and the `info` folder it's in, its config, its index) are links:
    /// a git folder may be someone else's, and a link in it may lead to any
    /// file of the user's.
    ///
    /// Each must also really be in the git folder it belongs to.
    fn no_links_in_own_files(&self) -> Result<(), (PathBuf, String)> {
        let info = self.common_dir.join("info");
        for (file, folder) in [
            (info.join("exclude"), &self.common_dir),
            (info, &self.common_dir),
            (self.common_dir.join("config"), &self.common_dir),
            (self.git_dir.join("index"), &self.git_dir),
        ] {
            let linked = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_symlink());
            let inside = read::real_place(&file).is_ok_and(|real| real.starts_with(folder));
            if linked || !inside {
                return Err((file, read::Refused::LeadsOutside.to_string()));
            }
        }
        Ok(())
    }

    /// The repo's own exclude list, shared by its worktrees.
    fn exclude_file(&self) -> PathBuf {
        self.common_dir.join("info").join("exclude")
    }

    /// Whether the working tree's index has `relative`.
    fn tracks(&self, relative: &str) -> Result<bool, (PathBuf, String)> {
        let index = self.git_dir.join("index");
        if !index.exists() {
            return Ok(false);
        }
        match std::fs::metadata(&index) {
            Ok(about) if !about.is_file() => {
                return Err((index, read::Refused::NotAFile.to_string()));
            }
            Ok(about) if about.len() > INDEX_MOST => {
                return Err((index, read::Refused::TooLarge(INDEX_MOST).to_string()));
            }
            Ok(_) => {}
            Err(e) => return Err((index, e.to_string())),
        }
        let hash = self.object_hash()?;
        let index = gix_index::File::at(&index, hash, true, Default::default())
            .map_err(|e| (index.clone(), e.to_string()))?;
        let relative = relative.as_bytes();
        Ok(index.entries().iter().any(|entry| {
            let path: &[u8] = entry.path(&index);
            if entry.mode.is_sparse() {
                // A folder collapsed into one entry ("folder/"): the files
                // in it aren't listed.
                let folder = path.strip_suffix(b"/").unwrap_or(path);
                return relative.len() > folder.len()
                    && relative[folder.len()] == b'/'
                    && relative[..folder.len()].eq_ignore_ascii_case(folder);
            }
            path.eq_ignore_ascii_case(relative)
        }))
    }

    /// The hash the repo's index is written with.
    fn object_hash(&self) -> Result<gix_hash::Kind, (PathBuf, String)> {
        let file = self.common_dir.join("config");
        let mut bytes = match read::bytes(&file, read::SETTINGS) {
            Ok(bytes) => bytes.unwrap_or_default(),
            Err(refused) => return Err((file, refused.to_string())),
        };
        let config = gix_config::File::from_bytes_owned(
            &mut bytes,
            gix_config::file::Metadata::from(gix_config::Source::Local),
            Default::default(),
        )
        .map_err(|e| (file, e.to_string()))?;
        let sha256 = config
            .string("extensions.objectFormat")
            .is_some_and(|format| format.eq_ignore_ascii_case(b"sha256"));
        Ok(if sha256 {
            gix_hash::Kind::Sha256
        } else {
            gix_hash::Kind::Sha1
        })
    }

    /// Whether the repo's own files make git ignore `relative`, or a folder
    /// it's in, were `extra` another line of `info/exclude`.
    fn ignores(&self, relative: &str, extra: &str) -> bool {
        let mut search = gix_ignore::Search::default();
        // Least important first: a match in a later list wins.
        let mut add = |bytes: &[u8], file: &Path, root: Option<&Path>| {
            let _ = search.add_patterns_buffer(bytes, file, root, Ignore::default());
        };
        let exclude = self.exclude_file();
        if let Ok(Some(bytes)) = read::bytes(&exclude, read::SETTINGS) {
            add(&bytes, &exclude, None);
        }
        add(extra.as_bytes(), &exclude, None);
        let parts: Vec<&str> = relative.split('/').collect();
        let mut folder = self.workdir.clone();
        for part in &parts {
            let file = folder.join(".gitignore");
            // Git doesn't follow a link here.
            let is_file = std::fs::symlink_metadata(&file).is_ok_and(|m| m.is_file());
            if is_file && let Ok(Some(bytes)) = read::bytes(&file, read::SETTINGS) {
                add(&bytes, &file, Some(&self.workdir));
            }
            folder.push(part);
        }

        // Git doesn't look inside an ignored folder, so a file there is
        // ignored whatever comes later.
        let ignored = |case: Case| {
            (1..=parts.len()).any(|n| {
                let path = parts[..n].join("/");
                let is_dir = n < parts.len();
                search
                    .pattern_matching_relative_path(path.as_str().into(), Some(is_dir), case)
                    .is_some_and(|found| !found.pattern.is_negative())
            })
        };
        ignored(Case::Sensitive) && ignored(Case::Fold)
    }
}

/// Whether `git_dir` has a `HEAD` git accepts: a reference, or a commit.
fn has_head(git_dir: &Path) -> bool {
    let head = git_dir.join("HEAD");
    if let Ok(target) = std::fs::read_link(&head) {
        return target.starts_with("refs");
    }
    let Ok(Some(text)) = read::text(&head, read::POINTER) else {
        return false;
    };
    match text.strip_prefix("ref:") {
        Some(reference) => reference.trim_start().starts_with("refs/"),
        None => {
            let id = text.trim_end();
            id.len() >= 40 && id.bytes().all(|b| b.is_ascii_hexdigit())
        }
    }
}

/// The `info/exclude` line that matches exactly `relative` from the top of
/// the working tree: anchored with `/`, with glob characters escaped.
fn exclude_line(relative: &str) -> String {
    let mut line = String::from("/");
    for c in relative.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            line.push('\\');
        }
        line.push(c);
    }
    // Git drops trailing spaces unless they're escaped.
    let trailing = line.len() - line.trim_end_matches(' ').len();
    if trailing > 0 {
        line.truncate(line.len() - trailing);
        line.push_str(&"\\ ".repeat(trailing));
    }
    line
}

fn canonical(path: &Path) -> Option<PathBuf> {
    dunce::canonicalize(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exclude_line_matches_only_that_path() {
        assert_eq!(
            exclude_line(".claude/settings.local.json"),
            "/.claude/settings.local.json"
        );
        assert_eq!(exclude_line("a [b]/*?.json"), "/a \\[b]/\\*\\?.json");
        assert_eq!(exclude_line("odd /x "), "/odd /x\\ ");
    }
}
