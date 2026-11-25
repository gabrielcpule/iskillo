//! Source signals ("Who made it"): GitHub metadata and the MCP Registry
//! listing. Every request goes through the Source client; only the
//! repository's own metadata is required, the rest is "Unknown" if it can't
//! be fetched.

use super::fetch::{Fetched, get_json};
use super::link::GitHubLink;
use super::report::{OwnerSignal, RegistryListing, SignalRow, SourceSignals};
use crate::SourceClient;
use crate::clock::parse_timestamp;
use serde::Deserialize;
use serde_json::Value;
use std::sync::OnceLock;

/// GitHub returns at most this many contributors per page; a full page
/// reads as "100+".
const CONTRIBUTORS_PAGE: usize = 100;

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Thresholds {
    new_repository_days: i64,
    few_stars: u64,
    new_owner_days: i64,
    stale_days: i64,
}

fn thresholds() -> &'static Thresholds {
    static THRESHOLDS: OnceLock<Thresholds> = OnceLock::new();
    THRESHOLDS.get_or_init(|| {
        toml::from_str(include_str!("../../rules/safety/signals.toml"))
            .unwrap_or_else(|e| panic!("built-in rules/safety/signals.toml: {e}"))
    })
}

#[derive(Debug, Deserialize)]
struct UserMeta {
    #[serde(rename = "type", default)]
    kind: Option<String>,
    #[serde(default)]
    created_at: Option<String>,
}

pub(crate) fn read(
    sources: &dyn SourceClient,
    link: &GitHubLink,
    fetched: &Fetched,
    has_mcp_servers: bool,
    license_file: Option<&str>,
    now: i64,
) -> SourceSignals {
    let meta = &fetched.meta;
    let api = format!("https://api.github.com/repos/{}/{}", link.owner, link.repo);
    let age = |timestamp: Option<&str>| {
        timestamp
            .and_then(parse_timestamp)
            .map(|t| (now - t).max(0) / 86_400)
    };

    let contributors: Option<Vec<Value>> =
        get_json(sources, &format!("{api}/contributors?per_page=100&anon=1")).ok();
    let contributors_capped = contributors
        .as_ref()
        .is_some_and(|c| c.len() >= CONTRIBUTORS_PAGE);
    let contributors = contributors.map(|c| c.len() as u64);

    let user: Option<UserMeta> = get_json(
        sources,
        &format!("https://api.github.com/users/{}", meta.owner.login),
    )
    .ok();
    let organization = user
        .as_ref()
        .and_then(|u| u.kind.as_deref())
        .or(meta.owner.kind.as_deref())
        == Some("Organization");
    let owner = OwnerSignal {
        login: meta.owner.login.clone(),
        organization,
        created: user.as_ref().and_then(|u| u.created_at.clone()),
        age_days: age(user.as_ref().and_then(|u| u.created_at.as_deref())),
    };

    let last_change = fetched
        .commit
        .commit
        .committer
        .as_ref()
        .and_then(|c| c.date.clone());
    let license = meta
        .license
        .as_ref()
        .and_then(|l| {
            l.spdx_id
                .clone()
                .filter(|id| id != "NOASSERTION")
                .or_else(|| l.name.clone())
        })
        .or_else(|| license_file.map(|name| format!("{name} file")));
    let mcp_registry = has_mcp_servers.then(|| registry(sources, link));

    let mut signals = SourceSignals {
        repository_created: meta.created_at.clone(),
        repository_age_days: age(meta.created_at.as_deref()),
        stars: meta.stargazers_count,
        contributors,
        contributors_capped,
        last_change_days: age(last_change.as_deref()),
        last_change,
        license,
        owner,
        mcp_registry,
        rows: Vec::new(),
        reading: String::new(),
    };
    signals.rows = rows(&signals);
    signals.reading = reading(&signals);
    signals
}

/// Whether the official MCP Registry lists a server from this repository.
fn registry(sources: &dyn SourceClient, link: &GitHubLink) -> RegistryListing {
    let url = format!(
        "https://registry.modelcontextprotocol.io/v0/servers?search={}",
        link.repo
    );
    let Ok(answer) = get_json::<Value>(sources, &url) else {
        return RegistryListing::Unknown;
    };
    let wanted = normalize(&format!("github.com/{}/{}", link.owner, link.repo));
    let servers = answer
        .get("servers")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default();
    servers
        .iter()
        // Newer answers wrap each server as { "server": {...}, "_meta": {...} }.
        .map(|entry| entry.get("server").unwrap_or(entry))
        .find(|server| {
            server
                .get("repository")
                .and_then(|r| r.get("url"))
                .and_then(Value::as_str)
                .is_some_and(|url| normalize(url) == wanted)
        })
        .and_then(|server| server.get("name").and_then(Value::as_str))
        .map(|name| RegistryListing::Listed {
            name: name.to_string(),
        })
        .unwrap_or(RegistryListing::NotListed)
}

fn normalize(url: &str) -> String {
    let url = url.trim().to_lowercase();
    let url = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .unwrap_or(&url);
    let url = url.strip_prefix("www.").unwrap_or(url);
    let url = url.trim_end_matches('/');
    url.strip_suffix(".git").unwrap_or(url).to_string()
}

fn rows(s: &SourceSignals) -> Vec<SignalRow> {
    let t = thresholds();
    let unknown = || "Unknown".to_string();
    let row = |label: &str, value: String, flagged: bool| SignalRow {
        label: label.to_string(),
        value,
        flagged,
    };
    let mut rows = vec![
        row(
            "Repository age",
            s.repository_age_days.map(duration).unwrap_or_else(unknown),
            s.repository_age_days
                .is_some_and(|d| d < t.new_repository_days),
        ),
        row(
            "Stars",
            s.stars.map(thousands).unwrap_or_else(unknown),
            s.stars.is_some_and(|n| n < t.few_stars),
        ),
        row(
            "Contributors",
            match s.contributors {
                Some(n) if s.contributors_capped => format!("{n}+"),
                Some(n) => n.to_string(),
                None => unknown(),
            },
            false,
        ),
        row(
            "Last change",
            s.last_change_days
                .map(|d| {
                    if d == 0 {
                        "Today".to_string()
                    } else {
                        format!("{} ago", duration(d))
                    }
                })
                .unwrap_or_else(unknown),
            s.last_change_days.is_some_and(|d| d > t.stale_days),
        ),
        row(
            "License",
            s.license.clone().unwrap_or_else(|| "None".to_string()),
            s.license.is_none(),
        ),
        row(
            "Owner account",
            match (s.owner.age_days, s.owner.organization) {
                (Some(d), true) => format!("Organization, created {} ago", duration(d)),
                (Some(d), false) => format!("Created {} ago", duration(d)),
                (None, _) => unknown(),
            },
            s.owner.age_days.is_some_and(|d| d < t.new_owner_days),
        ),
    ];
    if let Some(listing) = &s.mcp_registry {
        rows.push(row(
            "MCP Registry",
            match listing {
                RegistryListing::Listed { name } => format!("Listed as {name}"),
                RegistryListing::NotListed => "Not listed".to_string(),
                RegistryListing::Unknown => unknown(),
            },
            false,
        ));
    }
    rows
}

/// The one-line plain reading of the signals.
fn reading(s: &SourceSignals) -> String {
    let t = thresholds();
    let mut concerns = Vec::new();
    if s.repository_age_days
        .is_some_and(|d| d < t.new_repository_days)
    {
        concerns.push("a new repository");
    }
    if s.stars.is_some_and(|n| n < t.few_stars) {
        concerns.push("few stars");
    }
    if s.last_change_days.is_some_and(|d| d > t.stale_days) {
        concerns.push("no changes for years");
    }
    if s.license.is_none() {
        concerns.push("no license");
    }
    if s.owner.age_days.is_some_and(|d| d < t.new_owner_days) {
        concerns.push("a new owner account");
    }
    match concerns.as_slice() {
        [] => format!(
            "An established project{}, with a clear license.",
            if s.owner.organization {
                " from an organization"
            } else {
                ""
            }
        ),
        [one] => format!("Mostly established, but {one}."),
        [first @ .., last] => format!("Little track record: {} and {last}.", first.join(", ")),
    }
}

/// "9 days", "3 weeks", "12 months", "2 years".
fn duration(days: i64) -> String {
    let (n, unit) = match days {
        ..14 => (days, "day"),
        14..60 => (days / 7, "week"),
        60..730 => (days / 30, "month"),
        _ => (days / 365, "year"),
    };
    if n == 1 {
        format!("1 {unit}")
    } else {
        format!("{n} {unit}s")
    }
}

/// "18,400"
fn thousands(n: u64) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(c);
    }
    out
}
