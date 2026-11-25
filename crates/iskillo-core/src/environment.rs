use crate::stand_in::{CannedExplainRunner, CannedSources, ScriptedHarnessRunner};
use crate::{Error, ExplainRunner, HarnessRunner, ProcessHarnessRunner, SourceClient};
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
}

impl Environment {
    /// The real machine: the user's home folder, this platform, and Harness
    /// command lines run as processes (with a time limit).
    ///
    /// Sources and Explain this have no real implementation yet, so they stay
    /// stand-ins: offline, and unavailable.
    pub fn for_this_machine() -> Result<Environment, Error> {
        let home = std::env::home_dir().ok_or(Error::NoHomeFolder)?;
        Ok(Environment {
            harness_runner: Box::new(ProcessHarnessRunner::default()),
            ..Environment::stand_in(home)
        })
    }

    /// An environment over `home` on the current platform, with stand-ins that
    /// never leave the process: no Source answers, no Harness command line is
    /// installed and Explain this is unavailable. Swap fields to script them.
    pub fn stand_in(home: impl AsRef<Path>) -> Environment {
        Environment {
            home: home.as_ref().to_path_buf(),
            platform: Platform::current(),
            sources: Box::new(CannedSources::new()),
            harness_runner: Box::new(ScriptedHarnessRunner::new()),
            explain_runner: Box::new(CannedExplainRunner::unavailable()),
        }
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
