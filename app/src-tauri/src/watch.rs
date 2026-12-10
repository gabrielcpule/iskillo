//! Noticing outside edits: watches every path the core lists
//! ([`iskillo_core::Iskillo::watched_paths`]) and says, once per burst of
//! changes, that the setup changed, so the UI reads it again.
//!
//! - A file is watched through its folder (editors and installers replace
//!   files by renaming a new one over them, which a watch on the file itself
//!   would lose). A Skills folder is watched with everything inside it,
//!   but links in it aren't followed into everything behind them (a link a
//!   cloned Project commits may lead to `/`): the folder each link leads to
//!   is watched on its own, without its subfolders, where a Skill's
//!   `SKILL.md` is, and only a change to that `SKILL.md` counts. That's
//!   checked again each time the watches move: a Skills folder that leads
//!   somewhere else than at launch (it has turned into a link, or a folder
//!   on the way has) is watched like a file, never walked.
//! - A path that doesn't exist yet is watched through the nearest folder
//!   above it that does, without its contents; when the missing folders
//!   appear, the watches move down to them. The home folder is never watched
//!   with its contents.
//! - Only changes to the listed paths count: other files in the same folders
//!   (`~/.claude/history.jsonl`, say) are ignored, and so is reading, so the
//!   refresh a notification causes never sets off another.
//! - A file iskillo reads only part of (Claude Code's `~/.claude.json`, which
//!   Claude Code rewrites about once a minute for its history and counters)
//!   counts only when that part changed: the core's digest of it
//!   ([`iskillo_core::Iskillo::watched_digest`]) is taken at the start and
//!   again after each burst that touched it (#98). That keeps the UI from
//!   reading the setup again, and running Check my setup again, for nothing.

use iskillo_core::{WatchedKind, WatchedPath};
use notify::event::{EventKind, EventKindMask, ModifyKind};
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use std::collections::{BTreeMap, BTreeSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{self, RecvTimeoutError, Sender};
use std::thread::JoinHandle;
use std::time::Duration;

/// The event the app sends the UI when the setup changed outside iskillo.
pub const SETUP_CHANGED: &str = "setup-changed";

/// How long the app waits for a burst of changes to settle before saying the
/// setup changed: an installer writes several files in a row.
pub const QUIET: Duration = Duration::from_millis(300);

/// The most links in one watched folder whose folders are watched too.
const MOST_LINKED: usize = 512;

/// A running watcher. Stops when stopped or dropped.
pub struct Watching {
    stop: Sender<Message>,
    thread: Option<JoinHandle<()>>,
}

enum Message {
    Event(notify::Result<Event>),
    Stop,
}

impl Watching {
    /// Starts watching `paths`. `changed` is called on the watcher's own
    /// thread, once for each burst of changes, after `quiet` has passed with
    /// no more. Paths that can't be watched are skipped; fails only when the
    /// OS's watcher can't start at all.
    pub fn start(
        paths: Vec<WatchedPath>,
        quiet: Duration,
        changed: impl Fn() + Send + 'static,
    ) -> Result<Watching, String> {
        Watching::start_comparing(paths, quiet, |_| None, changed)
    }

    /// Like [`Watching::start`], but a listed file that `digest` gives a
    /// digest for (the core's [`iskillo_core::Iskillo::watched_digest`])
    /// counts only when its digest changed since the last time it counted. A
    /// burst that changed anything else counts as before.
    pub fn start_comparing(
        paths: Vec<WatchedPath>,
        quiet: Duration,
        digest: impl Fn(&Path) -> Option<u64> + Send + 'static,
        changed: impl Fn() + Send + 'static,
    ) -> Result<Watching, String> {
        let (tx, rx) = mpsc::channel();
        let events = tx.clone();
        let config = Config::default()
            .with_event_kinds(
                EventKindMask::CREATE
                    | EventKindMask::REMOVE
                    | EventKindMask::MODIFY_DATA
                    | EventKindMask::MODIFY_NAME,
            )
            .with_follow_symlinks(false);
        let watcher = RecommendedWatcher::new(
            move |event| {
                let _ = events.send(Message::Event(event));
            },
            config,
        )
        .map_err(|e| e.to_string())?;
        let mut state = State {
            listed: paths.len(),
            targets: paths
                .iter()
                .map(|path| Target::new(path, &digest))
                .collect(),
            watcher,
            watched: BTreeMap::new(),
            parents: BTreeSet::new(),
        };
        state.arm();
        let thread = std::thread::Builder::new()
            .name("iskillo-watch".to_owned())
            .spawn(move || {
                loop {
                    let mut burst = Burst::default();
                    match rx.recv() {
                        Ok(Message::Event(event)) => state.note(&event, &mut burst),
                        Ok(Message::Stop) | Err(_) => return,
                    }
                    if burst.is_empty() {
                        continue;
                    }
                    // Let the burst settle, noting what else it changes.
                    loop {
                        match rx.recv_timeout(quiet) {
                            Ok(Message::Event(event)) => state.note(&event, &mut burst),
                            Err(RecvTimeoutError::Timeout) => break,
                            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    let counts = state.counts(&burst, &digest);
                    // Folders may have appeared or gone: move the watches.
                    state.arm();
                    if counts {
                        changed();
                    }
                }
            })
            .map_err(|e| e.to_string())?;
        Ok(Watching {
            stop: tx,
            thread: Some(thread),
        })
    }

    /// Stops watching and waits for the watcher's thread to end.
    pub fn stop(mut self) {
        self.shut_down();
    }

    fn shut_down(&mut self) {
        let _ = self.stop.send(Message::Stop);
        if let Some(thread) = self.thread.take() {
            let _ = thread.join();
        }
    }
}

impl Drop for Watching {
    fn drop(&mut self) {
        self.shut_down();
    }
}

/// One listed path, as given and as the OS reports it (links and `/private`
/// on macOS, `\\?\` never: see `dunce`).
struct Target {
    path: PathBuf,
    real: PathBuf,
    folder: bool,
    /// A folder a link in a listed folder leads to: watched on its own,
    /// without its subfolders.
    linked: bool,
    /// For a file iskillo reads only part of, the digest of that part when
    /// it last counted: a change that leaves it the same doesn't count.
    digest: Option<u64>,
}

impl Target {
    fn new(watched: &WatchedPath, digest: &impl Fn(&Path) -> Option<u64>) -> Target {
        let path = watched.path.path.clone();
        let folder = watched.kind == WatchedKind::Folder;
        Target {
            real: real(&path),
            digest: if folder { None } else { digest(&path) },
            path,
            folder,
            linked: false,
        }
    }

    /// The folders the links in this listed folder lead to.
    fn linked_folders(&self) -> Vec<Target> {
        if !self.walkable() {
            return Vec::new();
        }
        let Ok(listing) = std::fs::read_dir(&self.path) else {
            return Vec::new();
        };
        listing
            .filter_map(Result::ok)
            .map(|entry| entry.path())
            .filter(|path| std::fs::symlink_metadata(path).is_ok_and(|m| m.is_symlink()))
            .filter_map(|path| {
                let real = dunce::canonicalize(&path).ok().filter(|r| r.is_dir())?;
                Some(Target {
                    path,
                    real,
                    folder: true,
                    linked: true,
                    digest: None,
                })
            })
            .take(MOST_LINKED)
            .collect()
    }

    /// Whether a change at `changed` concerns this path: the path itself,
    /// anything inside it when it's a folder, or a folder on the way to it
    /// appearing, going or being renamed (`appeared_or_went`). A folder on
    /// the way merely modified doesn't count: some OSes report that for
    /// `~/.claude` whenever any file in it is written.
    fn concerns(&self, changed: &Path, appeared_or_went: bool) -> bool {
        if self.linked {
            // Only its SKILL.md: the folder may be anything (`/`, the home).
            return [&self.path, &self.real]
                .into_iter()
                .any(|path| changed == path.join("SKILL.md"));
        }
        [&self.path, &self.real].into_iter().any(|path| {
            changed == path
                || (self.folder && changed.starts_with(path))
                || (appeared_or_went && path.starts_with(changed))
        })
    }

    /// Whether this listed folder may be watched with everything in it now:
    /// it exists and still leads where it did when watching started. The
    /// core says Folder or File once, at launch (a Project folder that is a
    /// link then is listed as a File; the user's own linked Skills folder,
    /// dotfiles say, stays a Folder and keeps being walked). A folder that has
    /// turned into a link or junction since (a pull bringing in a committed
    /// link to `/`), or that a link on the way now leads elsewhere, has
    /// another real path than the one recorded, so it's watched like a file:
    /// for appearing, going or being replaced, never walked. A folder missing
    /// at launch was recorded as its parent's real path plus its name, which
    /// a link appearing there can't match. Asked again at every
    /// [`State::arm`].
    fn walkable(&self) -> bool {
        self.folder
            && self.path.is_dir()
            && dunce::canonicalize(&self.path).is_ok_and(|real| real == self.real)
    }

    /// Where to watch it from now.
    fn watches(&self) -> Vec<(PathBuf, RecursiveMode)> {
        if self.linked {
            return vec![(self.real.clone(), RecursiveMode::NonRecursive)];
        }
        let mut watches = Vec::new();
        if self.walkable() {
            watches.push((self.path.clone(), RecursiveMode::Recursive));
        }
        // Its folder, or the nearest one above that exists, for the path
        // itself appearing, going or being replaced.
        if let Some(existing) = self.path.ancestors().skip(1).find(|up| up.is_dir()) {
            watches.push((existing.to_path_buf(), RecursiveMode::NonRecursive));
        }
        watches
    }
}

struct State {
    /// The listed paths, then the folders links in them lead to.
    targets: Vec<Target>,
    /// How many of `targets` are listed.
    listed: usize,
    watcher: RecommendedWatcher,
    watched: BTreeMap<PathBuf, RecursiveMode>,
    /// The folders watched only for the listed paths in them, as given and
    /// as the OS reports them. A change reported on one of these folders
    /// itself (rather than on something in it) isn't a change to a listed
    /// path.
    parents: BTreeSet<PathBuf>,
}

/// What one burst of changes touched.
#[derive(Default)]
struct Burst {
    /// Something that can't be pinned to a path (the OS lost track, say):
    /// everything counts.
    anything: bool,
    /// The targets (by index) a change concerned.
    targets: BTreeSet<usize>,
}

impl Burst {
    fn is_empty(&self) -> bool {
        !self.anything && self.targets.is_empty()
    }
}

impl State {
    /// Notes in `burst` what `event` changed among the listed paths.
    fn note(&self, event: &notify::Result<Event>, burst: &mut Burst) {
        let Ok(event) = event else {
            // The OS lost track (an overflow, say): read everything again.
            burst.anything = true;
            return;
        };
        match event.kind {
            EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_)) => return,
            _ => {}
        }
        if event.paths.is_empty() {
            burst.anything = true;
            return;
        }
        let appeared_or_went = !matches!(
            event.kind,
            EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Any)
        );
        for changed in event
            .paths
            .iter()
            .filter(|changed| !self.parents.contains(*changed))
        {
            for (at, target) in self.targets.iter().enumerate() {
                if target.concerns(changed, appeared_or_went) {
                    burst.targets.insert(at);
                }
            }
        }
    }

    /// Whether `burst` changed what iskillo reads: anything at all but a
    /// file whose digest is the same as when it last counted. Keeps each new
    /// digest. Asked before [`State::arm`], which renumbers the linked
    /// folders (the listed paths, the only ones with digests, come first and
    /// keep their place).
    fn counts(&mut self, burst: &Burst, digest: &impl Fn(&Path) -> Option<u64>) -> bool {
        if burst.anything {
            // Everything counts and is read again: keep each digest as it is
            // now, so a later change back to what it was still counts.
            for target in self.targets.iter_mut().filter(|t| t.digest.is_some()) {
                target.digest = digest(&target.path);
            }
            return true;
        }
        let mut counts = false;
        for &at in &burst.targets {
            let target = &mut self.targets[at];
            match target.digest {
                None => counts = true,
                Some(was) => {
                    let now = digest(&target.path);
                    if now != Some(was) {
                        target.digest = now;
                        counts = true;
                    }
                }
            }
        }
        counts
    }

    /// Watches where each listed path can be watched from now, and stops
    /// watching where none needs to be.
    fn arm(&mut self) {
        // Links in the listed folders may have come or gone.
        self.targets.truncate(self.listed);
        let walked: Vec<&Path> = self
            .targets
            .iter()
            .filter(|t| t.walkable())
            .map(|t| t.real.as_path())
            .collect();
        let mut linked: Vec<Target> = Vec::new();
        for found in self.targets.iter().flat_map(Target::linked_folders) {
            // One a listed folder watched with everything in it (or another
            // link) already covers isn't watched twice.
            let covered = walked.iter().any(|real| found.real.starts_with(real))
                || linked.iter().any(|t| t.real == found.real);
            if !covered {
                linked.push(found);
            }
        }
        self.targets.extend(linked);
        let mut wanted: BTreeMap<PathBuf, RecursiveMode> = BTreeMap::new();
        for (path, mode) in self.targets.iter().flat_map(Target::watches) {
            let entry = wanted.entry(path).or_insert(mode);
            if mode == RecursiveMode::Recursive {
                *entry = mode;
            }
        }
        let stale: Vec<PathBuf> = self
            .watched
            .iter()
            .filter(|(path, mode)| wanted.get(*path) != Some(mode))
            .map(|(path, _)| path.clone())
            .collect();
        for path in stale {
            let _ = self.watcher.unwatch(&path);
            self.watched.remove(&path);
        }
        self.parents = wanted
            .iter()
            .filter(|(path, mode)| {
                **mode == RecursiveMode::NonRecursive
                    && !self.targets.iter().any(|t| t.path == **path)
            })
            .flat_map(|(path, _)| [path.clone(), real(path)])
            .collect();
        for (path, mode) in wanted {
            if self.watched.contains_key(&path) {
                continue;
            }
            if self.watcher.watch(&path, mode).is_ok() {
                self.watched.insert(path, mode);
            }
        }
    }
}

/// `path` as the OS reports it: the real path of the nearest part of it that
/// exists, then the rest as given.
fn real(path: &Path) -> PathBuf {
    for up in path.ancestors() {
        if let Ok(real) = dunce::canonicalize(up) {
            let rest = path.strip_prefix(up).unwrap_or(Path::new(""));
            return if rest.as_os_str().is_empty() {
                real
            } else {
                real.join(rest)
            };
        }
    }
    path.to_path_buf()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// A state watching one file with a digest, and nothing on disk.
    fn one_digested_file(path: &Path, digest: u64) -> State {
        State {
            targets: vec![Target {
                path: path.to_path_buf(),
                real: path.to_path_buf(),
                folder: false,
                linked: false,
                digest: Some(digest),
            }],
            listed: 1,
            watcher: notify::recommended_watcher(|_| {}).expect("a watcher"),
            watched: BTreeMap::new(),
            parents: BTreeSet::new(),
        }
    }

    #[test]
    fn after_a_burst_the_os_lost_track_of_a_change_back_still_counts() {
        let path = Path::new("state.json");
        let mut state = one_digested_file(path, 1);
        let now = Cell::new(2);
        let digest = |_: &Path| Some(now.get());

        // The OS lost track while the file changed from 1 to 2: that counts,
        // and 2 is what it holds now.
        let lost = Burst {
            anything: true,
            targets: BTreeSet::new(),
        };
        assert!(state.counts(&lost, &digest));

        // Then it goes back to 1: a change, so it counts.
        now.set(1);
        let back = Burst {
            anything: false,
            targets: BTreeSet::from([0]),
        };
        assert!(state.counts(&back, &digest), "the change back counts");
        // And a rewrite that leaves it at 1 doesn't.
        assert!(!state.counts(&back, &digest));
    }
}
