//! The data folder's lock: one change at a time across every iskillo process.
//!
//! The desktop app (any number of windows) and the `iskillo` CLI share one
//! data folder, so a change holds this lock for all of it: the check that its
//! files are as planned, its backups, its writes and its Activity entry
//! (Undo and Install also plan again under it). Without it two processes
//! could take the same Activity id, overwrite each other's `backups/<id>/`
//! and drop an entry when both save the log.
//!
//! It's the OS's own file lock (`flock` on Linux and macOS, `LockFileEx` on
//! Windows, through the standard library), on [`DATA_LOCK_FILE`]: the OS lets
//! go of it when the process ends, crash or not, so a stale lock can't block
//! iskillo. The file itself stays; it holds nothing. A change that finds the
//! lock held waits up to [`Environment::busy_wait`](crate::Environment) for
//! it, then is refused as [`WriteError::Busy`], having changed nothing. A
//! data folder that can't be locked at all (some network shares) refuses
//! every change as [`WriteError::CantLock`] rather than risk two at once.

use crate::WriteError;
use std::fs::{self, File, OpenOptions, TryLockError};
use std::path::Path;
use std::time::{Duration, Instant};

/// The lock file in iskillo's data folder. It is empty; holding it open
/// with the OS's lock is what says a change is under way.
pub const DATA_LOCK_FILE: &str = "write.lock";

/// How often a waiting change looks again.
const POLL: Duration = Duration::from_millis(20);

/// The held lock; dropping it (or the process ending) lets go.
pub(crate) struct DataLock {
    _file: File,
}

/// Takes the lock on `data_dir`, waiting up to `wait` for another process
/// to finish its change.
pub(crate) fn acquire(data_dir: &Path, wait: Duration) -> Result<DataLock, WriteError> {
    let path = data_dir.join(DATA_LOCK_FILE);
    let io = |e: std::io::Error| WriteError::Io {
        file: path.display().to_string(),
        reason: e.to_string(),
    };
    fs::create_dir_all(data_dir).map_err(io)?;
    let file = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(&path)
        .map_err(io)?;
    let started = Instant::now();
    loop {
        match file.try_lock() {
            Ok(()) => return Ok(DataLock { _file: file }),
            Err(TryLockError::WouldBlock) if started.elapsed() < wait => std::thread::sleep(POLL),
            Err(TryLockError::WouldBlock) => return Err(WriteError::Busy),
            // A file system without locks (some network shares): refused,
            // rather than risk two processes writing at once.
            Err(TryLockError::Error(e)) => {
                return Err(WriteError::CantLock {
                    folder: data_dir.display().to_string(),
                    reason: e.to_string(),
                });
            }
        }
    }
}
