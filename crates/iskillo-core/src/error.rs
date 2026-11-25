use std::path::PathBuf;

/// Errors from the core's facade.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("home folder not found: {0}")]
    HomeNotFound(PathBuf),
    #[error("couldn't tell where your home folder is")]
    NoHomeFolder,
}
