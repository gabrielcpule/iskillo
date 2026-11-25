//! iskillo's domain logic.
//!
//! Everything goes through one facade, [`Iskillo`], opened over an
//! [`Environment`]: the home folder, the platform, and the three things outside
//! the process iskillo talks to (Sources on the network, Harness command lines,
//! and the Explain-this runner). Front ends (the Tauri app, the `iskillo` CLI)
//! are thin wrappers over the facade. Tests open it over a fake home with the
//! [`stand_in`] implementations.

mod clock;
mod detect;
mod environment;
mod error;
mod explain;
mod harness;
mod harness_runner;
mod http;
pub mod inventory;
mod library;
mod process_runner;
pub mod safety;
mod settings;
mod source;
pub mod stand_in;

pub use clock::{Clock, SystemClock};
pub use detect::{DetectedHarness, Detection, ShownPath, UnsupportedTool};
pub use environment::{Environment, Platform};
pub use error::Error;
pub use explain::{
    EXPLAIN_HARNESSES, EXPLAIN_TIME_LIMIT, ExplainError, ExplainRequest, ExplainRunner,
    Explanation, HarnessExplainRunner,
};
pub use harness::Harness;
pub use harness_runner::{CommandOutput, HarnessCommand, HarnessRunner, RunError};
pub use http::HttpSources;
pub use inventory::{Inventory, Scope};
pub use process_runner::ProcessHarnessRunner;
pub use safety::{CheckError, CheckedCopy, SafetyCheck, SafetyReport};
pub use settings::{LoadedSettings, SETTINGS_FILE, Settings, SettingsError, SettingsProblem};
pub use source::{ALLOWED_HOSTS, SourceClient, SourceError, is_allowed};

use std::path::Path;

/// The version of iskillo, shared by every front end.
pub const VERSION: &str = env!("CARGO_PKG_VERSION");

/// The core's facade. Every operation a front end offers is a method here.
pub struct Iskillo {
    environment: Environment,
}

impl Iskillo {
    /// Opens the core over `environment`. Reads nothing and changes nothing
    /// yet; fails if the home folder isn't a folder.
    pub fn new(environment: Environment) -> Result<Iskillo, Error> {
        if !environment.home.is_dir() {
            return Err(Error::HomeNotFound(environment.home));
        }
        Ok(Iskillo { environment })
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

    /// Every Skill the Harnesses load in `scope`, grouped by Source, with its
    /// on/off state per Harness. So far: Claude Code Skills at Global scope,
    /// from `npx skills` (Library links and its lock file), Orchestra, plain
    /// folders and Plugins. Reads only; changes nothing, not even the lock.
    pub fn inventory(&self, scope: Scope) -> Inventory {
        inventory::build(
            &inventory::Paths {
                home: &self.environment.home,
                xdg_state_home: self.environment.xdg_state_home.as_deref(),
            },
            scope,
        )
    }
}
