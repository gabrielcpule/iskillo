//! Replacing a file whole, and renaming, while other programs may be
//! reading: a Harness, a second iskillo window or the CLI, an editor, a
//! virus scanner.
//!
//! On Windows a plain `MoveFileExW(.., MOVEFILE_REPLACE_EXISTING)` (what
//! `tempfile`'s `persist` calls) fails with "Access is denied" whenever the
//! file it replaces is open in any program, even one that allowed deleting
//! it. So here:
//!
//! - the rename is [`std::fs::rename`], which on Windows tries
//!   `MoveFileExW` and, refused that way, renames again with POSIX
//!   semantics (`FileRenameInfoEx` with `FILE_RENAME_FLAG_POSIX_SEMANTICS`):
//!   that replaces a file other programs have open, as long as they opened
//!   it allowing delete, as Rust's, Node's and Go's own opens do. Readers
//!   keep the text they opened; the next open reads the new text;
//! - a rename still refused on Windows (a program that opened the file
//!   without allowing delete, a scanner holding it, a volume without POSIX
//!   renames) is tried again for a moment, about 1.5 seconds in all, then
//!   reported as before.
//!
//! The temporary file is created readable by its owner only (settings hold
//! secrets), so a file iskillo creates stays that way; a file it replaces
//! keeps its own permissions. It is closed before the rename: on Windows an
//! open file is one more handle in the way.

use std::fs;
use std::io::{self, Write};
use std::path::Path;
#[cfg(windows)]
use std::time::{Duration, Instant};

/// How long, in all, a refused rename is tried again on Windows.
#[cfg(windows)]
const RETRY_FOR: Duration = Duration::from_millis(1500);

/// Writes `bytes` to `target` whole: into a temporary file in the same
/// folder (which must exist), flushed to disk, then renamed over `target`.
/// Keeps `target`'s permissions; a new file is its owner's only. On failure `target` is as it was and the
/// temporary file is gone.
pub(crate) fn replace_file(target: &Path, bytes: &[u8]) -> io::Result<()> {
    let folder = target
        .parent()
        .ok_or_else(|| io::Error::other("no parent folder"))?;
    let mut temp = tempfile::Builder::new()
        .prefix(".iskillo-")
        .suffix(".tmp")
        .make_in(folder, |path| {
            let mut options = fs::OpenOptions::new();
            options.write(true).create_new(true);
            // Owner only, as settings hold secrets (what `tempfile` does).
            #[cfg(unix)]
            std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
            options.open(path)
        })?;
    temp.write_all(bytes)?;
    temp.as_file().sync_all()?;
    if let Ok(metadata) = fs::metadata(target) {
        fs::set_permissions(temp.path(), metadata.permissions())?;
    }
    // Closes the file; the path is still removed if the rename fails.
    let mut temp = temp.into_temp_path();
    rename(&temp, target)?;
    temp.disable_cleanup(true);
    Ok(())
}

/// [`std::fs::rename`], tried again for a moment on Windows while another
/// program holds `from`, `to` or (for a folder) a file inside it.
pub(crate) fn rename(from: &Path, to: &Path) -> io::Result<()> {
    retried(|| fs::rename(from, to))
}

/// Does `op`, tried again for a moment on Windows while another program
/// holds what it's about (see [`rename`]); once elsewhere.
pub(crate) fn retried(mut op: impl FnMut() -> io::Result<()>) -> io::Result<()> {
    #[cfg(windows)]
    {
        let until = Instant::now() + RETRY_FOR;
        let mut pause = Duration::from_millis(10);
        loop {
            match op() {
                Err(e) if held(&e) && Instant::now() + pause < until => {
                    std::thread::sleep(pause);
                    pause = (pause * 2).min(Duration::from_millis(200));
                }
                result => return result,
            }
        }
    }
    #[cfg(not(windows))]
    op()
}

/// Whether a refused rename may go through once another program lets go:
/// `ERROR_ACCESS_DENIED`, `ERROR_SHARING_VIOLATION`, `ERROR_LOCK_VIOLATION`.
#[cfg(windows)]
fn held(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

#[cfg(all(test, windows))]
mod tests {
    //! Run only on Windows (CI's Windows job): another program holding the
    //! file open is what these are about.

    use super::*;
    use std::os::windows::fs::OpenOptionsExt;
    use std::time::Duration;

    /// `FILE_SHARE_READ`: others may read, but not delete or rename over.
    const SHARE_READ_ONLY: u32 = 0x1;

    fn leftovers(folder: &Path) -> Vec<String> {
        fs::read_dir(folder)
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .filter(|name| name.starts_with(".iskillo-"))
            .collect()
    }

    #[test]
    fn a_file_another_program_is_reading_is_replaced() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("config.toml");
        fs::write(&target, "before\n").unwrap();
        // As a Harness, or another iskillo, reading it: std's open allows
        // reading, writing and deleting.
        let mut reader = fs::File::open(&target).unwrap();

        crate::writes::write_atomic(&target, b"after\n").expect("replaces it");

        assert_eq!(fs::read_to_string(&target).unwrap(), "after\n");
        let mut kept = String::new();
        io::Read::read_to_string(&mut reader, &mut kept).unwrap();
        assert_eq!(kept, "before\n", "the reader keeps what it opened");
        assert!(leftovers(dir.path()).is_empty());
    }

    #[test]
    fn a_file_held_for_a_moment_is_replaced_once_it_is_let_go() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("settings.json");
        fs::write(&target, "{}\n").unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_ONLY)
            .open(&target)
            .unwrap();
        let letting_go = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(300));
            drop(held);
        });

        let written = crate::writes::write_atomic(&target, b"{ \"a\": 1 }\n");

        letting_go.join().unwrap();
        written.expect("replaces it once it's let go");
        assert_eq!(fs::read_to_string(&target).unwrap(), "{ \"a\": 1 }\n");
        assert!(leftovers(dir.path()).is_empty());
    }

    #[test]
    fn a_file_held_throughout_fails_after_a_moment_and_stays_as_it_was() {
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("settings.json");
        fs::write(&target, "{}\n").unwrap();
        let held = fs::OpenOptions::new()
            .read(true)
            .share_mode(SHARE_READ_ONLY)
            .open(&target)
            .unwrap();
        let started = std::time::Instant::now();

        let refused = crate::writes::write_atomic(&target, b"{ \"a\": 1 }\n");

        assert!(refused.is_err(), "{refused:?}");
        assert!(started.elapsed() < Duration::from_secs(10));
        drop(held);
        assert_eq!(fs::read_to_string(&target).unwrap(), "{}\n");
        assert!(leftovers(dir.path()).is_empty());
    }
}
