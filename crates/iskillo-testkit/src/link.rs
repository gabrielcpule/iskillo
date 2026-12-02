//! Directory links: symlinks on Unix, junctions on Windows.

use std::fs;
use std::path::Path;

/// Links `link` to `rel`, resolved from the link's own folder.
pub(crate) fn relative(link: &Path, rel: &str) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(rel, link)
        .unwrap_or_else(|e| panic!("symlink {link:?} -> {rel}: {e}"));
    #[cfg(windows)]
    {
        // Junctions can't be relative: point at the folder the relative path
        // names instead.
        let parent = link.parent().expect("a link has a parent folder");
        let target = normalize(&rel.split('/').fold(parent.to_path_buf(), |p, c| p.join(c)));
        absolute(link, &target);
    }
}

/// Links `link` to the absolute path `target`.
pub(crate) fn absolute(link: &Path, target: &Path) {
    #[cfg(unix)]
    std::os::unix::fs::symlink(target, link)
        .unwrap_or_else(|e| panic!("symlink {link:?} -> {target:?}: {e}"));
    #[cfg(windows)]
    junction::create(target, link)
        .unwrap_or_else(|e| panic!("junction {link:?} -> {target:?}: {e}"));
}

/// Whether `path` is a directory link (a symlink, or a junction on Windows),
/// whether or not its target exists.
pub fn is_link(path: &Path) -> bool {
    let is_symlink = fs::symlink_metadata(path)
        .map(|m| m.file_type().is_symlink())
        .unwrap_or(false);
    #[cfg(windows)]
    let is_symlink = is_symlink || junction::exists(path).unwrap_or(false);
    is_symlink
}

/// Resolves `.` and `..` without touching the disk.
#[cfg(windows)]
fn normalize(path: &Path) -> std::path::PathBuf {
    use std::path::{Component, PathBuf};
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
