use crate::stand_in::{CannedExplainRunner, CannedSources, FixedClock, ScriptedHarnessRunner};
use crate::{Clock, ExplainRunner, HarnessRunner, SourceClient};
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
}

impl Environment {
    /// An environment over `home` on the current platform, with stand-ins that
    /// never leave the process: no Source answers, no Harness command line is
    /// installed, Explain this is unavailable, and the clock is stopped at
    /// [`stand_in::NOW`](crate::stand_in::NOW). Swap fields to script them.
    pub fn stand_in(home: impl AsRef<Path>) -> Environment {
        Environment {
            home: home.as_ref().to_path_buf(),
            platform: Platform::current(),
            sources: Box::new(CannedSources::new()),
            harness_runner: Box::new(ScriptedHarnessRunner::new()),
            explain_runner: Box::new(CannedExplainRunner::unavailable()),
            clock: Box::new(FixedClock::at(crate::stand_in::NOW)),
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
