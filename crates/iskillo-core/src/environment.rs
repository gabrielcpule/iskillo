use crate::stand_in::{CannedExplainRunner, CannedSources, FixedClock, ScriptedHarnessRunner};
use crate::{
    Clock, Error, ExplainRunner, HarnessExplainRunner, HarnessRunner, HttpSources,
    ProcessHarnessRunner, SourceClient, SystemClock,
};
use std::path::{Path, PathBuf};

/// Everything the core needs from the world outside the process.
///
/// Fields are public so tests can swap one dependency and keep the rest:
/// `Environment { sources: Box::new(my_sources), ..Environment::stand_in(home) }`.
pub struct Environment {
    /// The user's home folder. Every Harness path is resolved from it.
    pub home: PathBuf,
    /// Which OS's paths and link rules apply.
    pub platform: Platform,
    /// Fetches from Sources on the network (catalogs, GitHub).
    pub sources: Box<dyn SourceClient>,
    /// Runs Harness command lines, such as `claude plugin`.
    pub harness_runner: Box<dyn HarnessRunner>,
    /// Asks the user's own Harness to explain an Item (Explain this).
    pub explain_runner: Box<dyn ExplainRunner>,
    /// What time it is, for ages such as "created 3 weeks ago".
    pub clock: Box<dyn Clock>,
    /// `$XDG_STATE_HOME`, when set. `npx skills` keeps its lock file there
    /// (`skills/.skill-lock.json`) instead of in `~/.agents`.
    pub xdg_state_home: Option<PathBuf>,
    /// iskillo's own data folder, for extras only (ADR 0004): settings,
    /// backups, Activity and the like. Never anything a Harness needs.
    pub data_folder: PathBuf,
}

impl Environment {
    /// An environment over `home` on the current platform, with stand-ins that
    /// never leave the process: no Source answers, no Harness command line is
    /// installed, Explain this is unavailable, and the clock is stopped at
    /// [`stand_in::NOW`](crate::stand_in::NOW), `$XDG_STATE_HOME` is unset,
    /// and iskillo's data folder is `.local/share/iskillo` inside `home`.
    /// Swap fields to script them.
    pub fn stand_in(home: impl AsRef<Path>) -> Environment {
        Environment {
            home: home.as_ref().to_path_buf(),
            data_folder: home.as_ref().join(".local/share/iskillo"),
            platform: Platform::current(),
            sources: Box::new(CannedSources::new()),
            harness_runner: Box::new(ScriptedHarnessRunner::new()),
            explain_runner: Box::new(CannedExplainRunner::unavailable()),
            clock: Box::new(FixedClock::at(crate::stand_in::NOW)),
            xdg_state_home: None,
        }
    }
}

impl Environment {
    /// The real environment: the user's home folder, the current platform,
    /// Sources over HTTPS, Harness command lines run as processes (with a
    /// time limit), Explain this through the Harness's own command line
    /// (read-only, no tools), the computer's clock, and iskillo's data folder
    /// in the OS's app-data folder (`~/.local/share/iskillo`,
    /// `~/Library/Application Support/iskillo`, `%APPDATA%\iskillo`).
    pub fn for_this_machine() -> Result<Environment, Error> {
        // Not deprecated in practice since Rust 1.85, which fixed it on
        // Windows; the allow keeps older toolchains quiet.
        #[allow(deprecated)]
        let home = std::env::home_dir().ok_or_else(|| Error::HomeNotFound(PathBuf::new()))?;
        let data_folder = dirs::data_dir()
            .unwrap_or_else(|| home.join(".local/share"))
            .join("iskillo");
        Ok(Environment {
            home,
            data_folder,
            platform: Platform::current(),
            sources: Box::new(HttpSources::new()),
            harness_runner: Box::new(ProcessHarnessRunner::default()),
            explain_runner: Box::new(HarnessExplainRunner::for_this_machine()),
            clock: Box::new(SystemClock),
            xdg_state_home: std::env::var_os("XDG_STATE_HOME")
                .filter(|value| !value.is_empty())
                .map(PathBuf::from),
        })
    }
}

/// The desktop OSes iskillo runs on.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Platform {
    Linux,
    MacOs,
    Windows,
}

impl Platform {
    /// The platform this build runs on.
    pub fn current() -> Platform {
        if cfg!(target_os = "windows") {
            Platform::Windows
        } else if cfg!(target_os = "macos") {
            Platform::MacOs
        } else {
            Platform::Linux
        }
    }
}
