use serde::{Deserialize, Serialize};
use std::fmt;

/// An AI coding tool iskillo manages.
///
/// Serialized as the short ids the UI uses: `claude`, `codex`, `opencode`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Harness {
    #[serde(rename = "claude")]
    ClaudeCode,
    Codex,
    OpenCode,
}

impl fmt::Display for Harness {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Harness::ClaudeCode => "Claude Code",
            Harness::Codex => "Codex",
            Harness::OpenCode => "OpenCode",
        })
    }
}
