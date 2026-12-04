//! Search and add: one search across every catalog, or a pasted GitHub link.
//!
//! [`Iskillo::search`] asks the catalogs at once and returns what each found,
//! with each catalog's own outcome, so one that fails or can't answer never
//! hides the others. Every result says what it is (a Skill, an MCP Server or
//! a Plugin), where it comes from, a basic per-Harness Compatibility, and
//! what its Safety Check would fetch (a GitHub link), or that it isn't on
//! GitHub and can't be checked yet. Nothing is installed or run here; a
//! result leads into [`Iskillo::check_source`].
//!
//! ## The catalogs, and where each was verified (December 2026)
//!
//! - **skills.sh**: `GET https://skills.sh/api/search?q=<query>`, answering
//!   `{ "skills": [{ "id": "<owner>/<repo>/<skill>", "source":
//!   "<owner>/<repo>", "name", "installs" }] }`. The endpoint has no
//!   published reference; its client is vercel-labs/skills, the CLI that owns
//!   skills.sh (`fetchSearchMatches` in `src/sources/search.ts`, commit
//!   48b26c6), which also builds `owner/repo` from the id when `source` is
//!   empty. That CLI's only telemetry is a separate call to
//!   `skills.sh/tele/t`, the one `DO_NOT_TRACK` switches off
//!   (`src/utils/telemetry.ts`); iskillo never makes it.
//! - **The official MCP Registry**: `GET
//!   https://registry.modelcontextprotocol.io/v0.1/servers?search=<query>&version=latest&limit=30`
//!   (modelcontextprotocol/registry, `docs/reference/api/official-registry-api.md`
//!   and `openapi.yaml`, commit 0a04a16): `search` is a case-insensitive
//!   substring of server names and must be at least three characters (HTTP
//!   422 otherwise, so iskillo doesn't ask); `version=latest` keeps one record
//!   per server; a deprecated latest version still comes back, so only
//!   `_meta["io.modelcontextprotocol.registry/official"].status == "active"`
//!   is shown. Each `server` is a `server.json`
//!   (`docs/reference/server-json/generic-server-json.md`): `name`, `title`,
//!   `description`, `repository { url, source, subfolder }`,
//!   `packages[].transport.type` and `remotes[].type`.
//! - **Claude Code marketplaces**: `.claude-plugin/marketplace.json`, `{ name,
//!   plugins: [{ name, source, description, category, tags, keywords }] }`,
//!   where `source` is a path from the marketplace root (`./plugins/x`) or an
//!   object of type `github` (`repo`, `ref`, `sha`), `url` (a git URL),
//!   `git-subdir` (`url` or `owner/repo`, `path`), `npm`, `archive` or
//!   `command` (<https://code.claude.com/docs/en/plugins/marketplace-reference>).
//!   The user's are listed in `~/.claude/plugins/known_marketplaces.json`
//!   with their `source` and the `installLocation` of the copy Claude Code
//!   keeps (<https://code.claude.com/docs/en/plugins/loading>). Anthropic's
//!   official one is `claude-plugins-official` in
//!   `anthropics/claude-plugins-official`, which Claude Code adds by itself
//!   (<https://code.claude.com/docs/en/plugins/anthropic-marketplaces>).
//! - **Codex marketplaces** (openai/codex `main`, commit 5364d3a,
//!   `codex-rs/core-plugins/src`): the user's are `[marketplaces.<name>]` in
//!   `~/.codex/config.toml` with `source_type` and `source`; Codex keeps each
//!   copy in `~/.codex/.tmp/marketplaces/<name>`, or reads a `local` one in
//!   place (`installed_marketplaces.rs`). The manifest is the first of
//!   `.agents/plugins/marketplace.json`, `.agents/plugins/api_marketplace.json`,
//!   `.claude-plugin/marketplace.json`, `.cursor-plugin/marketplace.json`
//!   (`MARKETPLACE_MANIFEST_RELATIVE_PATHS` in `marketplace.rs`), `{ name,
//!   plugins: [{ name, source, category }] }`, where `source` is a path, or
//!   an object of type `local` (`path`), `url` (`url`, `path`, `ref`, `sha`),
//!   `git-subdir` or `npm` (`RawMarketplaceManifestPluginSource`). Entries
//!   carry no description: it's in the Plugin's own
//!   `.codex-plugin/plugin.json` (`description`, `interface.shortDescription`).
//!   OpenAI's curated one is `openai-curated` from
//!   `https://github.com/openai/plugins.git`, kept in `~/.codex/.tmp/plugins`
//!   (`OPENAI_CURATED_MARKETPLACE_NAME` in `lib.rs`; `startup_sync.rs`).
//!
//! ## What is sent
//!
//! Only the query, to skills.sh and the MCP Registry. The official
//! marketplaces are fetched from fixed addresses on
//! `raw.githubusercontent.com` (default branch), and only when the AI tool
//! has no copy of its own. The user's own marketplaces are read from the
//! copies on disk and never fetched, so which marketplaces someone added
//! stays on their computer. Every request goes through the
//! [`SourceClient`](crate::SourceClient) (allowed hosts only, `DNT: 1`), with
//! no path, name or account in it.
//!
//! ## Compatibility (the basic v0.1 check; it claims no more than it checks)
//!
//! - A Skill works in all three: each reads a folder with a `SKILL.md`.
//! - An MCP Server works where the Harness can connect one of the ways it
//!   offers: every Harness runs stdio packages; streamable HTTP reaches all
//!   three; SSE only Claude Code (Codex's remote transport is
//!   `StreamableHttp` only, `McpServerTransportConfig` in
//!   `codex-rs/config/src/mcp_types.rs`; OpenCode's is
//!   `StreamableHTTPClientTransport`, `packages/core/src/mcp/client.ts` on
//!   sst/opencode `dev` 14e11a0; Claude Code's `--transport sse`,
//!   <https://code.claude.com/docs/en/mcp>).
//! - A Plugin works in the Harness whose marketplace lists it. OpenCode's
//!   Plugins are code modules ([`crate::plugins`]), so it can't use either
//!   format. Claude Code reads only Claude Code marketplaces. Codex also
//!   reads Claude Code marketplaces and Plugin manifests, but not every part
//!   or source of them, which iskillo doesn't check yet: "not checked".

mod address;
mod marketplaces;
mod mcp_registry;
mod skills_sh;

use crate::safety::link::{GitHubLink, is_segment};
use crate::{Harness, Iskillo, SourceClient};
use serde::Serialize;

/// The most results shown from one catalog.
const PER_CATALOG: usize = 30;

/// The largest catalog answer read (the official Claude Code marketplace,
/// the largest, is about 200 KB).
const MOST_ANSWER: usize = 8 * 1024 * 1024;

/// The body at `url`, or why not; refused past [`MOST_ANSWER`].
fn fetch(sources: &dyn SourceClient, url: &str) -> Result<Vec<u8>, String> {
    let body = sources.get(url).map_err(|e| e.to_string())?;
    if body.len() > MOST_ANSWER {
        return Err(format!(
            "its answer is larger than {} MB",
            MOST_ANSWER / 1024 / 1024
        ));
    }
    Ok(body)
}

/// The JSON answer at `url`, as `T`, or why not (never quoting it).
fn fetch_json<T: serde::de::DeserializeOwned>(
    sources: &dyn SourceClient,
    url: &str,
) -> Result<T, String> {
    let body = fetch(sources, url)?;
    crate::parse::json_bytes(&body).map_err(String::from)
}

/// What one search found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SearchResults {
    /// The query as searched, trimmed.
    pub query: String,
    /// When the query is an address naming a GitHub repository (a link, a
    /// git remote): the link its Safety Check takes. No catalog is asked.
    pub link: Option<String>,
    /// The query is an address iskillo can't check (another host, a file):
    /// no catalog is asked, and nothing is checked.
    pub not_checkable: bool,
    /// What the catalogs found, taking turns between catalogs.
    pub results: Vec<CatalogResult>,
    /// Each catalog asked, with how it went.
    pub catalogs: Vec<CatalogSearch>,
}

/// One catalog, and how searching it went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogSearch {
    pub catalog: Catalog,
    pub outcome: CatalogOutcome,
}

/// A catalog Search and add asks.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum Catalog {
    SkillsSh,
    McpRegistry,
    /// A Plugin marketplace of one Harness, by its name.
    Marketplace {
        harness: Harness,
        name: String,
    },
}

/// How searching one catalog went.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CatalogOutcome {
    /// Asked; this many results are shown.
    Searched { found: usize },
    /// Not asked: the catalog needs at least `least` characters.
    TooShort { least: usize },
    /// Couldn't be searched, and why (never the catalog's own text).
    Failed { reason: String },
}

/// What a result is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum ResultKind {
    Skill,
    McpServer,
    Plugin,
}

/// One thing a catalog found.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct CatalogResult {
    pub kind: ResultKind,
    /// The name people know it by.
    pub name: String,
    pub description: Option<String>,
    pub catalog: Catalog,
    /// Where it comes from inside the catalog, as shown: `owner/repo` on
    /// skills.sh, the server's registry name.
    pub from: Option<String>,
    /// How many times it was installed, where the catalog counts.
    pub installs: Option<u64>,
    /// Whether it works in each Harness, Claude Code, Codex, OpenCode.
    pub compatibility: Vec<ResultCompatibility>,
    /// What its Safety Check fetches.
    pub check: CheckTarget,
}

/// What choosing a result checks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum CheckTarget {
    /// This GitHub link, for [`Iskillo::check_source`].
    Link { link: String },
    /// It isn't kept on GitHub (an npm package, an archive, another host),
    /// so it can't be checked yet.
    NotOnGitHub,
}

/// A result's Compatibility in one Harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ResultCompatibility {
    pub harness: Harness,
    pub compatibility: SearchCompatibility,
}

/// Works, Unsupported (with why) or not checked (with why).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "level", rename_all = "camelCase")]
pub enum SearchCompatibility {
    Works,
    Unsupported { reason: UnsupportedReason },
    NotChecked { reason: NotCheckedReason },
}

/// Why a result can't work in a Harness.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum UnsupportedReason {
    /// An MCP Server offered only in ways this Harness can't connect to.
    CannotConnect,
    /// A Plugin made for another Harness.
    #[serde(rename_all = "camelCase")]
    OtherFormat { made_for: Harness },
}

/// Why a result's Compatibility in a Harness isn't known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum NotCheckedReason {
    /// Codex reads some Claude Code Plugins; iskillo doesn't check which.
    ClaudeCodePluginInCodex,
    /// A Claude Code Plugin listed only in a Codex marketplace: whether
    /// Claude Code can install it from elsewhere isn't checked.
    ClaudeCodePluginInCodexMarketplace,
    /// An MCP Server offered only in ways iskillo doesn't know.
    UnknownTransport,
    /// A Claude Code marketplace Codex reads lists the Plugin from a kind
    /// of source Codex skips.
    SourceCodexSkips,
}

const HARNESSES: [Harness; 3] = [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode];

/// One catalog's search, run on its own thread.
type Job = Box<dyn FnOnce(&dyn SourceClient) -> Result<Vec<CatalogResult>, String> + Send>;

impl Iskillo {
    /// Searches every catalog for `query` at once: skills.sh, the official
    /// MCP Registry, and each Harness's Plugin marketplaces (the official
    /// ones and the user's own). Never fails as a whole: each catalog's
    /// [`CatalogOutcome`] says how it went, and one that hasn't answered by
    /// [`Environment::search_wait`](crate::Environment::search_wait) is
    /// reported as not answering in time.
    ///
    /// A query that looks like an address (a link, a git remote) is never
    /// sent anywhere: one naming a GitHub repository comes back as
    /// [`SearchResults::link`], any other as [`SearchResults::not_checkable`].
    pub fn search(&self, query: &str) -> SearchResults {
        let query = query.trim().to_owned();
        let mut results = SearchResults {
            query: query.clone(),
            link: None,
            not_checkable: false,
            results: Vec::new(),
            catalogs: Vec::new(),
        };
        if query.is_empty() {
            return results;
        }
        if let Some(address) = address::read(&query) {
            match address {
                Some(link) => results.link = Some(link),
                None => results.not_checkable = true,
            }
            return results;
        }
        let home = self.environment.home.as_path();
        let mut jobs: Vec<(Catalog, Job)> = Vec::new();
        let mut outcomes: Vec<Option<(CatalogSearch, Vec<CatalogResult>)>> = Vec::new();
        {
            let query = query.clone();
            jobs.push((
                Catalog::SkillsSh,
                Box::new(move |sources| skills_sh::search(sources, &query)),
            ));
        }
        if mcp_registry::too_short(&query) {
            outcomes.push(Some((
                CatalogSearch {
                    catalog: Catalog::McpRegistry,
                    outcome: CatalogOutcome::TooShort {
                        least: mcp_registry::LEAST,
                    },
                },
                Vec::new(),
            )));
        } else {
            let query = query.clone();
            jobs.push((
                Catalog::McpRegistry,
                Box::new(move |sources| mcp_registry::search(sources, &query)),
            ));
        }
        for harness in [Harness::ClaudeCode, Harness::Codex] {
            for marketplace in marketplaces::list(home, harness) {
                let query = query.clone();
                jobs.push((
                    marketplace.catalog(harness),
                    Box::new(move |sources| marketplace.search(sources, harness, &query)),
                ));
            }
        }
        // Each job on a thread of its own, holding its own handle on the
        // environment: a catalog that misses the deadline is left behind.
        let (sender, answers) = std::sync::mpsc::channel();
        let catalogs: Vec<Catalog> = jobs.iter().map(|(catalog, _)| catalog.clone()).collect();
        for (index, (_, job)) in jobs.into_iter().enumerate() {
            let failed = sender.clone();
            let sender = sender.clone();
            let environment = std::sync::Arc::clone(&self.environment);
            let spawned = std::thread::Builder::new()
                .name("iskillo-search".to_owned())
                .spawn(move || {
                    let found = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                        job(environment.sources.as_ref())
                    }))
                    .unwrap_or_else(|_| Err("it went wrong while searching".to_owned()));
                    let _ = sender.send((index, found));
                });
            if spawned.is_err() {
                let _ = failed.send((index, Err("it couldn't be started".to_owned())));
            }
        }
        drop(sender);
        let mut found: Vec<Option<Result<Vec<CatalogResult>, String>>> =
            catalogs.iter().map(|_| None).collect();
        let deadline = std::time::Instant::now() + self.environment.search_wait;
        while found.iter().any(Option::is_none) {
            let left = deadline.saturating_duration_since(std::time::Instant::now());
            match answers.recv_timeout(left) {
                Ok((index, answer)) => found[index] = Some(answer),
                Err(_) => break,
            }
        }
        for (catalog, answer) in catalogs.into_iter().zip(found) {
            let answer = answer.unwrap_or_else(|| Err("it didn't answer in time".to_owned()));
            outcomes.push(Some(outcome(catalog, answer)));
        }
        // Catalogs in a fixed order: skills.sh, the MCP Registry, then the
        // marketplaces.
        outcomes.sort_by_key(|o| o.as_ref().map(|(c, _)| order(&c.catalog)));
        let mut lists = Vec::new();
        for (catalog, found) in outcomes.into_iter().flatten() {
            results.catalogs.push(catalog);
            lists.push(found.into_iter());
        }
        results.results = taking_turns(lists);
        results
    }
}

/// Where a catalog goes among the others (a stable sort keeps marketplaces
/// in the order they were listed).
fn order(catalog: &Catalog) -> u8 {
    match catalog {
        Catalog::SkillsSh => 0,
        Catalog::McpRegistry => 1,
        Catalog::Marketplace {
            harness: Harness::ClaudeCode,
            ..
        } => 2,
        Catalog::Marketplace { .. } => 3,
    }
}

/// One from each list in turn, so no catalog fills the page alone.
fn taking_turns(mut lists: Vec<std::vec::IntoIter<CatalogResult>>) -> Vec<CatalogResult> {
    let mut all = Vec::new();
    loop {
        let before = all.len();
        for list in &mut lists {
            all.extend(list.next());
        }
        if all.len() == before {
            return all;
        }
    }
}

/// How one catalog went, given what it found or why it failed.
fn outcome(
    catalog: Catalog,
    found: Result<Vec<CatalogResult>, String>,
) -> (CatalogSearch, Vec<CatalogResult>) {
    match found {
        Ok(mut found) => {
            found.truncate(PER_CATALOG);
            (
                CatalogSearch {
                    catalog,
                    outcome: CatalogOutcome::Searched { found: found.len() },
                },
                found,
            )
        }
        Err(reason) => (
            CatalogSearch {
                catalog,
                outcome: CatalogOutcome::Failed { reason },
            },
            Vec::new(),
        ),
    }
}

/// The same Compatibility in every Harness, worked out by `level`.
fn compatibility(level: impl Fn(Harness) -> SearchCompatibility) -> Vec<ResultCompatibility> {
    HARNESSES
        .iter()
        .map(|&harness| ResultCompatibility {
            harness,
            compatibility: level(harness),
        })
        .collect()
}

/// `text` for a URL query value: unreserved characters as they are, every
/// other byte as `%XX`.
fn encoded(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'.' | b'_' | b'~' => {
                (b as char).to_string()
            }
            _ => format!("%{b:02X}"),
        })
        .collect()
}

/// `owner/repo` of a GitHub repository written as `owner/repo`,
/// `https://github.com/owner/repo(.git)` or `git@github.com:owner/repo.git`.
fn github_repo(written: &str) -> Option<String> {
    let written = written.trim();
    let rest = written
        .strip_prefix("git@github.com:")
        .or_else(|| written.strip_prefix("ssh://git@github.com/"))
        .map(str::to_owned)
        .or_else(|| {
            let rest = written
                .strip_prefix("https://")
                .or_else(|| written.strip_prefix("http://"))?;
            let rest = rest.strip_prefix("www.").unwrap_or(rest);
            rest.strip_prefix("github.com/").map(str::to_owned)
        })
        .unwrap_or_else(|| written.to_owned());
    let rest = rest.trim_end_matches('/');
    let rest = rest.strip_suffix(".git").unwrap_or(rest);
    let mut parts = rest.split('/');
    let (owner, repo) = (parts.next()?, parts.next()?);
    // Owners are letters, digits and hyphens: `mintlify.com/docs` isn't one.
    let owner_ok =
        !owner.is_empty() && owner.chars().all(|c| c.is_ascii_alphanumeric() || c == '-');
    if parts.next().is_some() || !owner_ok || !github_name(repo) {
        return None;
    }
    Some(format!("{owner}/{repo}"))
}

fn github_name(part: &str) -> bool {
    !part.is_empty()
        && part != "."
        && part != ".."
        && part
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

/// The Safety Check link for `folder` (`/` separators, maybe empty) of the
/// GitHub repository `repo`, at `reference` or the default branch.
fn check_link(repo: &str, reference: Option<&str>, folder: Option<&str>) -> CheckTarget {
    let folder: Vec<&str> = folder
        .unwrap_or_default()
        .split('/')
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    // Every folder a plain name: no `..`, Windows path, `?`, `#` or `%`.
    if !folder.iter().all(|p| is_segment(p)) {
        return CheckTarget::NotOnGitHub;
    }
    let reference = reference.filter(|r| !r.is_empty());
    if reference.is_some_and(|r| !github_name_path(r)) {
        // A pinned version a link can't name: checking another would mislead.
        return CheckTarget::NotOnGitHub;
    }
    let link = match (folder.is_empty(), reference) {
        (true, None) => format!("https://github.com/{repo}"),
        (true, Some(reference)) => format!("https://github.com/{repo}/tree/{reference}"),
        (false, reference) => format!(
            "https://github.com/{repo}/tree/{}/{}",
            reference.unwrap_or("HEAD"),
            folder.join("/")
        ),
    };
    // Exactly what the Safety Check will accept, or nothing to check.
    match GitHubLink::parse(&link) {
        Ok(_) => CheckTarget::Link { link },
        Err(_) => CheckTarget::NotOnGitHub,
    }
}

/// A branch, tag or SHA that fits in one link segment.
fn github_name_path(reference: &str) -> bool {
    !reference.contains('/') && github_name(reference)
}

/// Whether every word of `query` is in one of `fields`, ignoring case.
fn matches_every_word(query: &str, fields: &[&str]) -> bool {
    let haystack = fields.join("\n").to_lowercase();
    query
        .to_lowercase()
        .split_whitespace()
        .all(|word| haystack.contains(word))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn github_repositories_are_read_in_every_spelling() {
        for written in [
            "acme/tools",
            "https://github.com/acme/tools",
            "https://github.com/acme/tools.git",
            "https://www.github.com/acme/tools/",
            "git@github.com:acme/tools.git",
        ] {
            assert_eq!(
                github_repo(written).as_deref(),
                Some("acme/tools"),
                "{written}"
            );
        }
        for written in [
            "https://gitlab.com/acme/tools",
            "acme/tools/more",
            "../tools",
            "acme/..",
            "mintlify.com/docs",
            "",
        ] {
            assert_eq!(github_repo(written), None, "{written}");
        }
    }

    #[test]
    fn check_links_use_the_default_branch_for_a_folder_and_refuse_escapes() {
        assert_eq!(
            check_link("a/b", None, Some("./plugins/x")),
            CheckTarget::Link {
                link: "https://github.com/a/b/tree/HEAD/plugins/x".into()
            }
        );
        assert_eq!(
            check_link("a/b", Some("v1"), None),
            CheckTarget::Link {
                link: "https://github.com/a/b/tree/v1".into()
            }
        );
        assert_eq!(
            check_link("a/b", None, Some(".")),
            CheckTarget::Link {
                link: "https://github.com/a/b".into()
            }
        );
        for folder in [
            "../c",
            "..\\..\\.ssh",
            "C:\\Windows",
            "ok?/../x",
            "a#b",
            "a%2Fb",
        ] {
            assert_eq!(
                check_link("a/b", None, Some(folder)),
                CheckTarget::NotOnGitHub,
                "{folder}"
            );
        }
    }

    #[test]
    fn query_values_are_percent_encoded() {
        assert_eq!(encoded("a b&c=d/é"), "a%20b%26c%3Dd%2F%C3%A9");
    }
}
