//! Turning a Plugin on or off with its Harness's own switch.

/// Why a Plugin's Turn on / Turn off couldn't be planned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginTurnError {
    #[error("there's no plugin {0}")]
    NotFound(String),
}
