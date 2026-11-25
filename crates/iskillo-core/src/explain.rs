use crate::Harness;
use std::path::PathBuf;

/// Runs Explain this: asks the user's own Harness, headless, read-only and with
/// no tools, to explain a fetched Item in plain words. Its answer is shown
/// apart from the Findings and can never remove or downgrade one.
pub trait ExplainRunner: Send + Sync {
    fn explain(&self, request: &ExplainRequest) -> Result<String, ExplainError>;
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ExplainRequest {
    /// The Harness asked to explain.
    pub harness: Harness,
    /// The fetched copy of the Item, as checked by the Safety Check.
    pub item_folder: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ExplainError {
    #[error("Explain this isn't available in {harness}")]
    Unavailable { harness: Harness },
}
