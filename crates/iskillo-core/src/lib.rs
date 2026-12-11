//! iskillo's domain logic.
//!
//! Everything goes through one facade, [`Iskillo`], opened over an
//! [`Environment`]: the home folder, the platform, and the three things outside
//! the process iskillo talks to (Sources on the network, Harness command lines,
//! and the Explain-this runner). Front ends (the Tauri app, the `iskillo` CLI)
//! are thin wrappers over the facade. Tests open it over a fake home with the
//! [`stand_in`] implementations.

mod activity;
mod atomic;
mod bulk;
pub mod bundles;
mod claude_state;
mod clock;
mod config_doc;
mod data_lock;
mod detail;
mod detect;
mod duplicates;
mod environment;
mod error;
mod explain;
mod first_launch;
mod folders;
mod git_ignore;
mod harness;
mod harness_runner;
mod history;
mod http;
mod install;
mod install_mcp;
mod install_plugin;
mod installed_scan;
pub mod inventory;
mod item_updates;
mod library;
mod make_available;
pub mod mcp;
mod opencode;
mod parse;
mod pins;
mod plan;
pub mod plugins;
mod process_runner;
mod projects;
mod read;
pub mod safety;
mod search;
mod settings;
mod setup_check;
mod setup_scan;
mod source;
pub mod stand_in;
mod toml_doc;
mod turn;
mod uninstall;
mod watch;
mod writes;

pub use activity::{ActivityEntry, ActivityFile, ShownEntry};
pub use bulk::{BulkItem, BulkSkip, BulkTurn};
pub use clock::{Clock, SystemClock};
pub use config_doc::{Format, KeyEdit};
pub use data_lock::DATA_LOCK_FILE;
pub use detail::{
    Cell, Compatibility, HarnessCompatibility, HarnessReach, Installer, ItemDetail,
    ManagedElsewhere, PartialReason, Reach, RowPlace, ScopeRow, Update, Version,
};
pub use detect::{DetectedHarness, Detection, ShownPath, UnsupportedTool};
pub use environment::{Environment, Platform, data_dir_in};
pub use error::Error;
pub use explain::{
    EXPLAIN_HARNESSES, EXPLAIN_TIME_LIMIT, ExplainError, ExplainRequest, ExplainRunner,
    Explanation, HarnessExplainRunner, without_terminal_codes,
};
pub use first_launch::WALKTHROUGH_FILE;
pub use harness::Harness;
pub use harness_runner::{CommandOutput, HarnessCommand, HarnessRunner, RunError};
pub use history::{ClearHistory, ClearHistoryError, ClearedHistory, LeftAlone, LeftReason};
pub use http::HttpSources;
pub use install::{
    HarnessChoice, InstallChoices, InstallConflict, InstallError, InstallOutcome, InstallPlan,
    InstallTarget, NeedsSetup, TargetNote,
};
pub use install_mcp::McpUnsupported;
pub use installed_scan::SkipReason;
pub use inventory::{Inventory, Scope};
pub use item_updates::{
    ITEM_UPDATES_FILE, ITEM_UPDATES_INTERVAL, ItemUpdate, ItemUpdates, ItemUpdatesError,
    MOST_API_REQUESTS, MOST_VERSION_CHARS, UnknownReason, Updatable, UpdateState,
};
pub use make_available::{
    CantMakeAvailable, MADE_AVAILABLE_FILE, MadeAvailableLink, MadeAvailableSkill, MakeAvailable,
    MakeAvailableError, MakeAvailableSkip,
};
pub use pins::{HarnessPin, PINS_FILE, PinError, PinState};
pub use plan::{Change, FileWrite, FolderWrite, Plan, PlanNote, Sharing, Step};
pub use process_runner::ProcessHarnessRunner;
pub use projects::{FoundIn, PROJECTS_FILE, Project, ProjectError, Projects, Worktree};
pub use safety::{CheckError, CheckedCopy, SafetyCheck, SafetyReport};
pub use search::{
    Catalog, CatalogOutcome, CatalogResult, CatalogSearch, CheckTarget, NotCheckedReason,
    ResultCompatibility, ResultKind, SearchCompatibility, SearchResults, UnsupportedReason,
};
pub use settings::{LoadedSettings, SETTINGS_FILE, Settings, SettingsError, SettingsProblem};
pub use setup_check::{
    Covered, FixBlocked, FixTarget, ItemRef, NotCheckedItem, NotCovered, SetupCheck, SetupFinding,
    SetupFindingKind, SetupFix, SetupFixError, SetupLocation, SetupProgress, SkillsPlace, Skipped,
};
pub use source::{ALLOWED_HOSTS, SourceClient, SourceError, is_allowed};
pub use turn::TurnError;
pub use uninstall::{
    BrokenLink, KeptReason, KeptSetting, PinnedCopy, UninstallError, UninstallHarness,
    UninstallPlan,
};
pub use watch::{WatchedKind, WatchedPath};
pub use writes::WriteError;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

/// The version of iskillo, shared by every front end.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The core's facade. Every operation a front end offers is a method here.
pub struct Iskillo {
    environment: Arc<Environment>,
    /// Held while applying a plan, so two changes in this process never
    /// interleave; the data folder's lock (`data_lock`) does the same across
    /// processes.
    writing: Mutex<()>,
    /// Files as a change being planned leaves them, read instead of what's
    /// on disk: empty, except in the view [`Iskillo::planning_over`] makes
    /// for planning one Item of a bulk change after the ones before it.
    planned: Vec<FileWrite>,
    /// In that view, the inventory as the bulk change found it, read once
    /// for all its Items (see [`Iskillo::turn_inventory`]).
    started: Option<Arc<Inventory>>,
}

impl Iskillo {
    /// Opens the core over `environment`. Reads nothing and changes nothing
    /// yet; fails if the home folder isn't a folder.
    pub fn new(environment: Environment) -> Result<Iskillo, Error> {
        if !environment.home.is_dir() {
            return Err(Error::HomeNotFound(environment.home));
        }
        Ok(Iskillo {
            environment: Arc::new(environment),
            writing: Mutex::new(()),
            planned: Vec::new(),
            started: None,
        })
    }

    /// The core over the same environment, reading the files in `planned` as
    /// they will be instead of what's on disk: the setup as a change being
    /// planned leaves it, for planning the next part of it on top. Only for
    /// planning; never apply a plan with it. `started` is the inventory as
    /// the change found it, which a switch planned in the view uses to find
    /// its Item (see [`Iskillo::turn_inventory`]).
    pub(crate) fn planning_over(
        &self,
        planned: Vec<FileWrite>,
        started: Option<Arc<Inventory>>,
    ) -> Iskillo {
        Iskillo {
            environment: Arc::clone(&self.environment),
            writing: Mutex::new(()),
            planned,
            started,
        }
    }

    /// The inventory a switch finds its Item in: in a bulk change's view,
    /// the one the change started from, read once for every Item. Its
    /// states are as they started, not as the Items before leave them: an
    /// Item an earlier one already switched is planned again over the files
    /// as they'll be, and that plan changes nothing (the caller counts it
    /// from how it started).
    pub(crate) fn turn_inventory(&self, scope: &Scope) -> Arc<Inventory> {
        match &self.started {
            Some(started) if started.scope == *scope => Arc::clone(started),
            _ => Arc::new(self.inventory(scope.clone())),
        }
    }

    /// Whether this is the view a bulk change plans its Items in (see
    /// [`Iskillo::planning_over`]). There a switch that would edit nothing
    /// isn't refused on its own: an earlier Item's setting may already switch
    /// it, which the bulk change works out for the whole change, and it skips
    /// the Item with [`TurnError::NothingToChange`] otherwise.
    pub(crate) fn planning_a_bulk_change(&self) -> bool {
        self.started.is_some()
    }

    /// Whether the change being planned writes `file` (see
    /// [`Iskillo::planning_over`]).
    pub(crate) fn is_planned(&self, file: &Path) -> bool {
        self.planned
            .iter()
            .any(|write| folders::same_place(&write.file.path, file))
    }

    /// A settings file's text, as a change being planned leaves it (see
    /// [`Iskillo::planning_over`]); `None` when it isn't there.
    pub(crate) fn read_planned(&self, file: &Path) -> Result<Option<String>, WriteError> {
        match self
            .planned
            .iter()
            .find(|write| folders::same_place(&write.file.path, file))
        {
            Some(write) => Ok(write.after.clone()),
            None => writes::read_optional(file),
        }
    }

    /// The home folder everything is read from and written to.
    pub fn home(&self) -> &Path {
        &self.environment.home
    }

    /// The home, and where Codex and OpenCode keep their folders (moved by
    /// `$CODEX_HOME` and `$XDG_CONFIG_HOME`): every path in those folders is
    /// found through it (see [`detect::Homes`]).
    ///
    /// A `$CODEX_HOME` that wasn't a folder when iskillo started is kept as
    /// named (`Environment::codex_home`); once it is one, its real path is
    /// used, as Codex canonicalizes it when it starts.
    pub(crate) fn homes(&self) -> detect::Homes {
        let codex_home =
            self.environment
                .codex_home
                .as_deref()
                .map(|named| match dunce::canonicalize(named) {
                    Ok(real) if real.is_dir() => real,
                    _ => named.to_path_buf(),
                });
        detect::Homes::new(
            &self.environment.home,
            codex_home.as_deref(),
            self.environment.xdg_config_home.as_deref(),
        )
    }

    /// The platform whose Harness paths and link rules apply.
    pub fn platform(&self) -> Platform {
        self.environment.platform
    }

    /// Finds the Harnesses on this machine: whether each is installed, its
    /// version and where its settings live, plus the AI tools iskillo noticed
    /// but doesn't support yet. Reads only; changes nothing.
    pub fn detect_harnesses(&self) -> Detection {
        detect::detect(&self.homes(), self.environment.harness_runner.as_ref())
    }

    /// Where the inventory reads from, with the files in `planned` as they
    /// will be. Pass every file planned so far (see [`Iskillo::with_planned`]).
    pub(crate) fn inventory_paths<'a>(&'a self, planned: &'a [FileWrite]) -> inventory::Paths<'a> {
        inventory::Paths {
            home: &self.environment.home,
            homes: self.homes(),
            xdg_state_home: self.environment.xdg_state_home.as_deref(),
            claude_code_system: &self.environment.claude_code_system,
            planned,
            data_dir: &self.environment.data_dir,
        }
    }

    /// Every Skill the Harnesses load in `scope`, grouped by Source, with its
    /// on/off state per Harness. So far: Claude Code and OpenCode Skills at
    /// Global scope, from `npx skills` (Library links and its lock file),
    /// Orchestra, plain folders and Plugins, with every path each Harness
    /// sees a Skill through. Reads only; changes nothing, not even the lock.
    pub fn inventory(&self, scope: Scope) -> Inventory {
        let mut inventory = inventory::build(&self.inventory_paths(&self.planned), scope);
        inventory.mcp_servers = mcp::build(
            &mcp::Paths {
                home: &self.homes(),
                claude_code_system: &self.environment.claude_code_system,
            },
            &inventory.harnesses,
            &inventory.scope,
            &mut inventory.problems,
        );
        inventory
    }

    /// `files` on top of the files planned so far (see
    /// [`Iskillo::planning_over`]): where both write one file, `files` wins.
    pub(crate) fn with_planned(&self, files: &[FileWrite]) -> Vec<FileWrite> {
        files.iter().chain(&self.planned).cloned().collect()
    }

    /// Every file and Skills folder the inventory reads, for every Harness,
    /// plus the Library's lock file and iskillo's Pin and Make available
    /// records (written by the CLI or another window too): what a front end
    /// watches so it can read the inventory again when another tool or a
    /// person changes one. Paths that don't exist yet are listed too; the
    /// home itself never is. Reads nothing.
    pub fn watched_paths(&self) -> Vec<WatchedPath> {
        watch::watched_paths(
            &self.homes(),
            self.environment.xdg_state_home.as_deref(),
            &self.environment.data_dir,
        )
    }

    /// Like [`Iskillo::watched_paths`], for the Project in `project`: Claude
    /// Code's shared and Just-me settings, OpenCode's Project settings files
    /// and each Harness's Project Skills folders. Paths that don't exist yet
    /// are listed too; the Project folder itself never is. A folder that
    /// is a link, or leads outside the Project, is listed as a file, so it's
    /// never walked.
    /// Reads nothing beyond finding the repository root for Claude Code's
    /// Just-me file and where links lead.
    pub fn watched_paths_in(&self, project: &Path) -> Vec<WatchedPath> {
        let project = dunce::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
        watch::project_paths(&self.homes(), &project, self.environment.platform)
    }

    /// For a watched file iskillo reads only part of, a digest of that part:
    /// a front end counts a change to that file only when its digest changed.
    /// So far that's Claude Code's `~/.claude.json`, which Claude Code also
    /// keeps history and counters in and rewrites about once a minute while
    /// a session is open (#98); its digest covers exactly what the inventory,
    /// the MCP Servers list, the Projects list and Check my setup read there
    /// (see `claude_state.rs`). `None` for every other path: any change to it
    /// counts. Reads that one file.
    pub fn watched_digest(&self, path: &Path) -> Option<u64> {
        let state = detect::join(&self.environment.home, claude_state::FILE);
        (path == state).then(|| claude_state::digest(&self.environment.home))
    }

    /// iskillo's own data folder, where backups and Activity live.
    pub fn data_dir(&self) -> &Path {
        &self.environment.data_dir
    }

    /// Performs exactly `plan` through the safe-write pipeline: refuses if
    /// any of its files changed since it was made, backs each file up, logs
    /// the change in Activity as started, writes each file atomically, checks
    /// it reads back valid, and marks the entry finished. Returns the
    /// Activity entry. For a plan from [`Iskillo::plan_undo`], marks that
    /// entry undone instead. Holds iskillo's data folder for all of it, so
    /// another iskillo window or the CLI waits (up to
    /// [`Environment::busy_wait`], then [`WriteError::Busy`]). On any error
    /// nothing is changed.
    pub fn apply(&self, plan: &Plan) -> Result<ActivityEntry, WriteError> {
        let writing = self.start_writing()?;
        self.apply_holding(&writing, plan)
    }

    /// Holds this process's write lock and then the data folder's, for one
    /// whole change: its checks, any planning again, its writes and its
    /// Activity entry.
    pub(crate) fn start_writing(&self) -> Result<Writing<'_>, WriteError> {
        let here = self.writing.lock().unwrap_or_else(|e| e.into_inner());
        let data = data_lock::acquire(&self.environment.data_dir, self.environment.busy_wait)?;
        Ok(Writing {
            _data: data,
            _here: here,
        })
    }

    /// [`Iskillo::apply`], with the locks already held.
    pub(crate) fn apply_holding(
        &self,
        _writing: &Writing<'_>,
        plan: &Plan,
    ) -> Result<ActivityEntry, WriteError> {
        self.refuse_a_missing_codex_home(plan)?;
        let now = clock::timestamp(self.environment.clock.now());
        writes::apply(
            &self.environment.data_dir,
            &self.environment.home,
            now,
            plan,
        )
    }

    /// Refuses `plan` when it would write in the folder `$CODEX_HOME` names
    /// and that folder isn't there: Codex then refuses to start rather than
    /// make it (see [`Environment::codex_home`]), so iskillo doesn't make it
    /// either. Its Undo too, if the folder went away since.
    fn refuse_a_missing_codex_home(&self, plan: &Plan) -> Result<(), WriteError> {
        let Some(codex_home) = &self.environment.codex_home else {
            return Ok(());
        };
        if codex_home.is_dir() {
            return Ok(());
        }
        // Plans name the folder a link leads to (`homes`), which may be the
        // one that went away.
        let gone = where_a_link_leads(codex_home);
        let mut places = plan
            .files
            .iter()
            .map(|write| &write.file)
            .chain(plan.folders.iter().map(FolderWrite::at));
        match places.find(|place| gone.iter().any(|folder| place.path.starts_with(folder))) {
            Some(place) => Err(WriteError::Io {
                file: place.shown.clone(),
                reason: "the folder CODEX_HOME names isn't there, and Codex doesn't start without it, so nothing was written".to_owned(),
            }),
            None => Ok(()),
        }
    }

    /// Applies `plan` like [`Iskillo::apply`]. When one of its files changed
    /// after it was planned (another tool or a person edited it), plans the
    /// change again with `replan` and applies that instead, but only when
    /// that's obviously safe: the new plan makes exactly the same change to
    /// the same keys, from the same values, so the outside edit was elsewhere
    /// in the file and stays. Otherwise, or if planning again fails, returns
    /// the [`WriteError::ChangedSincePlanned`] refusal and writes nothing.
    /// Plans again at most once; never for an Undo plan. The data folder
    /// stays held from the first try to the last, so `replan` must only plan.
    pub fn apply_replanning<E>(
        &self,
        plan: &Plan,
        replan: impl FnOnce(&Iskillo) -> Result<Plan, E>,
    ) -> Result<ActivityEntry, WriteError> {
        let writing = self.start_writing()?;
        match self.apply_holding(&writing, plan) {
            Err(refused @ WriteError::ChangedSincePlanned { .. }) if plan.undoes.is_none() => {
                match replan(self) {
                    Ok(fresh) if fresh.same_change_as(plan) => self.apply_holding(&writing, &fresh),
                    _ => Err(refused),
                }
            }
            applied => applied,
        }
    }

    /// Every change iskillo made, newest first. Reads only.
    pub fn activity(&self) -> Result<Vec<ActivityEntry>, WriteError> {
        Ok(activity::ActivityLog::load(&self.environment.data_dir)?.newest_first())
    }

    /// Plans undoing Activity entry `id` and only that change: its files go
    /// back to their exact bytes from before it, or, when later changes
    /// touched the same file, only its own keys are put back and the later
    /// changes stay. Refuses when one of its keys changed since, or when it
    /// would put a Just-me setting in a file shared through git by now. Reads
    /// only.
    pub fn plan_undo(&self, id: u64) -> Result<Plan, WriteError> {
        let mut plan = writes::plan_undo(&self.environment.data_dir, &self.environment.home, id)?;
        self.keep_undo_out_of_git(&mut plan)?;
        Ok(plan)
    }

    /// Plans and applies undoing Activity entry `id`, holding the data
    /// folder for both. Returns the entry, now marked undone.
    pub fn undo(&self, id: u64) -> Result<ActivityEntry, WriteError> {
        let writing = self.start_writing()?;
        let plan = self.plan_undo(id)?;
        self.apply_holding(&writing, &plan)
    }

    /// The preview of Clear history: the finished Activity entries whose
    /// backups (files' copies, Undo snapshots, folders Uninstall and Unpin
    /// kept) it removes, so they can't be undone any more, roughly how many
    /// bytes that frees, and the entries it leaves alone because iskillo
    /// didn't finish them or their Undo. Reads only. See [`history`].
    pub fn plan_clear_history(&self) -> Result<ClearHistory, WriteError> {
        history::plan(&self.environment.data_dir)
    }

    /// Clears the history `shown` (from [`Iskillo::plan_clear_history`]):
    /// works it out again holding the data folder, and refuses as
    /// [`ClearHistoryError::ChangedSinceShown`] unless it's the same. The
    /// Activity entries stay, marked cleared; their Undo is refused from
    /// then on. Can't itself be undone, and isn't an Activity entry.
    pub fn clear_history(&self, shown: &ClearHistory) -> Result<ClearedHistory, ClearHistoryError> {
        let _writing = self.start_writing()?;
        let now = clock::timestamp(self.environment.clock.now());
        history::clear(&self.environment.data_dir, &now, shown)
    }
}

/// Held for one whole change; see [`Iskillo::start_writing`].
pub(crate) struct Writing<'a> {
    _data: data_lock::DataLock,
    _here: std::sync::MutexGuard<'a, ()>,
}

/// `path`, and each place its links lead to in turn (at most 40, as the OS
/// follows), with the folders they are in as their real paths: where a
/// folder named through a link may be, even when it is gone.
fn where_a_link_leads(path: &Path) -> Vec<PathBuf> {
    let real_parent = |path: &Path| match (path.parent(), path.file_name()) {
        (Some(parent), Some(name)) => dunce::canonicalize(parent)
            .map(|parent| parent.join(name))
            .unwrap_or_else(|_| path.to_path_buf()),
        _ => path.to_path_buf(),
    };
    let mut places = vec![path.to_path_buf(), real_parent(path)];
    let mut at = real_parent(path);
    for _ in 0..40 {
        let Ok(target) = std::fs::read_link(&at) else {
            break;
        };
        let target = match at.parent() {
            Some(parent) => parent.join(target),
            None => target,
        };
        at = real_parent(&target);
        places.push(at.clone());
    }
    places
}
