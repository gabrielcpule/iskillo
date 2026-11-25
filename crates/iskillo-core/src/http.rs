//! The real Source client: plain HTTPS GETs over rustls.

use crate::{SourceClient, SourceError, VERSION};
use std::time::Duration;

/// Refuse bodies bigger than this (a repository tarball is the largest).
const MAX_BODY_BYTES: u64 = 300 * 1024 * 1024;

/// Fetches Sources over HTTPS. Sends only what each Source needs: an
/// `iskillo/<version>` user agent, `DNT: 1`, and the GitHub API's media type.
/// Never user paths or identity. Refuses, before connecting, any address
/// that isn't on one of the [`ALLOWED_HOSTS`](crate::ALLOWED_HOSTS).
pub struct HttpSources {
    agent: ureq::Agent,
}

impl HttpSources {
    pub fn new() -> HttpSources {
        let agent = ureq::Agent::config_builder()
            .https_only(true)
            .http_status_as_error(false)
            .timeout_connect(Some(Duration::from_secs(15)))
            .timeout_global(Some(Duration::from_secs(180)))
            .user_agent(format!("iskillo/{VERSION}"))
            .build()
            .into();
        HttpSources { agent }
    }
}

impl Default for HttpSources {
    fn default() -> Self {
        HttpSources::new()
    }
}

impl SourceClient for HttpSources {
    fn get(&self, url: &str) -> Result<Vec<u8>, SourceError> {
        if !crate::source::is_allowed(url) {
            return Err(SourceError::NotAllowed {
                url: url.to_string(),
            });
        }
        let unreachable = |reason: String| SourceError::Unreachable {
            url: url.to_string(),
            reason,
        };
        let mut request = self.agent.get(url).header("DNT", "1");
        if url.starts_with("https://api.github.com/") {
            request = request
                .header("Accept", "application/vnd.github+json")
                .header("X-GitHub-Api-Version", "2022-11-28");
        }
        let mut response = request.call().map_err(|e| unreachable(e.to_string()))?;
        let status = response.status().as_u16();
        match status {
            200..=299 => response
                .body_mut()
                .with_config()
                .limit(MAX_BODY_BYTES)
                .read_to_vec()
                .map_err(|e| unreachable(e.to_string())),
            404 => Err(SourceError::NotFound {
                url: url.to_string(),
            }),
            403 | 429
                if response
                    .headers()
                    .get("x-ratelimit-remaining")
                    .is_some_and(|v| v == "0") =>
            {
                Err(unreachable(
                    "GitHub's limit for requests without an account was reached; try again in an hour"
                        .to_string(),
                ))
            }
            _ => Err(unreachable(format!("HTTP {status}"))),
        }
    }
}
