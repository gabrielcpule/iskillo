/// Fetches from Sources over the network: catalog search, GitHub metadata and
/// repository downloads all go through here, so tests can answer them locally.
///
/// Implementations must never send user paths or identity, and should send
/// `DO_NOT_TRACK` where a Source supports it.
pub trait SourceClient: Send + Sync {
    /// Fetches the body at `url`.
    fn get(&self, url: &str) -> Result<Vec<u8>, SourceError>;
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SourceError {
    #[error("couldn't reach {url}: {reason}")]
    Unreachable { url: String, reason: String },
    /// The Source answered that there's nothing at `url` (or it's private).
    #[error("nothing found at {url}")]
    NotFound { url: String },
}
