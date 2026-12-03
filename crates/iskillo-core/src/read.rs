//! The one door for reading a file iskillo doesn't control: a Harness's
//! settings, a `SKILL.md`, a Project's files, a `.git` file. A Project is
//! whatever someone cloned, so any of these may be a link to a device, a
//! pipe, or a file far larger than any settings file.
//!
//! - Only regular files are read. A device or a pipe (even through a link)
//!   is never opened for reading in a way that could block: its kind is
//!   checked first, and on Unix it's opened without waiting and checked
//!   again on the open handle.
//! - Never more than a limit: [`SETTINGS`] for settings files and
//!   `SKILL.md`, more for Claude Code's own state file, which grows with use.
//! - A reason never quotes what's in the file (it may hold keys); see
//!   [`crate::parse`].
//!
//! A Project's files must stay in the Project ([`Fence`]): a link (or
//! junction) in a Project that leads outside it is neither read nor written
//! through, so a committed `opencode.json` that links to the user's own
//! settings can't turn a Project change into a change everywhere. The user's
//! own settings files may be links (dotfiles often are); those are followed.

use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// The most read of a settings file or a `SKILL.md`.
pub(crate) const SETTINGS: u64 = 1024 * 1024;
/// The most read of Claude Code's `~/.claude.json`, which keeps history.
pub(crate) const CLAUDE_STATE: u64 = 16 * 1024 * 1024;
/// The most read of one file a Plugin ships (a manifest, a marketplace).
pub(crate) const PLUGIN: u64 = 4 * 1024 * 1024;
/// The most read of a `.git` file and the small files git keeps beside it
/// (`commondir`, `HEAD`, a worktree's `gitdir`).
pub(crate) const POINTER: u64 = 64 * 1024;

/// How many links in a row are followed before giving up.
const MOST_LINKS: usize = 40;

/// Why a file wasn't read (or written through). Never quotes the file.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub(crate) enum Refused {
    #[error("it isn't a regular file")]
    NotAFile,
    #[error("it's larger than {}", size(*.0))]
    TooLarge(u64),
    #[error("it isn't UTF-8 text")]
    NotText,
    #[error("it's a link to a place outside the project")]
    LeadsOutside,
    #[error("{0}")]
    Io(String),
}

impl From<io::Error> for Refused {
    fn from(e: io::Error) -> Refused {
        Refused::Io(e.to_string())
    }
}

impl From<Refused> for io::Error {
    fn from(refused: Refused) -> io::Error {
        match refused {
            Refused::Io(reason) => io::Error::other(reason),
            other => io::Error::other(other.to_string()),
        }
    }
}

fn size(bytes: u64) -> String {
    if bytes >= 1024 * 1024 {
        format!("{} MB", bytes / (1024 * 1024))
    } else {
        format!("{} KB", bytes / 1024)
    }
}

/// The limit for a settings file at `path`: [`CLAUDE_STATE`] for Claude
/// Code's `.claude.json`, else [`SETTINGS`].
pub(crate) fn settings_limit(path: &Path) -> u64 {
    if path.file_name().is_some_and(|name| name == ".claude.json") {
        CLAUDE_STATE
    } else {
        SETTINGS
    }
}

/// Whether something is at `path` (a link counts as what it leads to), so a
/// device or a pipe in place of a settings file is read, and reported, rather
/// than passed over.
pub(crate) fn exists(path: &Path) -> bool {
    fs::metadata(path).is_ok()
}

/// Whether `e` says there's nothing there: not found, or a file where a
/// folder on the way should be (`README.md/SKILL.md`).
fn missing(e: &io::Error) -> bool {
    matches!(
        e.kind(),
        io::ErrorKind::NotFound | io::ErrorKind::NotADirectory
    )
}

/// A file's bytes, at most `most`: `Ok(None)` when it doesn't exist. A link
/// counts as the file it leads to.
pub(crate) fn bytes(path: &Path, most: u64) -> Result<Option<Vec<u8>>, Refused> {
    let about = match fs::metadata(path) {
        Ok(about) => about,
        Err(e) if missing(&e) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    if !about.is_file() {
        return Err(Refused::NotAFile);
    }
    if about.len() > most {
        return Err(Refused::TooLarge(most));
    }
    let file = match open(path) {
        Ok(file) => file,
        Err(e) if missing(&e) => return Ok(None),
        Err(e) => return Err(e.into()),
    };
    // It may have been swapped since it was looked at.
    if !file.metadata()?.is_file() {
        return Err(Refused::NotAFile);
    }
    let mut bytes = Vec::new();
    file.take(most + 1).read_to_end(&mut bytes)?;
    if bytes.len() as u64 > most {
        return Err(Refused::TooLarge(most));
    }
    Ok(Some(bytes))
}

/// A text file's contents, like [`bytes`].
pub(crate) fn text(path: &Path, most: u64) -> Result<Option<String>, Refused> {
    match bytes(path, most)? {
        Some(bytes) => String::from_utf8(bytes)
            .map(Some)
            .map_err(|_| Refused::NotText),
        None => Ok(None),
    }
}

/// A settings file's text (see [`settings_limit`]), as an [`io::Result`]:
/// `NotFound` when it doesn't exist.
pub(crate) fn settings(path: &Path) -> io::Result<String> {
    text(path, settings_limit(path))?.ok_or_else(|| io::ErrorKind::NotFound.into())
}

/// Opens `path` for reading without waiting on it: a pipe opened this way
/// doesn't block until someone writes to it.
fn open(path: &Path) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.read(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.custom_flags(libc::O_NONBLOCK | libc::O_NOCTTY);
    }
    options.open(path)
}

/// Where a write to `path` really lands, or a read of it really reads:
/// every link and junction on the way followed, `path` itself too (to where
/// it would be created, when the link leads nowhere yet). The end of the path
/// may not exist.
pub(crate) fn real_place(path: &Path) -> io::Result<PathBuf> {
    let mut at = path.to_path_buf();
    for _ in 0..MOST_LINKS {
        match fs::symlink_metadata(&at) {
            Ok(about) if about.file_type().is_symlink() => match dunce::canonicalize(&at) {
                Ok(real) => return Ok(real),
                Err(_) => {
                    let target = fs::read_link(&at)?;
                    at = match at.parent() {
                        Some(parent) => parent.join(target),
                        None => target,
                    };
                }
            },
            Ok(_) => return dunce::canonicalize(&at),
            Err(e) if missing(&e) => {
                let (Some(parent), Some(name)) = (at.parent(), at.file_name()) else {
                    return Err(io::Error::other("its folder can't be found"));
                };
                return Ok(real_place(parent)?.join(name));
            }
            Err(e) => return Err(e),
        }
    }
    Err(io::Error::other("it leads through too many links"))
}

/// Where a Project's files must stay.
///
/// The Project's folder, and the git repository it's in (for a worktree, its
/// main checkout, where Claude Code keeps the Just-me file), unless that
/// repository is the home folder or holds it. A file written as being in one
/// of these is a file of the Project: it's only read or written when it
/// really is in one of them, links and junctions followed. Any other file
/// (the user's own settings) isn't fenced.
#[derive(Debug, Clone)]
pub(crate) struct Fence {
    /// The folders as paths are written (as given, and canonical).
    written: Vec<PathBuf>,
    /// The same folders, canonical.
    real: Vec<PathBuf>,
}

impl Fence {
    /// The fence around the Project in `project`.
    pub(crate) fn of(home: &Path, project: &Path) -> Fence {
        let home = dunce::canonicalize(home).unwrap_or_else(|_| home.to_path_buf());
        let real_project = dunce::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
        let mut written = vec![project.to_path_buf(), real_project.clone()];
        let mut real = vec![real_project.clone()];
        if let Some(root) = crate::inventory::project::repository_root(&real_project)
            && !home.starts_with(&root)
        {
            let real_root = dunce::canonicalize(&root).unwrap_or_else(|_| root.clone());
            written.push(root);
            real.push(real_root);
        }
        Fence { written, real }
    }

    /// No fence: the user's own files.
    pub(crate) fn none() -> Fence {
        Fence {
            written: Vec::new(),
            real: Vec::new(),
        }
    }

    /// Whether `path` is written as a file of the Project.
    pub(crate) fn covers(&self, path: &Path) -> bool {
        self.written.iter().any(|folder| path.starts_with(folder))
    }

    /// Refuses `path` when it's a file of the Project that really is
    /// somewhere else (see [`Fence`]).
    pub(crate) fn check(&self, path: &Path) -> Result<(), Refused> {
        if !self.covers(path) {
            return Ok(());
        }
        let real = real_place(path)?;
        if self.real.iter().any(|folder| real.starts_with(folder)) {
            Ok(())
        } else {
            Err(Refused::LeadsOutside)
        }
    }

    /// A text file's contents like [`text`], once [`Fence::check`] allows it.
    /// A device or a pipe is reported as that, wherever it is.
    pub(crate) fn text(&self, path: &Path, most: u64) -> Result<Option<String>, Refused> {
        if fs::metadata(path).is_ok_and(|about| !about.is_file()) {
            return Err(Refused::NotAFile);
        }
        self.check(path)?;
        text(path, most)
    }

    /// A settings file's text like [`settings`], once [`Fence::check`]
    /// allows it.
    pub(crate) fn settings(&self, path: &Path) -> io::Result<String> {
        self.text(path, settings_limit(path))?
            .ok_or_else(|| io::ErrorKind::NotFound.into())
    }
}

/// The git folders of a working tree, as its `.git` names them.
pub(crate) struct GitDirs {
    /// Its own git folder (for a linked worktree, the one holding its index).
    pub(crate) git_dir: PathBuf,
    /// The repository's shared git folder (`commondir`).
    pub(crate) common_dir: PathBuf,
    /// Why they're trusted.
    pub(crate) kind: GitKind,
}

/// Why a working tree's git folders are trusted (see [`git_dirs`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum GitKind {
    /// They're inside the working tree.
    Inside,
    /// A linked worktree's: `<common>/worktrees/<name>` of the repository
    /// whose main checkout `common`'s folder is, pointing back to this one.
    LinkedWorktree,
    /// A submodule's, pointing back with `core.worktree`. Its own folder is
    /// its common folder: git writes no `commondir` for one, and any is
    /// ignored.
    Submodule,
}

/// The git folders of the working tree whose top is `folder`: `Ok(None)` when
/// it has no `.git`, or one that leads nowhere.
///
/// A `.git` file (`gitdir: …`) is someone else's word, so where it leads is
/// followed only when it's inside `folder` (with the folder its `commondir`
/// names), or when git itself made it for this working tree: a linked
/// worktree's folder in its repository (`<common>/worktrees/<name>`) whose
/// own `gitdir` file leads back to this `.git`, or a submodule's whose
/// `core.worktree` leads back to `folder`. Anything else is refused.
pub(crate) fn git_dirs(folder: &Path) -> Result<Option<GitDirs>, Refused> {
    let dot_git = folder.join(".git");
    let Ok(about) = fs::symlink_metadata(&dot_git) else {
        return Ok(None);
    };
    let top = dunce::canonicalize(folder)?;
    let inside = |path: &Path| path.starts_with(&top);
    let real_dot_git = real_place(&dot_git)?;
    if !inside(&real_dot_git) {
        return Err(Refused::LeadsOutside);
    }
    let canonical = |path: &Path| dunce::canonicalize(path).ok();
    let common_of = |git_dir: &Path| -> Result<Option<PathBuf>, Refused> {
        match text(&git_dir.join("commondir"), POINTER)? {
            Some(common) => Ok(canonical(&git_dir.join(common.trim()))),
            None => Ok(Some(git_dir.to_path_buf())),
        }
    };
    if about.is_dir() || (about.file_type().is_symlink() && real_dot_git.is_dir()) {
        let git_dir = real_dot_git;
        let Some(common_dir) = common_of(&git_dir)? else {
            return Ok(None);
        };
        if !inside(&common_dir) {
            return Err(Refused::LeadsOutside);
        }
        return Ok(Some(GitDirs {
            git_dir,
            common_dir,
            kind: GitKind::Inside,
        }));
    }
    let Some(text) = text(&dot_git, POINTER)? else {
        return Ok(None);
    };
    let Some(named) = text.lines().find_map(|line| line.strip_prefix("gitdir:")) else {
        return Ok(None);
    };
    let Some(git_dir) = canonical(&folder.join(named.trim())) else {
        return Ok(None);
    };
    let common_dir = common_of(&git_dir)?;
    let kind = match &common_dir {
        Some(common) if inside(&git_dir) && inside(common) => Some(GitKind::Inside),
        Some(common) if linked_worktree_of(&git_dir, common, &real_dot_git) => {
            Some(GitKind::LinkedWorktree)
        }
        _ if submodule_of(&git_dir, &top) => Some(GitKind::Submodule),
        _ => None,
    };
    let common_dir = match (kind, common_dir) {
        (None, _) => return Err(Refused::LeadsOutside),
        (Some(GitKind::Submodule), _) => git_dir.clone(),
        (Some(_), Some(common)) => common,
        (Some(_), None) => return Ok(None),
    };
    Ok(Some(GitDirs {
        git_dir,
        common_dir,
        kind: kind.expect("checked above"),
    }))
}

/// Whether `git_dir` is the folder git keeps for the linked worktree whose
/// `.git` file is `dot_git`: `<common>/worktrees/<name>`, with a `gitdir`
/// file naming that `.git` (absolute, or relative to `git_dir`).
fn linked_worktree_of(git_dir: &Path, common_dir: &Path, dot_git: &Path) -> bool {
    let worktrees = common_dir.join("worktrees");
    if git_dir.parent() != Some(worktrees.as_path()) {
        return false;
    }
    let Ok(Some(back)) = text(&git_dir.join("gitdir"), POINTER) else {
        return false;
    };
    dunce::canonicalize(git_dir.join(back.trim())).is_ok_and(|back| back == dot_git)
}

/// Whether `git_dir` is a submodule's git folder whose `core.worktree`
/// (relative to it) is `top`.
fn submodule_of(git_dir: &Path, top: &Path) -> bool {
    let Ok(Some(mut bytes)) = bytes(&git_dir.join("config"), SETTINGS) else {
        return false;
    };
    let Ok(config) = gix_config::File::from_bytes_owned(
        &mut bytes,
        gix_config::file::Metadata::from(gix_config::Source::Local),
        Default::default(),
    ) else {
        return false;
    };
    let Some(worktree) = config.string("core.worktree") else {
        return false;
    };
    let Ok(worktree) = std::str::from_utf8(worktree.as_ref()) else {
        return false;
    };
    dunce::canonicalize(git_dir.join(worktree)).is_ok_and(|real| real == top)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_over_the_limit_is_refused_by_name_only() {
        let folder = tempfile::tempdir().unwrap();
        let file = folder.path().join("settings.json");
        fs::write(&file, "x".repeat(2048)).unwrap();

        assert_eq!(text(&file, 1024), Err(Refused::TooLarge(1024)));
        assert_eq!(
            Refused::TooLarge(SETTINGS).to_string(),
            "it's larger than 1 MB"
        );
        assert_eq!(text(&file, 4096).unwrap().unwrap().len(), 2048);
    }

    #[test]
    fn a_missing_file_is_none_and_a_folder_isnt_a_file() {
        let folder = tempfile::tempdir().unwrap();

        assert_eq!(text(&folder.path().join("gone"), SETTINGS), Ok(None));
        assert_eq!(text(folder.path(), SETTINGS), Err(Refused::NotAFile));
    }

    #[test]
    fn where_a_missing_file_would_land_follows_its_folders() {
        let folder = tempfile::tempdir().unwrap();
        let real = dunce::canonicalize(folder.path()).unwrap();

        assert_eq!(
            real_place(&folder.path().join("a/b/c.json")).unwrap(),
            real.join("a").join("b").join("c.json")
        );
    }
}
