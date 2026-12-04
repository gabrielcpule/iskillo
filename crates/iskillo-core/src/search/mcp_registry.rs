//! The official MCP Registry: `GET /v0.1/servers?search=<query>&version=latest`
//! (see the sources in [`super`]).

use super::{
    CatalogResult, CheckTarget, NotCheckedReason, ResultKind, SearchCompatibility,
    UnsupportedReason, check_link, compatibility, encoded, github_repo,
};
use crate::{Catalog, Harness, SourceClient};
use serde::Deserialize;
use serde_json::Value;

/// The registry answers HTTP 422 to a shorter search.
pub(super) const LEAST: usize = 3;
/// The key of the registry's own metadata in `_meta`.
const OFFICIAL: &str = "io.modelcontextprotocol.registry/official";

#[derive(Deserialize)]
struct Answer {
    servers: Vec<Record>,
}

#[derive(Deserialize)]
struct Record {
    server: Server,
    #[serde(rename = "_meta", default)]
    meta: Value,
}

#[derive(Deserialize)]
struct Server {
    name: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: Option<String>,
    #[serde(default)]
    repository: Option<Repository>,
    #[serde(default)]
    packages: Vec<Package>,
    #[serde(default)]
    remotes: Vec<Transport>,
}

#[derive(Deserialize)]
struct Repository {
    #[serde(default)]
    url: String,
    #[serde(default)]
    subfolder: Option<String>,
}

#[derive(Deserialize)]
struct Package {
    #[serde(default)]
    transport: Option<Transport>,
}

#[derive(Deserialize)]
struct Transport {
    #[serde(rename = "type", default)]
    kind: String,
}

/// Whether the registry would refuse `query` as too short.
pub(super) fn too_short(query: &str) -> bool {
    query.chars().count() < LEAST
}

pub(super) fn search(
    sources: &dyn SourceClient,
    query: &str,
) -> Result<Vec<CatalogResult>, String> {
    let url = format!(
        "https://registry.modelcontextprotocol.io/v0.1/servers?search={}&version=latest&limit={}",
        encoded(query),
        super::PER_CATALOG
    );
    super::fetch_json::<Answer>(sources, &url).map(|answer| {
        answer
            .servers
            .into_iter()
            .filter(active)
            .map(|record| result(record.server))
            .collect()
    })
}

/// A deprecated latest version still comes back; only active ones are shown.
fn active(record: &Record) -> bool {
    record
        .meta
        .get(OFFICIAL)
        .and_then(|official| official.get("status"))
        .and_then(Value::as_str)
        .is_none_or(|status| status == "active")
}

fn result(server: Server) -> CatalogResult {
    let transports: Vec<&str> = server
        .packages
        .iter()
        .filter_map(|p| p.transport.as_ref())
        .chain(&server.remotes)
        .map(|t| t.kind.as_str())
        .collect();
    let check = server
        .repository
        .as_ref()
        .and_then(|r| Some((github_repo(&r.url)?, r.subfolder.as_deref())))
        .map(|(repo, folder)| check_link(&repo, None, folder))
        .unwrap_or(CheckTarget::NotOnGitHub);
    let short = server
        .name
        .rsplit_once('/')
        .map_or(server.name.as_str(), |(_, short)| short)
        .to_owned();
    CatalogResult {
        kind: ResultKind::McpServer,
        name: server
            .title
            .filter(|t| !t.trim().is_empty())
            .unwrap_or(short),
        description: server.description,
        catalog: Catalog::McpRegistry,
        from: Some(server.name),
        installs: None,
        compatibility: compatibility(|harness| {
            if !transports.iter().any(|t| KNOWN.contains(t)) {
                // No way to run it that iskillo knows: nothing was checked.
                SearchCompatibility::NotChecked {
                    reason: NotCheckedReason::UnknownTransport,
                }
            } else if transports.iter().any(|t| connects(harness, t)) {
                SearchCompatibility::Works
            } else {
                SearchCompatibility::Unsupported {
                    reason: UnsupportedReason::CannotConnect,
                }
            }
        }),
        check,
    }
}

/// The transports [`connects`] knows.
const KNOWN: [&str; 3] = ["stdio", "streamable-http", "sse"];

/// Whether `harness` connects to a server over `transport`.
fn connects(harness: Harness, transport: &str) -> bool {
    match transport {
        "stdio" | "streamable-http" => true,
        "sse" => harness == Harness::ClaudeCode,
        _ => false,
    }
}
