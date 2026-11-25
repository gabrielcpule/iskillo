//! iskillo's domain logic.
//!
//! Everything goes through one facade, [`Iskillo`], opened over an
//! [`Environment`]: the home folder, the platform, and the three things outside
//! the process iskillo talks to (Sources on the network, Harness command lines,
//! and the Explain-this runner). Front ends (the Tauri app, the `iskillo` CLI)
//! are thin wrappers over the facade. Tests open it over a fake home with the
//! [`stand_in`] implementations.

mod clock;
mod environment;
mod error;
mod explain;
mod harness;
mod harness_runner;
mod http;
pub mod safety;
mod source;
pub mod stand_in;

pub use clock::{Clock, SystemClock};
pub use environment::{Environment, Platform};
pub use error::Error;
pub use explain::{ExplainError, ExplainRequest, ExplainRunner};
pub use harness::Harness;
pub use harness_runner::{CommandOutput, HarnessCommand, HarnessRunner, RunError};
pub use http::HttpSources;
pub use safety::{CheckError, CheckedCopy, SafetyCheck, SafetyReport};
pub use source::{SourceClient, SourceError};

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
}
