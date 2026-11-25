//! Explain this from a kept Safety Check: the user's own Harness explains the
//! checked copy in plain words. Its answer is display-only and never touches
//! the Safety Report, which the app doesn't even hold here.

use crate::checks::Checks;
use iskillo_core::{ExplainError, Explanation, Harness, Iskillo};
use serde::Serialize;

/// Why Explain this couldn't answer, as kinds the UI words itself.
#[derive(Debug, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum ExplainFailure {
    /// The check isn't kept any more (or never was): check again.
    UnknownCheck,
    /// No AI tool on this computer can explain.
    NoHarness,
    /// The chosen AI tool isn't on this computer.
    Unavailable {
        harness: Harness,
    },
    /// The chosen AI tool can't run without tools (OpenCode).
    NotOffered {
        harness: Harness,
    },
    TimedOut {
        harness: Harness,
    },
    Failed {
        harness: Harness,
        message: String,
    },
    /// Anything else, such as the core not opening.
    Other {
        message: String,
    },
}

impl From<ExplainError> for ExplainFailure {
    fn from(error: ExplainError) -> Self {
        match error {
            ExplainError::NoHarness => ExplainFailure::NoHarness,
            ExplainError::Unavailable { harness } => ExplainFailure::Unavailable { harness },
            ExplainError::NotOffered { harness } => ExplainFailure::NotOffered { harness },
            ExplainError::TimedOut { harness } => ExplainFailure::TimedOut { harness },
            ExplainError::Failed { harness, reason } => ExplainFailure::Failed {
                harness,
                message: reason,
            },
        }
    }
}

/// The AI tool Explain this would use (`preferred`, or the first found of
/// Claude Code and Codex), for the notice shown before running. Runs only
/// each tool's `--version`.
pub fn explain_harness(
    iskillo: &Iskillo,
    preferred: Option<Harness>,
) -> Result<Harness, ExplainFailure> {
    Ok(iskillo.explain_harness(preferred)?)
}

impl Checks {
    /// Asks an AI tool to explain the copy of check `id`. Blocks until it
    /// answers or runs out of time; call it off the UI thread. The list of
    /// checks isn't held meanwhile.
    pub fn explain(
        &self,
        iskillo: &Iskillo,
        id: &str,
        preferred: Option<Harness>,
    ) -> Result<Explanation, ExplainFailure> {
        let copy = self.copy(id).ok_or(ExplainFailure::UnknownCheck)?;
        Ok(iskillo.explain(&copy, preferred)?)
    }
}
