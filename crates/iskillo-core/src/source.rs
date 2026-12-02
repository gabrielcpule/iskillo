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
    /// `url` isn't on one of the [`ALLOWED_HOSTS`], so it wasn't fetched.
    #[error("iskillo doesn't fetch from {url}: it only talks to the Sources it reads")]
    NotAllowed { url: String },
}

/// The only hosts iskillo fetches from: GitHub (repositories, their
/// metadata and marketplaces kept on GitHub), skills.sh and the official MCP
/// Registry. There is no telemetry host. A Source on any other host (such as
/// a marketplace a user added from elsewhere) must be added here on purpose.
///
/// The app's own update check goes to `github.com` (GitHub Releases) through
/// the Tauri updater, not through a [`SourceClient`].
pub const ALLOWED_HOSTS: [&str; 6] = [
    "github.com",
    "api.github.com",
    "codeload.github.com",
    "raw.githubusercontent.com",
    "skills.sh",
    "registry.modelcontextprotocol.io",
];

/// Whether `url` is an `https://` address on one of the [`ALLOWED_HOSTS`],
/// with no user name or port in it.
pub fn is_allowed(url: &str) -> bool {
    let Some(rest) = url.strip_prefix("https://") else {
        return false;
    };
    let authority = rest.split(['/', '?', '#']).next().unwrap_or_default();
    !authority.contains(['@', ':'])
        && ALLOWED_HOSTS
            .iter()
            .any(|host| host.eq_ignore_ascii_case(authority))
}
