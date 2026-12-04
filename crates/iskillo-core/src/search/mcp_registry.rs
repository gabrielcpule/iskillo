//! The official MCP Registry: `GET /v0.1/servers?search=<query>&version=latest`
//! (see the sources in [`super`]).

use super::{
    CatalogResult, CatalogSearch, CheckTarget, ResultKind, SearchCompatibility, UnsupportedReason,
    check_link, compatibility, encoded, github_repo, outcome,
};
use crate::{Catalog, CatalogOutcome, Harness, SourceClient};
use serde::Deserialize;
use serde_json::Value;

/// The registry answers HTTP 422 to a shorter search.
const LEAST: usize = 3;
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

pub(super) fn search(
    sources: &dyn SourceClient,
    query: &str,
) -> (CatalogSearch, Vec<CatalogResult>) {
    if query.chars().count() < LEAST {
        return (
            CatalogSearch {
                catalog: Catalog::McpRegistry,
                outcome: CatalogOutcome::TooShort { least: LEAST },
            },
            Vec::new(),
        );
    }
    let url = format!(
        "https://registry.modelcontextprotocol.io/v0.1/servers?search={}&version=latest&limit={}",
        encoded(query),
        super::PER_CATALOG
    );
    let found = sources
        .get(&url)
        .map_err(|e| e.to_string())
        .and_then(|body| crate::parse::json_bytes::<Answer>(&body).map_err(String::from))
        .map(|answer| {
            answer
                .servers
                .into_iter()
                .filter(active)
                .map(|record| result(record.server))
                .collect()
        });
    outcome(Catalog::McpRegistry, found)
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
            if transports.iter().any(|t| connects(harness, t)) {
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

/// Whether `harness` connects to a server over `transport`.
fn connects(harness: Harness, transport: &str) -> bool {
    match transport {
        "stdio" | "streamable-http" => true,
        "sse" => harness == Harness::ClaudeCode,
        _ => false,
    }
}
