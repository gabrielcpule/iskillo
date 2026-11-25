//! Stand-ins for the core's external dependencies, for tests and for driving
//! the core without touching the network or running any program.

use crate::{
    CommandOutput, ExplainError, ExplainRequest, ExplainRunner, HarnessCommand, HarnessRunner,
    RunError, SourceClient, SourceError,
};

/// Sources that answer only what a test gave them, and refuse every other URL,
/// so no test can reach the network.
#[derive(Debug, Clone, Default)]
pub struct CannedSources {}

impl CannedSources {
    pub fn new() -> Self {
        Self::default()
    }
}

impl SourceClient for CannedSources {
    fn get(&self, url: &str) -> Result<Vec<u8>, SourceError> {
        Err(SourceError::Unreachable {
            url: url.to_string(),
            reason: "no canned answer for this URL".to_string(),
        })
    }
}

/// A Harness command runner that runs nothing.
#[derive(Debug, Clone, Default)]
pub struct ScriptedHarnessRunner {}

impl ScriptedHarnessRunner {
    pub fn new() -> Self {
        Self::default()
    }
}

impl HarnessRunner for ScriptedHarnessRunner {
    fn run(&self, command: &HarnessCommand) -> Result<CommandOutput, RunError> {
        Err(RunError::NotFound {
            program: command.program.clone(),
        })
    }
}

/// An Explain-this runner with a fixed answer.
#[derive(Debug, Clone)]
pub struct CannedExplainRunner {}

impl CannedExplainRunner {
    /// Explain this is unavailable in every Harness.
    pub fn unavailable() -> Self {
        CannedExplainRunner {}
    }
}

impl ExplainRunner for CannedExplainRunner {
    fn explain(&self, request: &ExplainRequest) -> Result<String, ExplainError> {
        Err(ExplainError::Unavailable {
            harness: request.harness,
        })
    }
}
