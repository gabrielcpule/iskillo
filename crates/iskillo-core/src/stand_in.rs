//! Stand-ins for the core's external dependencies, for tests and for driving
//! the core without touching the network or running any program.
//!
//! Each is cheap to clone, and clones share state, so a test can hand one to
//! an [`Environment`](crate::Environment) and keep a handle to inspect it.

use crate::{
    Clock, CommandOutput, ExplainError, ExplainRequest, ExplainRunner, HarnessCommand,
    HarnessRunner, RunError, SourceClient, SourceError,
};
use std::collections::{HashMap, HashSet};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

/// When the stand-in clock says it is now.
pub const NOW: &str = "2026-11-25T00:00:00Z";

/// Sources that answer only the URLs a test gave them and refuse every other
/// one, so no test can reach the network. Records every URL asked for.
#[derive(Debug, Clone, Default)]
pub struct CannedSources {
    answers: HashMap<String, Vec<u8>>,
    not_found: HashSet<String>,
    requested: Arc<Mutex<Vec<String>>>,
}

impl CannedSources {
    /// Sources that answer nothing, as if offline.
    pub fn new() -> Self {
        Self::default()
    }

    /// Answers `url` with `body`.
    pub fn answer(mut self, url: impl Into<String>, body: impl Into<Vec<u8>>) -> Self {
        self.answers.insert(url.into(), body.into());
        self
    }

    /// Answers `url` as a Source does when there's nothing there
    /// ([`SourceError::NotFound`]), rather than as if offline.
    pub fn not_found(mut self, url: impl Into<String>) -> Self {
        self.not_found.insert(url.into());
        self
    }

    /// Answers each `(url, body)` pair, such as a fake repository's answers.
    pub fn answer_all<U: Into<String>, B: Into<Vec<u8>>>(
        self,
        answers: impl IntoIterator<Item = (U, B)>,
    ) -> Self {
        answers
            .into_iter()
            .fold(self, |sources, (url, body)| sources.answer(url, body))
    }

    /// Every URL these Sources (or a clone of them) were asked for, in order,
    /// answered or not.
    pub fn requested(&self) -> Vec<String> {
        self.requested.lock().expect("not poisoned").clone()
    }
}

impl SourceClient for CannedSources {
    fn get(&self, url: &str) -> Result<Vec<u8>, SourceError> {
        self.requested
            .lock()
            .expect("not poisoned")
            .push(url.to_string());
        if self.not_found.contains(url) {
            return Err(SourceError::NotFound {
                url: url.to_string(),
            });
        }
        self.answers
            .get(url)
            .cloned()
            .ok_or_else(|| SourceError::Unreachable {
                url: url.to_string(),
                reason: "no canned answer for this URL".to_string(),
            })
    }
}

/// A Harness command runner that runs nothing. It answers the commands a test
/// scripted, treats every other program as not installed, and records every
/// command it was asked to run.
#[derive(Debug, Clone, Default)]
pub struct ScriptedHarnessRunner {
    script: Vec<(HarnessCommand, CommandOutput)>,
    any: Vec<(String, CommandOutput)>,
    commands_run: Arc<Mutex<Vec<HarnessCommand>>>,
}

impl ScriptedHarnessRunner {
    /// A runner for a machine with no Harness command lines installed.
    pub fn new() -> Self {
        Self::default()
    }

    /// Answers `command` with `output`.
    pub fn on(mut self, command: HarnessCommand, output: CommandOutput) -> Self {
        self.script.push((command, output));
        self
    }

    /// Answers every other command line of `program` with `output`, whatever
    /// its arguments, folder or input. Exact commands from [`on`](Self::on)
    /// are answered first.
    pub fn on_any(mut self, program: impl Into<String>, output: CommandOutput) -> Self {
        self.any.push((program.into(), output));
        self
    }

    /// Every command this runner (or a clone of it) was asked to run, in order.
    pub fn commands_run(&self) -> Vec<HarnessCommand> {
        self.commands_run.lock().expect("not poisoned").clone()
    }
}

impl HarnessRunner for ScriptedHarnessRunner {
    fn run(&self, command: &HarnessCommand) -> Result<CommandOutput, RunError> {
        self.commands_run
            .lock()
            .expect("not poisoned")
            .push(command.clone());
        self.script
            .iter()
            .find(|(scripted, _)| scripted == command)
            .map(|(_, output)| output)
            .or_else(|| {
                self.any
                    .iter()
                    .find(|(program, _)| *program == command.program)
                    .map(|(_, output)| output)
            })
            .cloned()
            .ok_or_else(|| RunError::NotFound {
                program: command.program.clone(),
            })
    }
}

/// An Explain-this runner with a fixed answer.
#[derive(Debug, Clone)]
pub struct CannedExplainRunner {
    answer: Option<String>,
}

impl CannedExplainRunner {
    /// Every Harness explains with `text`.
    pub fn answering(text: impl Into<String>) -> Self {
        CannedExplainRunner {
            answer: Some(text.into()),
        }
    }

    /// Explain this is unavailable in every Harness.
    pub fn unavailable() -> Self {
        CannedExplainRunner { answer: None }
    }
}

impl ExplainRunner for CannedExplainRunner {
    fn explain(&self, request: &ExplainRequest) -> Result<String, ExplainError> {
        self.answer.clone().ok_or(ExplainError::Unavailable {
            harness: request.harness,
        })
    }
}

/// A clock stopped at one moment.
#[derive(Debug, Clone, Copy)]
pub struct FixedClock {
    now: SystemTime,
}

impl FixedClock {
    /// Stopped at `timestamp`, such as `2026-11-25T00:00:00Z`.
    ///
    /// # Panics
    ///
    /// If `timestamp` isn't an RFC 3339 time after 1970.
    pub fn at(timestamp: &str) -> FixedClock {
        let seconds = crate::clock::parse_timestamp(timestamp)
            .filter(|s| *s >= 0)
            .unwrap_or_else(|| panic!("not a timestamp after 1970: {timestamp:?}"));
        FixedClock {
            now: UNIX_EPOCH + Duration::from_secs(seconds as u64),
        }
    }
}

impl Clock for FixedClock {
    fn now(&self) -> SystemTime {
        self.now
    }
}
