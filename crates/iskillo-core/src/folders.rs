//! Folders and links: the parts of a change that aren't settings files.
//!
//! Install copies a Skill's folder from the checked copy into the Library and
//! Links it into Harnesses that don't read the Library; its Undo removes
//! both. Only plain files and folders are copied: nothing is run, and links
//! inside a copy are never followed (ADR 0007).
//!
//! A folder is identified by its git tree hash, the SHA-1 git (and GitHub's
//! Trees API) gives the folder: the same hash `npx skills` records as
//! `skillFolderHash` in its lock (ADR 0001). The copy is checked against it
//! before and after copying, and Undo removes a folder only while it still
//! has it and holds nothing else (a link or an empty folder isn't hashed).
//!
//! Uninstall moves a Library Skill's folder aside, whole, into iskillo's data
//! folder (`backups/<entry id>/folders/<n>-<name>`, see
//! [`FolderWrite::MoveAside`]) instead of deleting it, and removes the links
//! to it; its Undo moves the folder back (a rename, so every byte, mode and
//! link inside it is as it was) and makes each link again with the target it
//! had, relative or not. The move is checked by the folder's tree hash before
//! and after, and refused rather than copied when the data folder is on
//! another file system.

use crate::detect::ShownPath;
use crate::plan::FolderWrite;
use crate::writes::WriteError;
use std::collections::BTreeMap;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// The git tree hash of `folder`: what `git write-tree` would give for it,
/// with plain files only. Empty folders don't count, as in git. A file is
/// executable (mode 100755) when any execute bit is set; on Windows, which
/// has none, every file is 100644.
pub(crate) fn tree_hash(folder: &Path) -> io::Result<String> {
    tree_object(folder, "", &mut |_, _| {})?
        .map(|sha| hex(&sha))
        .ok_or_else(|| io::Error::other("the folder has no files"))
}

/// The git tree hash of `folder` and of every folder inside it, by path from
/// `folder` with `/` separators (`""` for `folder` itself).
pub(crate) fn tree_hashes(folder: &Path) -> io::Result<BTreeMap<String, String>> {
    let mut hashes = BTreeMap::new();
    tree_object(folder, "", &mut |path, sha| {
        hashes.insert(path.to_owned(), hex(sha));
    })?;
    Ok(hashes)
}

/// One entry of a git tree object.
struct TreeEntry {
    /// The name as git sorts it: a folder's with `/` after it.
    key: Vec<u8>,
    mode: &'static str,
    name: Vec<u8>,
    sha: [u8; 20],
}

/// The tree object's SHA-1 for `folder`, or `None` when it holds no files.
/// `found` hears of it and of every folder inside it, by path.
fn tree_object(
    folder: &Path,
    path: &str,
    found: &mut dyn FnMut(&str, &[u8; 20]),
) -> io::Result<Option<[u8; 20]>> {
    let mut entries: Vec<TreeEntry> = Vec::new();
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let name = entry
            .file_name()
            .to_string_lossy()
            .into_owned()
            .into_bytes();
        if kind.is_dir() {
            let inner = match path {
                "" => String::from_utf8_lossy(&name).into_owned(),
                _ => format!("{path}/{}", String::from_utf8_lossy(&name)),
            };
            if let Some(sha) = tree_object(&entry.path(), &inner, found)? {
                let mut key = name.clone();
                key.push(b'/');
                entries.push(TreeEntry {
                    key,
                    mode: "40000",
                    name,
                    sha,
                });
            }
        } else if kind.is_file() {
            let bytes = fs::read(entry.path())?;
            let mode = if is_executable(&entry.metadata()?) {
                "100755"
            } else {
                "100644"
            };
            entries.push(TreeEntry {
                key: name.clone(),
                mode,
                name,
                sha: object_sha("blob", &bytes),
            });
        }
        // Links and anything else aren't part of a checked copy.
    }
    if entries.is_empty() {
        return Ok(None);
    }
    entries.sort_by(|a, b| a.key.cmp(&b.key));
    let mut body = Vec::new();
    for TreeEntry {
        mode, name, sha, ..
    } in &entries
    {
        body.extend_from_slice(mode.as_bytes());
        body.push(b' ');
        body.extend_from_slice(name);
        body.push(0);
        body.extend_from_slice(sha);
    }
    let sha = object_sha("tree", &body);
    found(path, &sha);
    Ok(Some(sha))
}

/// Whether everything in `folder` is part of its tree hash: plain files, and
/// folders that hold some. A link, or an empty folder, isn't: git doesn't
/// record an empty folder, and a checked copy has no links. Removing a
/// folder by its hash would take those with it unseen.
fn is_all_hashed(folder: &Path) -> io::Result<bool> {
    let mut empty = true;
    for entry in fs::read_dir(folder)? {
        let entry = entry?;
        empty = false;
        let path = entry.path();
        // Junctions aren't symlinks to the file type on Windows.
        let plain = if is_link(&path) {
            false
        } else if entry.file_type()?.is_dir() {
            is_all_hashed(&path)?
        } else {
            entry.file_type()?.is_file()
        };
        if !plain {
            return Ok(false);
        }
    }
    Ok(!empty)
}

/// Whether `folder` is still exactly what was added with git tree hash
/// `hash`.
fn is_unchanged(folder: &Path, hash: &str) -> bool {
    !is_link(folder)
        && folder.is_dir()
        && tree_hash(folder).is_ok_and(|now| now == hash)
        && is_all_hashed(folder).unwrap_or(false)
}

/// The `SKILL.md` files inside `folder` other than its own, by path from it.
/// Any case, as some file systems ignore it.
pub(crate) fn nested_skills(folder: &Path) -> io::Result<Vec<String>> {
    fn walk(folder: &Path, path: &str, out: &mut Vec<String>) -> io::Result<()> {
        for entry in fs::read_dir(folder)? {
            let entry = entry?;
            let name = entry.file_name().to_string_lossy().into_owned();
            let inner = match path {
                "" => name.clone(),
                _ => format!("{path}/{name}"),
            };
            if entry.file_type()?.is_dir() {
                walk(&entry.path(), &inner, out)?;
            } else if name.eq_ignore_ascii_case("SKILL.md") && inner != "SKILL.md" {
                out.push(inner);
            }
        }
        Ok(())
    }
    let mut out = Vec::new();
    walk(folder, "", &mut out)?;
    out.sort();
    Ok(out)
}

/// What a copy of `folder` leaves out ([`FolderWrite::AddFolder`] copies
/// plain files only, as the tree hash counts them): the links (and junctions)
/// inside it, and the folders that hold no file, each by path from `folder`
/// with `/` separators. A folder that's left out is named, not what's in it.
pub(crate) fn left_out(folder: &Path) -> io::Result<LeftOut> {
    /// Walks `at`; whether it holds a file that's copied.
    fn walk(at: &Path, path: &str, out: &mut LeftOut) -> io::Result<bool> {
        let mut entries: Vec<fs::DirEntry> = fs::read_dir(at)?.collect::<Result<_, _>>()?;
        entries.sort_by_key(fs::DirEntry::file_name);
        let mut holds_files = false;
        let mut empty = Vec::new();
        for entry in entries {
            let name = entry.file_name().to_string_lossy().into_owned();
            let inner = match path {
                "" => name,
                _ => format!("{path}/{name}"),
            };
            let kind = entry.file_type()?;
            if is_link(&entry.path()) {
                out.links.push(inner);
            } else if kind.is_dir() {
                let (links, folders) = (out.links.len(), out.empty_folders.len());
                if walk(&entry.path(), &inner, out)? {
                    holds_files = true;
                } else if out.links.len() == links {
                    // Named itself, not the empty folders in it.
                    out.empty_folders.truncate(folders);
                    empty.push(inner);
                }
            } else if kind.is_file() {
                holds_files = true;
            }
        }
        out.empty_folders.extend(empty);
        Ok(holds_files)
    }
    let mut out = LeftOut::default();
    walk(folder, "", &mut out)?;
    out.links.sort();
    out.empty_folders.sort();
    Ok(out)
}

/// What a copy leaves out (see [`left_out`]).
#[derive(Debug, Default, PartialEq, Eq)]
pub(crate) struct LeftOut {
    pub(crate) links: Vec<String>,
    pub(crate) empty_folders: Vec<String>,
}

impl LeftOut {
    pub(crate) fn is_empty(&self) -> bool {
        self.links.is_empty() && self.empty_folders.is_empty()
    }
}

/// Whether `a` and `b` (or, for one that doesn't exist yet, the nearest
/// folder above it that does) are on the same drive, so a folder can be
/// moved from one to the other by a rename ([`FolderWrite::MoveAside`]
/// refuses otherwise). On Unix, the same file system (device); on Windows,
/// the same volume. When that can't be told, they count as the same: the
/// move itself still refuses.
pub(crate) fn same_drive(a: &Path, b: &Path) -> bool {
    /// The nearest of `path` and the folders above it that exists, resolved.
    fn existing(path: &Path) -> Option<PathBuf> {
        path.ancestors().find_map(|at| dunce::canonicalize(at).ok())
    }
    let (Some(a), Some(b)) = (existing(a), existing(b)) else {
        return true;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (fs::metadata(&a), fs::metadata(&b)) {
            (Ok(a), Ok(b)) => a.dev() == b.dev(),
            _ => true,
        }
    }
    #[cfg(not(unix))]
    {
        match (volume(&a), volume(&b)) {
            (Some(a), Some(b)) => a == b,
            _ => true,
        }
    }
}

/// The volume a Windows path starts with, the same however it's spelled:
/// `C:` for `c:\…` and `\\?\C:\…`, `\\server\share` (any case) for
/// `\\server\share\…` and `\\?\UNC\server\share\…`. `None` without one.
#[cfg(not(unix))]
fn volume(path: &Path) -> Option<String> {
    use std::path::{Component, Prefix};
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return None;
    };
    Some(match prefix.kind() {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            format!("{}:", char::from(letter).to_ascii_uppercase())
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => format!(
            "\\\\{}\\{}",
            server.to_string_lossy().to_lowercase(),
            share.to_string_lossy().to_lowercase()
        ),
        _ => prefix.as_os_str().to_string_lossy().to_lowercase(),
    })
}

fn object_sha(kind: &str, body: &[u8]) -> [u8; 20] {
    let mut sha = sha1_smol::Sha1::new();
    sha.update(format!("{kind} {}\0", body.len()).as_bytes());
    sha.update(body);
    sha.digest().bytes()
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

#[cfg(unix)]
fn is_executable(metadata: &fs::Metadata) -> bool {
    use std::os::unix::fs::PermissionsExt;
    metadata.permissions().mode() & 0o111 != 0
}

#[cfg(not(unix))]
fn is_executable(_metadata: &fs::Metadata) -> bool {
    false
}

/// Whether anything (a file, folder or link, even a broken one) is at `path`.
pub(crate) fn exists(path: &Path) -> bool {
    fs::symlink_metadata(path).is_ok()
}

/// Whether `path` is a link (or a junction on Windows) to `target`: it holds
/// exactly `target`, or leads to the same folder. A relative `target` is
/// taken from the link's own folder, as the link itself takes it.
pub(crate) fn is_link_to(path: &Path, target: &Path) -> bool {
    if !is_link(path) {
        return false;
    }
    if link_target(path).is_ok_and(|written| written == target) {
        return true;
    }
    let canonical = |p: &Path| dunce::canonicalize(p).ok();
    match (canonical(path), canonical(&target_of(path, target))) {
        (Some(a), Some(b)) => a == b,
        _ => false,
    }
}

/// What the link at `at` holds, exactly as written, so the same link can be
/// made again (a junction's target on Windows).
pub(crate) fn link_target(at: &Path) -> io::Result<PathBuf> {
    #[cfg(windows)]
    if junction::exists(at).unwrap_or(false) {
        return junction::get_target(at);
    }
    fs::read_link(at)
}

/// Where a link at `at` written with `target` leads: a relative target is
/// read from the link's own folder.
fn target_of(at: &Path, target: &Path) -> PathBuf {
    match at.parent() {
        Some(parent) if target.is_relative() => parent.join(target),
        _ => target.to_path_buf(),
    }
}

/// Whether `path` is a link, or a junction on Windows, rather than what it
/// leads to.
pub(crate) fn is_link(path: &Path) -> bool {
    let symlink = fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink());
    #[cfg(windows)]
    let symlink = symlink || junction::exists(path).unwrap_or(false);
    symlink
}

/// The path `path` will really have once it exists: the real path of its
/// nearest existing folder, with the rest added. A link whose folder is gone
/// counts as the folder it points to. Codex keys its switches by real paths,
/// so a switch for a folder about to be made is keyed by this.
pub(crate) fn real_path_to_be(path: &Path) -> PathBuf {
    /// Links followed before giving up on a loop of them.
    const MAX_LINKS: usize = 40;
    let mut path = path.to_path_buf();
    for _ in 0..MAX_LINKS {
        let mut rest = Vec::new();
        let mut at = path.as_path();
        let link = loop {
            if let Ok(real) = dunce::canonicalize(at) {
                return rest
                    .iter()
                    .rev()
                    .fold(real, |p: PathBuf, part: &std::ffi::OsString| p.join(part));
            }
            if is_link(at) {
                break at;
            }
            match (at.parent(), at.file_name()) {
                (Some(parent), Some(name)) => {
                    rest.push(name.to_owned());
                    at = parent;
                }
                _ => return path,
            }
        };
        let (Ok(target), Some(parent)) = (fs::read_link(link), link.parent()) else {
            return path;
        };
        let real_parent = dunce::canonicalize(parent).unwrap_or_else(|_| parent.to_path_buf());
        let target = without_dots(&real_parent.join(dunce::simplified(&target)));
        path = rest.iter().rev().fold(target, |p, part| p.join(part));
    }
    path
}

/// `path` with `.` and `..` taken out, without touching the disk.
fn without_dots(path: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// Whether `a` and `b` are, or will be, the same place on disk.
pub(crate) fn same_place(a: &Path, b: &Path) -> bool {
    real_path_to_be(a) == real_path_to_be(b)
}

/// Whether `folder` is a plain folder (not a link) with the git tree hash
/// `hash`. Unlike [`is_unchanged`], links and empty folders inside it may be
/// there too: a folder that's moved, not deleted, keeps them.
fn has_hash(folder: &Path, hash: &str) -> bool {
    !is_link(folder) && folder.is_dir() && tree_hash(folder).is_ok_and(|now| now == hash)
}

/// The absolute path of `kept`, a place in the data folder `data_dir`
/// written with `/`.
pub(crate) fn kept_path(data_dir: &Path, kept: &str) -> PathBuf {
    kept.split('/')
        .fold(data_dir.to_path_buf(), |path, part| path.join(part))
}

/// Whether `write` can be done now: what it adds isn't there yet, and what
/// it removes is still exactly what was added. `data_dir` is iskillo's data
/// folder, where a folder moved aside is kept.
pub(crate) fn still_possible(write: &FolderWrite, data_dir: &Path) -> bool {
    match write {
        FolderWrite::AddFolder { at, .. } => !exists(&at.path),
        // Where the link's own folder is (now) the target's, the target
        // itself would be in the way.
        FolderWrite::AddLink { at, target } => {
            !exists(&at.path) && !same_place(&at.path, &target_of(&at.path, target))
        }
        FolderWrite::RemoveFolder { at, hash } => is_unchanged(&at.path, hash),
        // Exactly the text it held when planned, so its Undo makes the same
        // link again.
        FolderWrite::RemoveLink { at, target } => holds_exactly(&at.path, target),
        FolderWrite::MoveAside { at, hash, kept } => {
            has_hash(&at.path, hash)
                && kept
                    .as_deref()
                    .is_none_or(|kept| !exists(&kept_path(data_dir, kept)))
        }
        FolderWrite::MoveBack { at, hash, kept } => {
            !exists(&at.path) && has_hash(&kept_path(data_dir, kept), hash)
        }
        FolderWrite::MakeFolder { at } => !exists(&at.path),
        // Left alone if it holds anything by then.
        FolderWrite::RemoveEmptyFolder { at } => {
            !exists(&at.path) || (!is_link(&at.path) && at.path.is_dir())
        }
    }
}

/// [`still_possible`] for `write` coming after `earlier` in the same plan:
/// a place an earlier write takes away (a link removed, a folder removed or
/// moved aside) counts as free, so a change can put something else in its
/// place (Pin replaces a link with a copy; its Undo, the copy with the link).
/// Only the exact same path counts, never one reached through a link.
pub(crate) fn still_possible_after(
    write: &FolderWrite,
    earlier: &[FolderWrite],
    data_dir: &Path,
) -> bool {
    let freed = |at: &Path| {
        earlier
            .iter()
            .rev()
            .find(|done| done.at().path == at)
            .is_some_and(|done| {
                matches!(
                    done,
                    FolderWrite::RemoveLink { .. }
                        | FolderWrite::RemoveFolder { .. }
                        | FolderWrite::MoveAside { .. }
                )
            })
    };
    match write {
        FolderWrite::AddFolder { at, .. } | FolderWrite::MakeFolder { at } if freed(&at.path) => {
            true
        }
        FolderWrite::AddLink { at, target } if freed(&at.path) => {
            !same_place(&at.path, &target_of(&at.path, target))
        }
        FolderWrite::MoveBack { at, hash, kept } if freed(&at.path) => {
            has_hash(&kept_path(data_dir, kept), hash)
        }
        _ => still_possible(write, data_dir),
    }
}

/// Whether `path` is a link holding exactly `target`. On Windows, where a
/// junction's stored target is spelled its own way, one leading to the same
/// folder counts.
fn holds_exactly(path: &Path, target: &Path) -> bool {
    if !is_link(path) {
        return false;
    }
    if link_target(path).is_ok_and(|written| written == target) {
        return true;
    }
    cfg!(windows) && is_link_to(path, target)
}

/// Whether `write` is already as done: for the Undo of a change that
/// stopped before it got there (nothing was added, removed or moved).
/// `data_dir` is iskillo's data folder, where a folder moved aside is kept.
pub(crate) fn already_done(write: &FolderWrite, data_dir: &Path) -> bool {
    match write {
        FolderWrite::AddLink { at, target } => is_link_to(&at.path, target),
        // Undo never adds or moves aside a folder.
        FolderWrite::AddFolder { .. }
        | FolderWrite::MakeFolder { .. }
        | FolderWrite::MoveAside { .. } => false,
        // A link where the folder would be: the folder was never added (it
        // goes only where nothing is, or where the change removed a link),
        // and the link isn't this change's to remove.
        FolderWrite::RemoveFolder { at, .. } => !exists(&at.path) || is_link(&at.path),
        // Likewise a folder where the link would be: it was never made.
        FolderWrite::RemoveLink { at, .. } => !is_link(&at.path),
        FolderWrite::RemoveEmptyFolder { at } => !exists(&at.path),
        // Nothing kept in the data folder: it never moved aside.
        FolderWrite::MoveBack { kept, .. } => !exists(&kept_path(data_dir, kept)),
    }
}

/// A folder write that was done, so it can be put back or finished.
pub(crate) enum Done {
    Added(PathBuf),
    Linked(PathBuf),
    /// A removed folder, moved aside until the whole change succeeds.
    MovedAside {
        from: PathBuf,
        aside: PathBuf,
    },
    Unlinked {
        at: PathBuf,
        target: PathBuf,
    },
    /// A folder moved into the data folder, kept there for the Undo.
    Kept {
        from: PathBuf,
        kept: PathBuf,
    },
    /// A kept folder moved back to where it was.
    MovedBack {
        at: PathBuf,
        kept: PathBuf,
    },
    /// An empty folder made.
    Made(PathBuf),
    /// An empty folder removed.
    RemovedEmpty(PathBuf),
    /// Nothing: a folder left alone because it held something.
    LeftAlone,
}

/// A folder write that stopped: why, and what it had done by then, which
/// the change's roll-back puts back (or, if it can't, leaves in Activity for
/// the Undo). A folder that has moved is always in `done`, never only in an
/// error: once moved, the Activity entry is what says where it is.
/// `done` is boxed so `Result<_, Stopped>` stays small (Windows paths are
/// larger, and clippy's `result_large_err` counts them).
pub(crate) struct Stopped {
    pub(crate) error: WriteError,
    pub(crate) done: Option<Box<Done>>,
}

impl From<WriteError> for Stopped {
    fn from(error: WriteError) -> Self {
        Stopped { error, done: None }
    }
}

/// Called with (where it went, where it was) right after a folder moves.
#[cfg(test)]
type MoveHook = Box<dyn FnMut(&Path, &Path)>;

#[cfg(test)]
thread_local! {
    static AFTER_MOVING: std::cell::RefCell<Option<MoveHook>> =
        const { std::cell::RefCell::new(None) };
}

/// Test seam: `hook` runs once, right after the next folder moves in this
/// thread, as another program might act at that moment.
#[cfg(test)]
pub(crate) fn after_moving(hook: impl FnMut(&Path, &Path) + 'static) {
    AFTER_MOVING.with(|h| *h.borrow_mut() = Some(Box::new(hook)));
}

fn just_moved(_to: &Path, _from: &Path) {
    #[cfg(test)]
    if let Some(mut hook) = AFTER_MOVING.with(|h| h.borrow_mut().take()) {
        hook(_to, _from);
    }
}

/// Does `write`. Assumes [`still_possible`] was checked. `data_dir` is
/// iskillo's data folder, where a folder moved aside is kept.
pub(crate) fn perform(write: &FolderWrite, data_dir: &Path) -> Result<Done, Stopped> {
    let at = write.at();
    let io = |e: io::Error| WriteError::Io {
        file: at.shown.clone(),
        reason: e.to_string(),
    };
    match write {
        FolderWrite::AddFolder { at, from, hash } => {
            let changed = |what: &str| WriteError::Invalid {
                file: at.shown.clone(),
                reason: format!("{what} isn't what was checked"),
            };
            if tree_hash(from).map_err(io)? != *hash {
                return Err(changed("the checked copy").into());
            }
            let parent = at.path.parent().ok_or_else(|| io(no_parent()))?;
            fs::create_dir_all(parent).map_err(io)?;
            // Put together beside the Skills folder, where no Harness looks.
            let temp = tempfile::Builder::new()
                .prefix(".iskillo-")
                .tempdir_in(beside(parent))
                .map_err(io)?;
            copy_plain(from, temp.path()).map_err(io)?;
            if tree_hash(temp.path()).map_err(io)? != *hash {
                return Err(changed("the copy").into());
            }
            let temp = temp.keep();
            if let Err(e) = crate::atomic::rename(&temp, &at.path) {
                let _ = fs::remove_dir_all(&temp);
                return Err(io(e).into());
            }
            Ok(Done::Added(at.path.clone()))
        }
        FolderWrite::AddLink { at, target } => {
            let parent = at.path.parent().ok_or_else(|| io(no_parent()))?;
            fs::create_dir_all(parent).map_err(io)?;
            make_link(&at.path, target).map_err(io)?;
            Ok(Done::Linked(at.path.clone()))
        }
        FolderWrite::RemoveFolder { at, hash } => {
            let parent = at.path.parent().ok_or_else(|| io(no_parent()))?;
            let aside = tempfile::Builder::new()
                .prefix(".iskillo-removing-")
                .tempdir_in(beside(parent))
                .map_err(io)?
                .keep();
            fs::remove_dir(&aside).map_err(io)?;
            crate::atomic::rename(&at.path, &aside).map_err(io)?;
            just_moved(&aside, &at.path);
            let done = Done::MovedAside {
                from: at.path.clone(),
                aside,
            };
            // Checked again now that nothing reaches it by its path. Changed,
            // it's moved back with the rest of the change.
            match &done {
                Done::MovedAside { aside, .. } if !is_unchanged(aside, hash) => {
                    Err(changed_with(at, done))
                }
                _ => Ok(done),
            }
        }
        FolderWrite::RemoveLink { at, target } => {
            remove_link(&at.path).map_err(io)?;
            Ok(Done::Unlinked {
                at: at.path.clone(),
                target: target.clone(),
            })
        }
        FolderWrite::MoveAside { at, hash, kept } => {
            let kept = kept.as_deref().ok_or_else(|| WriteError::Invalid {
                file: at.shown.clone(),
                reason: "there's no place in the data folder to keep it".to_owned(),
            })?;
            let kept = kept_path(data_dir, kept);
            let parent = kept.parent().ok_or_else(|| io(no_parent()))?;
            fs::create_dir_all(parent).map_err(io)?;
            moved(&at.path, &kept).map_err(io)?;
            just_moved(&kept, &at.path);
            // Checked again now that nothing reaches it by its path. Changed,
            // it's moved back with the rest of the change; if it can't be
            // (something is in its place by then), the entry stays,
            // unfinished, and its Undo finds it here.
            let unchanged = has_hash(&kept, hash);
            let done = Done::Kept {
                from: at.path.clone(),
                kept,
            };
            if unchanged {
                Ok(done)
            } else {
                Err(changed_with(at, done))
            }
        }
        FolderWrite::MoveBack { at, hash, kept } => {
            let kept = kept_path(data_dir, kept);
            let parent = at.path.parent().ok_or_else(|| io(no_parent()))?;
            fs::create_dir_all(parent).map_err(io)?;
            moved(&kept, &at.path).map_err(io)?;
            just_moved(&at.path, &kept);
            let unchanged = has_hash(&at.path, hash);
            let done = Done::MovedBack {
                at: at.path.clone(),
                kept,
            };
            if unchanged {
                Ok(done)
            } else {
                Err(changed_with(at, done))
            }
        }
        FolderWrite::MakeFolder { at } => {
            fs::create_dir(&at.path).map_err(io)?;
            Ok(Done::Made(at.path.clone()))
        }
        FolderWrite::RemoveEmptyFolder { at } => {
            let empty = fs::read_dir(&at.path).is_ok_and(|mut entries| entries.next().is_none());
            if !empty || is_link(&at.path) {
                return Ok(Done::LeftAlone);
            }
            fs::remove_dir(&at.path).map_err(io)?;
            Ok(Done::RemovedEmpty(at.path.clone()))
        }
    }
}

/// The folder at `at` changed while it moved: stopped, with what was done.
fn changed_with(at: &ShownPath, done: Done) -> Stopped {
    Stopped {
        error: WriteError::ChangedSince {
            file: at.shown.clone(),
        },
        done: Some(Box::new(done)),
    }
}

/// Moves the folder `from` to `to` with one rename, so it's all there or
/// all still where it was. Between file systems, where a rename can't work,
/// it's refused (a copy wouldn't keep it exactly as it was).
fn moved(from: &Path, to: &Path) -> io::Result<()> {
    // EXDEV on Unix, ERROR_NOT_SAME_DEVICE on Windows.
    const OTHER_DRIVE: i32 = if cfg!(windows) { 17 } else { 18 };
    crate::atomic::rename(from, to).map_err(|e| {
        if e.raw_os_error() == Some(OTHER_DRIVE) {
            return io::Error::other(
                "iskillo's data folder is on another drive, so the folder can't be moved there whole",
            );
        }
        e
    })
}

/// Puts back what [`perform`] did, best effort. Whether it went back.
pub(crate) fn roll_back(done: Done) -> bool {
    match done {
        Done::Added(at) => fs::remove_dir_all(at).is_ok(),
        Done::Linked(at) => remove_link(&at).is_ok(),
        Done::MovedAside { from, aside } => crate::atomic::rename(&aside, &from).is_ok(),
        Done::Unlinked { at, target } => make_link(&at, &target).is_ok(),
        Done::Kept { from, kept } => crate::atomic::rename(&kept, &from).is_ok(),
        Done::MovedBack { at, kept } => crate::atomic::rename(&at, &kept).is_ok(),
        Done::Made(at) => fs::remove_dir(at).is_ok(),
        Done::RemovedEmpty(at) => fs::create_dir(at).is_ok(),
        Done::LeftAlone => true,
    }
}

/// Finishes what [`perform`] did once the whole change succeeded: a folder
/// moved aside is deleted.
pub(crate) fn finish(done: Done) {
    match done {
        Done::MovedAside { aside, .. } => {
            let _ = fs::remove_dir_all(aside);
        }
        // The empty `folders` it was kept in goes too.
        Done::MovedBack { kept, .. } => {
            if let Some(parent) = kept.parent() {
                let _ = fs::remove_dir(parent);
            }
        }
        _ => {}
    }
}

/// Deletes what a change that stopped halfway left of the folder it added at
/// `at` (identified by `hash`): a copy being put together, or the folder
/// moved aside by an Undo, both beside `at`'s Skills folder under a
/// `.iskillo-` name. Only folders with exactly that content go; best effort.
pub(crate) fn clear_leftovers(at: &Path, hash: &str) {
    let Some(parent) = at.parent() else { return };
    let Ok(entries) = fs::read_dir(beside(parent)) else {
        return;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        let ours = entry
            .file_name()
            .to_str()
            .is_some_and(|name| name.starts_with(".iskillo-"));
        if ours && !is_link(&path) && path.is_dir() && is_unchanged(&path, hash) {
            let _ = fs::remove_dir_all(path);
        }
    }
}

/// Removes `folder` when it's a real, empty folder; anything else is left
/// alone.
pub(crate) fn remove_if_empty(folder: &Path) {
    let empty = fs::read_dir(folder).is_ok_and(|mut entries| entries.next().is_none());
    if empty && !is_link(folder) {
        let _ = fs::remove_dir(folder);
    }
}

/// The folder that holds `folder` (really, following links), for putting
/// things together where no Harness looks, or `folder` itself when renaming
/// from there couldn't work because it's another file system.
fn beside(folder: &Path) -> PathBuf {
    let real = dunce::canonicalize(folder).unwrap_or_else(|_| folder.to_path_buf());
    let Some(up) = real.parent() else {
        return real;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        let device = |path: &Path| fs::metadata(path).map(|m| m.dev()).ok();
        // A folder that's gone (an Undo finished after one that stopped
        // removed it) is looked for beside, where it was.
        if real.exists() && device(up) != device(&real) {
            return real.clone();
        }
    }
    up.to_path_buf()
}

fn no_parent() -> io::Error {
    io::Error::other("no parent folder")
}

/// Copies the plain files and folders in `from` into the existing folder
/// `into`, keeping only the execute bit. Links are skipped, never followed.
fn copy_plain(from: &Path, into: &Path) -> io::Result<()> {
    for entry in fs::read_dir(from)? {
        let entry = entry?;
        let kind = entry.file_type()?;
        let target = into.join(entry.file_name());
        if kind.is_dir() {
            fs::create_dir(&target)?;
            copy_plain(&entry.path(), &target)?;
            // Empty folders aren't part of what was checked (or of git).
            let _ = fs::remove_dir(&target);
        } else if kind.is_file() {
            fs::copy(entry.path(), &target)?;
            #[cfg(unix)]
            {
                use std::os::unix::fs::PermissionsExt;
                let mode = if is_executable(&entry.metadata()?) {
                    0o755
                } else {
                    0o644
                };
                fs::set_permissions(&target, fs::Permissions::from_mode(mode))?;
            }
        }
    }
    Ok(())
}

/// Links `at` to the folder `target`: a symlink on Unix, a junction on
/// Windows (which needs no admin rights).
fn make_link(at: &Path, target: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return std::os::unix::fs::symlink(target, at);
    // A junction needs an absolute target: a relative one (a symlink being
    // put back) is taken from the link's own folder, as the link took it.
    #[cfg(windows)]
    return junction::create(target_of(at, target), at);
}

/// Removes the link at `at`, never what it points to.
pub(crate) fn remove_link(at: &Path) -> io::Result<()> {
    #[cfg(unix)]
    return fs::remove_file(at);
    #[cfg(windows)]
    {
        // A junction is a folder that points elsewhere: removing it as a
        // folder leaves the target alone.
        fs::remove_dir(at).or_else(|_| fs::remove_file(at))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A drive spelled two ways is one drive (`same_drive`, #82).
    #[cfg(windows)]
    #[test]
    fn a_windows_volume_is_the_same_however_its_spelled() {
        let of = |p: &str| volume(Path::new(p));
        assert_eq!(of(r"\\?\c:\Users\me"), of(r"C:\Users\me\AppData"));
        assert_eq!(of(r"c:\x"), Some("C:".to_owned()));
        assert_ne!(of(r"C:\x"), of(r"D:\x"));
        assert_eq!(of(r"\\?\UNC\Server\Share\x"), of(r"\\server\SHARE\y"));
        assert_ne!(of(r"\\server\one\x"), of(r"\\server\two\x"));
        assert_eq!(of(r"relative\path"), None);
    }

    #[test]
    fn the_tree_hash_is_the_one_git_gives() {
        // `git init; printf 'hello\n' > a.txt; mkdir sub; printf 'x' > sub/b;
        //  git add .; git write-tree` gives this tree.
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("a.txt"), "hello\n").unwrap();
        fs::create_dir(dir.path().join("sub")).unwrap();
        fs::write(dir.path().join("sub/b"), "x").unwrap();
        fs::create_dir(dir.path().join("empty")).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            for f in ["a.txt", "sub/b"] {
                fs::set_permissions(dir.path().join(f), fs::Permissions::from_mode(0o644)).unwrap();
            }
        }

        assert_eq!(
            tree_hash(dir.path()).unwrap(),
            "3627c07264ad82f8c41c28879e02607575c2e705"
        );
    }
}
