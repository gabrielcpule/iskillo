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
            targets: paths.iter().map(Target::new).collect(),
            watcher,
            watched: BTreeMap::new(),
            parents: BTreeSet::new(),
        };
        state.arm();
        let thread = std::thread::Builder::new()
            .name("iskillo-watch".to_owned())
            .spawn(move || {
                loop {
                    match rx.recv() {
                        Ok(Message::Event(event)) if state.counts(&event) => {}
                        Ok(Message::Event(_)) => continue,
                        Ok(Message::Stop) | Err(_) => return,
                    }
                    // Let the burst settle.
                    loop {
                        match rx.recv_timeout(quiet) {
                            Ok(Message::Event(_)) => continue,
                            Err(RecvTimeoutError::Timeout) => break,
                            Ok(Message::Stop) | Err(RecvTimeoutError::Disconnected) => return,
                        }
                    }
                    // Folders may have appeared or gone: move the watches.
                    state.arm();
                    changed();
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
}

impl Target {
    fn new(watched: &WatchedPath) -> Target {
        let path = watched.path.path.clone();
        Target {
            real: real(&path),
            path,
            folder: watched.kind == WatchedKind::Folder,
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

impl State {
    /// Whether `event` is a change to a listed path.
    fn counts(&self, event: &notify::Result<Event>) -> bool {
        let Ok(event) = event else {
            // The OS lost track (an overflow, say): read everything again.
            return true;
        };
        match event.kind {
            EventKind::Access(_) | EventKind::Modify(ModifyKind::Metadata(_)) => return false,
            _ => {}
        }
        if event.paths.is_empty() {
            return true;
        }
        let appeared_or_went = !matches!(
            event.kind,
            EventKind::Modify(ModifyKind::Data(_) | ModifyKind::Any)
        );
        event
            .paths
            .iter()
            .filter(|changed| !self.parents.contains(*changed))
            .any(|changed| {
                self.targets
                    .iter()
                    .any(|t| t.concerns(changed, appeared_or_went))
            })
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
