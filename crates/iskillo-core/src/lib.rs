//! iskillo's domain logic.
//!
//! Everything goes through one facade, [`Iskillo`], opened over an
//! [`Environment`]: the home folder, the platform, and the three things outside
//! the process iskillo talks to (Sources on the network, Harness command lines,
//! and the Explain-this runner). Front ends (the Tauri app, the `iskillo` CLI)
//! are thin wrappers over the facade. Tests open it over a fake home with the
//! [`stand_in`] implementations.

mod activity;
mod clock;
mod config_doc;
mod data_lock;
mod detail;
mod detect;
mod environment;
mod error;
mod explain;
mod first_launch;
mod folders;
mod git_ignore;
mod harness;
mod harness_runner;
mod http;
mod install;
mod installed_scan;
pub mod inventory;
mod library;
pub mod mcp;
mod opencode;
mod parse;
mod plan;
pub mod plugins;
mod process_runner;
mod projects;
pub mod safety;
mod settings;
mod setup_check;
mod setup_scan;
mod source;
pub mod stand_in;
mod toml_doc;
mod turn;
mod watch;
mod writes;

pub use activity::{ActivityEntry, ActivityFile};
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
    Explanation, HarnessExplainRunner,
};
pub use first_launch::WALKTHROUGH_FILE;
pub use harness::Harness;
pub use harness_runner::{CommandOutput, HarnessCommand, HarnessRunner, RunError};
pub use http::HttpSources;
pub use install::{
    HarnessChoice, InstallChoices, InstallConflict, InstallError, InstallOutcome, InstallPlan,
    InstallTarget, TargetNote,
};
pub use installed_scan::SkipReason;
pub use inventory::{Inventory, Scope};
pub use plan::{Change, FileWrite, FolderWrite, Plan, PlanNote, Sharing, Step};
pub use process_runner::ProcessHarnessRunner;
pub use projects::{FoundIn, PROJECTS_FILE, Project, ProjectError, Projects, Worktree};
pub use safety::{CheckError, CheckedCopy, SafetyCheck, SafetyReport};
pub use settings::{LoadedSettings, SETTINGS_FILE, Settings, SettingsError, SettingsProblem};
pub use setup_check::{
    Covered, FixBlocked, FixTarget, ItemRef, NotCheckedItem, NotCovered, SetupCheck, SetupFinding,
    SetupFindingKind, SetupFix, SetupFixError, SetupLocation, SkillsPlace, Skipped,
};
pub use source::{ALLOWED_HOSTS, SourceClient, SourceError, is_allowed};
pub use turn::TurnError;
pub use watch::{WatchedKind, WatchedPath};
pub use writes::WriteError;

use std::path::Path;
use std::sync::Mutex;

/// The version of iskillo, shared by every front end.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The core's facade. Every operation a front end offers is a method here.
pub struct Iskillo {
    environment: Environment,
    /// Held while applying a plan, so two changes in this process never
    /// interleave; the data folder's lock (`data_lock`) does the same across
    /// processes.
    writing: Mutex<()>,
}

impl Iskillo {
    /// Opens the core over `environment`. Reads nothing and changes nothing
    /// yet; fails if the home folder isn't a folder.
    pub fn new(environment: Environment) -> Result<Iskillo, Error> {
        if !environment.home.is_dir() {
            return Err(Error::HomeNotFound(environment.home));
        }
        Ok(Iskillo {
            environment,
            writing: Mutex::new(()),
        })
    }

    /// The home folder everything is read from and written to.
    pub fn home(&self) -> &Path {
        &self.environment.home
    }

    /// The platform whose Harness paths and link rules apply.
    pub fn platform(&self) -> Platform {
        self.environment.platform
    }

    /// Finds the Harnesses on this machine: whether each is installed, its
    /// version and where its settings live, plus the AI tools iskillo noticed
    /// but doesn't support yet. Reads only; changes nothing.
    pub fn detect_harnesses(&self) -> Detection {
        detect::detect(
            &self.environment.home,
            self.environment.harness_runner.as_ref(),
        )
    }

    /// Where the inventory reads from, with the files in `planned` as they
    /// will be.
    pub(crate) fn inventory_paths<'a>(&'a self, planned: &'a [FileWrite]) -> inventory::Paths<'a> {
        inventory::Paths {
            home: &self.environment.home,
            xdg_state_home: self.environment.xdg_state_home.as_deref(),
            claude_code_system: &self.environment.claude_code_system,
            planned,
        }
    }

    /// Every Skill the Harnesses load in `scope`, grouped by Source, with its
    /// on/off state per Harness. So far: Claude Code and OpenCode Skills at
    /// Global scope, from `npx skills` (Library links and its lock file),
    /// Orchestra, plain folders and Plugins, with every path each Harness
    /// sees a Skill through. Reads only; changes nothing, not even the lock.
    pub fn inventory(&self, scope: Scope) -> Inventory {
        let mut inventory = inventory::build(&self.inventory_paths(&[]), scope);
        inventory.mcp_servers = mcp::build(
            &mcp::Paths {
                home: &self.environment.home,
                claude_code_system: &self.environment.claude_code_system,
            },
            &inventory.harnesses,
            &inventory.scope,
            &mut inventory.problems,
        );
        inventory
    }

    /// Every file and Skills folder the inventory reads, for every Harness,
    /// plus the Library's lock file: what a front end watches so it can read
    /// the inventory again when another tool or a person changes one. Paths
    /// that don't exist yet are listed too; the home itself never is. Reads
    /// nothing.
    pub fn watched_paths(&self) -> Vec<WatchedPath> {
        watch::watched_paths(
            &self.environment.home,
            self.environment.xdg_state_home.as_deref(),
        )
    }

    /// Like [`Iskillo::watched_paths`], for the Project in `project`: Claude
    /// Code's shared and Just-me settings, OpenCode's Project settings files
    /// and each Harness's Project Skills folders. Paths that don't exist yet
    /// are listed too; the Project folder itself never is. Reads nothing
    /// beyond finding the repository root for Claude Code's Just-me file.
    pub fn watched_paths_in(&self, project: &Path) -> Vec<WatchedPath> {
        let project = dunce::canonicalize(project).unwrap_or_else(|_| project.to_path_buf());
        watch::project_paths(&self.environment.home, &project, self.environment.platform)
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
        let now = clock::timestamp(self.environment.clock.now());
        writes::apply(&self.environment.data_dir, now, plan)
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
        let mut plan = writes::plan_undo(&self.environment.data_dir, id)?;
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
}

/// Held for one whole change; see [`Iskillo::start_writing`].
pub(crate) struct Writing<'a> {
    _data: data_lock::DataLock,
    _here: std::sync::MutexGuard<'a, ()>,
}
