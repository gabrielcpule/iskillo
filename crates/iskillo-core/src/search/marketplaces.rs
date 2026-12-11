//! Claude Code's and Codex's Plugin marketplaces: the user's own, read from
//! the copies each Harness keeps, and the official one, read from its copy
//! or fetched when there's none (see the sources in [`super`]).

use super::{
    CatalogResult, CheckTarget, NotCheckedReason, ResultKind, SearchCompatibility,
    UnsupportedReason, check_link, compatibility, github_repo, matches_every_word,
};
use crate::detect::{Homes, join};
use crate::plugins::claude_code::KNOWN_MARKETPLACES;
use crate::{Catalog, Harness, SourceClient};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Anthropic's official Claude Code marketplace.
const CLAUDE_OFFICIAL: Official = Official {
    name: "claude-plugins-official",
    repo: "anthropics/claude-plugins-official",
    url: "https://raw.githubusercontent.com/anthropics/claude-plugins-official/HEAD/.claude-plugin/marketplace.json",
};
/// OpenAI's curated Codex marketplace.
const CODEX_OFFICIAL: Official = Official {
    name: "openai-curated",
    repo: "openai/plugins",
    url: "https://raw.githubusercontent.com/openai/plugins/HEAD/.agents/plugins/marketplace.json",
};
/// Where Codex keeps its copy of [`CODEX_OFFICIAL`], from the home.
const CODEX_OFFICIAL_COPY: &str = ".codex/.tmp/plugins";
/// Where Codex keeps copies of the marketplaces the user added.
const CODEX_COPIES: &str = ".codex/.tmp/marketplaces";
/// Codex's settings, which list the user's marketplaces.
const CODEX_CONFIG: &str = ".codex/config.toml";
/// Where Codex looks for a marketplace's manifest in its root, in order.
const CODEX_MANIFESTS: [&str; 4] = [
    ".agents/plugins/marketplace.json",
    ".agents/plugins/api_marketplace.json",
    ".claude-plugin/marketplace.json",
    ".cursor-plugin/marketplace.json",
];
/// Claude Code's manifest, from a marketplace's root.
const CLAUDE_MANIFEST: &str = ".claude-plugin/marketplace.json";
/// The most Plugin manifests read from one marketplace for descriptions.
const MOST_MANIFESTS: usize = 200;
/// The most marketplaces searched for one Harness.
const MOST_MARKETPLACES: usize = 50;
/// The most entries of one marketplace looked at.
const MOST_ENTRIES: usize = 5000;

struct Official {
    name: &'static str,
    repo: &'static str,
    url: &'static str,
}

/// One marketplace to search.
pub(super) struct Marketplace {
    name: String,
    /// Where its manifest comes from.
    from: From,
    /// The GitHub repository it's kept in, for Plugins kept inside it.
    repo: Option<String>,
    /// The branch, tag or commit the copy follows.
    reference: Option<String>,
}

enum From {
    /// A copy on disk: its root folder and its manifest.
    Disk { root: PathBuf, manifest: PathBuf },
    /// Fetched from this address.
    Fetch(&'static str),
}

/// `harness`'s marketplaces to search, at most [`MOST_MARKETPLACES`].
pub(super) fn list(home: &Homes, harness: Harness) -> Vec<Marketplace> {
    let mut marketplaces = match harness {
        Harness::ClaudeCode => claude_marketplaces(home),
        Harness::Codex => codex_marketplaces(home),
        Harness::OpenCode => Vec::new(),
    };
    marketplaces.truncate(MOST_MARKETPLACES);
    marketplaces
}

impl Marketplace {
    pub(super) fn catalog(&self, harness: Harness) -> Catalog {
        Catalog::Marketplace {
            harness,
            name: self.name.clone(),
        }
    }

    /// The Plugins in it that match `query`, or why it couldn't be read.
    pub(super) fn search(
        &self,
        sources: &dyn SourceClient,
        harness: Harness,
        query: &str,
    ) -> Result<Vec<CatalogResult>, String> {
        manifest(sources, &self.from).map(|json| results(self, &json, harness, query))
    }
}

/// Claude Code's: each in `known_marketplaces.json` with a copy, then the
/// official one if it isn't among them.
fn claude_marketplaces(home: &Path) -> Vec<Marketplace> {
    let known = crate::plugins::read::json(&join(home, KNOWN_MARKETPLACES))
        .ok()
        .flatten()
        .and_then(|json| json.as_object().cloned())
        .unwrap_or_default();
    let mut marketplaces: Vec<Marketplace> = known
        .iter()
        .filter_map(|(name, entry)| {
            let source = entry.get("source").cloned().unwrap_or(Value::Null);
            let text = |key: &str| source.get(key).and_then(Value::as_str);
            let kind = text("source").unwrap_or_default();
            let location = entry.get("installLocation").and_then(Value::as_str);
            let (root, manifest) = match kind {
                // The file itself; its root is two folders up.
                "file" => {
                    let manifest = PathBuf::from(text("path")?);
                    let root = manifest.parent()?.parent()?.to_path_buf();
                    (root, manifest)
                }
                "directory" => {
                    let root = PathBuf::from(location.or(text("path"))?);
                    let manifest = root.join(CLAUDE_MANIFEST);
                    (root, manifest)
                }
                _ => {
                    let root = PathBuf::from(location?);
                    let manifest = match text("path") {
                        Some(path) if kind == "github" || kind == "git" => in_root(&root, path)?,
                        _ => root.join(CLAUDE_MANIFEST),
                    };
                    (root, manifest)
                }
            };
            let repo = match kind {
                "github" => text("repo").and_then(github_repo),
                "git" => text("url").and_then(github_repo),
                _ => None,
            };
            Some(Marketplace {
                name: name.clone(),
                from: From::Disk { root, manifest },
                repo,
                reference: text("ref").map(str::to_owned),
            })
        })
        .collect();
    if !marketplaces.iter().any(|m| m.name == CLAUDE_OFFICIAL.name) {
        marketplaces.push(fetched(&CLAUDE_OFFICIAL));
    }
    marketplaces
}

/// Codex's: each `[marketplaces.<name>]` in `config.toml` with a copy, then
/// the curated one, from Codex's copy or fetched.
fn codex_marketplaces(home: &Homes) -> Vec<Marketplace> {
    let config = crate::plugins::read::text(&home.join(CODEX_CONFIG))
        .ok()
        .flatten()
        .and_then(|text| crate::parse::toml_table(&text).ok())
        .unwrap_or_default();
    let listed = config
        .get("marketplaces")
        .and_then(toml::Value::as_table)
        .cloned()
        .unwrap_or_default();
    let mut marketplaces: Vec<Marketplace> = listed
        .iter()
        .filter(|(name, _)| plain_name(name))
        .filter_map(|(name, entry)| {
            let text = |key: &str| entry.get(key).and_then(toml::Value::as_str);
            let local = text("source_type") == Some("local");
            let root = if local {
                PathBuf::from(text("source").filter(|s| !s.is_empty())?)
            } else {
                home.join(CODEX_COPIES).join(name)
            };
            let manifest = codex_manifest(&root)?;
            Some(Marketplace {
                name: name.clone(),
                from: From::Disk { root, manifest },
                repo: (!local)
                    .then(|| text("source").and_then(github_repo))
                    .flatten(),
                reference: text("ref").map(str::to_owned),
            })
        })
        .collect();
    if !marketplaces.iter().any(|m| m.name == CODEX_OFFICIAL.name) {
        let root = home.join(CODEX_OFFICIAL_COPY);
        marketplaces.push(match codex_manifest(&root) {
            Some(manifest) => Marketplace {
                name: CODEX_OFFICIAL.name.to_owned(),
                from: From::Disk { root, manifest },
                repo: Some(CODEX_OFFICIAL.repo.to_owned()),
                reference: None,
            },
            None => fetched(&CODEX_OFFICIAL),
        });
    }
    marketplaces
}

fn fetched(official: &Official) -> Marketplace {
    Marketplace {
        name: official.name.to_owned(),
        from: From::Fetch(official.url),
        repo: Some(official.repo.to_owned()),
        reference: None,
    }
}

/// The first manifest Codex would read in `root`.
fn codex_manifest(root: &Path) -> Option<PathBuf> {
    CODEX_MANIFESTS
        .iter()
        .map(|rel| join(root, rel))
        .find(|path| path.is_file())
}

/// A marketplace name Codex accepts: ASCII letters, digits, `_` and `-`
/// (`validate_plugin_segment`), so it never leaves the copies folder.
fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

/// `rel` inside `root`, refusing a way out of it.
fn in_root(root: &Path, rel: &str) -> Option<PathBuf> {
    let parts: Vec<&str> = rel
        .split(['/', '\\'])
        .filter(|p| !p.is_empty() && *p != ".")
        .collect();
    // `..`, an absolute path or a Windows drive (`C:`) would lead out.
    if parts.is_empty()
        || parts.iter().any(|p| *p == ".." || p.contains(':'))
        || rel.starts_with(['/', '\\'])
    {
        return None;
    }
    Some(
        parts
            .iter()
            .fold(root.to_path_buf(), |path, part| path.join(part)),
    )
}

/// The marketplace's manifest, parsed; why not, never quoting it.
fn manifest(sources: &dyn SourceClient, from: &From) -> Result<Value, String> {
    let text = match from {
        From::Disk { manifest, .. } => crate::read::text(manifest, crate::read::PLUGIN)
            .map_err(|refused| format!("couldn't read its copy: {refused}"))?
            .ok_or_else(|| "its copy isn't on this computer".to_owned())?,
        From::Fetch(url) => {
            let body = super::fetch(sources, url)?;
            String::from_utf8(body).map_err(|_| "its answer isn't text".to_owned())?
        }
    };
    let json: Value = crate::parse::json(&text).map_err(String::from)?;
    if !json.get("plugins").is_some_and(Value::is_array) {
        return Err("it lists no plugins".to_owned());
    }
    Ok(json)
}

/// Every Plugin in the marketplace that matches `query`.
fn results(
    marketplace: &Marketplace,
    json: &Value,
    harness: Harness,
    query: &str,
) -> Vec<CatalogResult> {
    let plugin_root = json
        .pointer("/metadata/pluginRoot")
        .and_then(Value::as_str)
        .map(str::to_owned);
    // Codex also reads a Claude Code marketplace; its Plugins are Claude
    // Code's own format then.
    let claude_marketplace = harness == Harness::Codex
        && matches!(&marketplace.from, From::Disk { manifest, .. }
            if manifest.ends_with(Path::new(".claude-plugin").join("marketplace.json")));
    let mut manifests_read = 0;
    json.get("plugins")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
        .take(MOST_ENTRIES)
        .filter_map(|entry| {
            let name = entry.get("name").and_then(Value::as_str)?.to_owned();
            let source = entry.get("source").unwrap_or(&Value::Null);
            let inside = inside_folder(source, plugin_root.as_deref());
            let mut description = text(entry, "description");
            let mut display = text(entry, "displayName");
            let mut words = words(entry);
            let mut claude_manifest_only = false;
            // Only an entry without a description sends iskillo to the
            // Plugin's own manifest, and only so many per marketplace.
            if description.is_none()
                && manifests_read < MOST_MANIFESTS
                && let (From::Disk { root, .. }, Some(folder)) = (&marketplace.from, &inside)
            {
                manifests_read += 1;
                if let Some((manifest, format)) = plugin_manifest(root, folder) {
                    claude_manifest_only = format == Harness::ClaudeCode;
                    description = text(&manifest, "description").or_else(|| {
                        manifest
                            .pointer("/interface/shortDescription")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    });
                    display = display.or_else(|| {
                        manifest
                            .pointer("/interface/displayName")
                            .and_then(Value::as_str)
                            .map(str::to_owned)
                    });
                    words.extend(self::words(&manifest));
                }
            }
            let mut fields = vec![name.as_str()];
            fields.extend(description.as_deref());
            fields.extend(display.as_deref());
            fields.extend(words.iter().map(String::as_str));
            if !matches_every_word(query, &fields) {
                return None;
            }
            let compatibility = if claude_marketplace {
                // Listed in Claude Code's format, which both read, though
                // Codex only from the sources it knows.
                let in_codex = if codex_reads(source) {
                    SearchCompatibility::Works
                } else {
                    SearchCompatibility::NotChecked {
                        reason: NotCheckedReason::SourceCodexSkips,
                    }
                };
                plugin_compatibility(Harness::ClaudeCode, |h| {
                    (h == Harness::Codex).then(|| in_codex.clone())
                })
            } else if harness == Harness::Codex && claude_manifest_only {
                plugin_compatibility(Harness::Codex, |h| {
                    (h == Harness::ClaudeCode).then_some(SearchCompatibility::NotChecked {
                        reason: NotCheckedReason::ClaudeCodePluginInCodexMarketplace,
                    })
                })
            } else {
                plugin_compatibility(harness, |_| None)
            };
            Some(CatalogResult {
                kind: ResultKind::Plugin,
                name,
                description,
                catalog: marketplace.catalog(harness),
                from: None,
                installs: None,
                compatibility,
                check: check_target(marketplace, source, inside.as_deref()),
            })
        })
        .collect()
}

/// Whether Codex reads a marketplace entry's `source`: a `./` path, or a
/// `local`, `url`, `git-subdir` or `npm` source; it skips any other
/// (openai/codex 5364d3a, `codex-rs/core-plugins/src/marketplace.rs`,
/// `RawMarketplaceManifestPluginSource` and `resolve_supported_plugin_source`).
fn codex_reads(source: &Value) -> bool {
    match source {
        Value::String(path) => path.starts_with("./"),
        Value::Object(object) => matches!(
            object.get("source").and_then(Value::as_str),
            Some("local" | "url" | "git-subdir" | "npm")
        ),
        _ => false,
    }
}

fn text(json: &Value, key: &str) -> Option<String> {
    json.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
}

/// An entry's category, tags and keywords, which a search matches too.
fn words(json: &Value) -> Vec<String> {
    let mut words: Vec<String> = text(json, "category").into_iter().collect();
    for key in ["tags", "keywords"] {
        words.extend(
            json.get(key)
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .filter_map(Value::as_str)
                .map(str::to_owned),
        );
    }
    words
}

/// The folder, from the marketplace's root, of a Plugin kept inside the
/// marketplace: a `./path` (or a bare name under `metadata.pluginRoot`), or
/// Codex's `{ "source": "local", "path" }`.
fn inside_folder(source: &Value, plugin_root: Option<&str>) -> Option<String> {
    let path = match source {
        Value::String(path) => path.as_str(),
        Value::Object(object) if object.get("source").and_then(Value::as_str) == Some("local") => {
            object.get("path").and_then(Value::as_str)?
        }
        _ => return None,
    };
    if path == "." || path.starts_with("./") {
        return Some(path.to_owned());
    }
    match plugin_root {
        Some(root) => Some(format!("{}/{path}", root.trim_end_matches('/'))),
        None => Some(path.to_owned()),
    }
}

/// The Plugin's own manifest in the marketplace's copy (Codex's, then
/// Claude Code's), read only inside that copy.
fn plugin_manifest(root: &Path, folder: &str) -> Option<(Value, Harness)> {
    let plugin = in_root(root, folder).or_else(|| (folder == ".").then(|| root.to_path_buf()))?;
    [
        (".codex-plugin/plugin.json", Harness::Codex),
        (".claude-plugin/plugin.json", Harness::ClaudeCode),
    ]
    .iter()
    .find_map(|(rel, format)| {
        crate::plugins::read::json_in(root, &join(&plugin, rel))
            .ok()
            .flatten()
            .filter(Value::is_object)
            .map(|manifest| (manifest, *format))
    })
}

/// What a Plugin's Safety Check fetches: the folder in the marketplace's
/// repository, or the repository (and folder) its source names on GitHub.
fn check_target(marketplace: &Marketplace, source: &Value, inside: Option<&str>) -> CheckTarget {
    if let Some(folder) = inside {
        return match &marketplace.repo {
            Some(repo) => check_link(repo, marketplace.reference.as_deref(), Some(folder)),
            None => CheckTarget::NotOnGitHub,
        };
    }
    let text = |key: &str| source.get(key).and_then(Value::as_str);
    // A pinned commit wins over a branch or tag, as Claude Code does.
    let reference = text("sha").or(text("ref"));
    let (repo, folder) = match text("source").unwrap_or_default() {
        "github" => (text("repo").and_then(github_repo), None),
        "url" => (text("url").and_then(github_repo), text("path")),
        "git-subdir" => (text("url").and_then(github_repo), text("path")),
        _ => (None, None),
    };
    match repo {
        Some(repo) => check_link(&repo, reference, folder),
        None => CheckTarget::NotOnGitHub,
    }
}

/// A Plugin made for `made_for`'s Compatibility, with `instead` overriding
/// it in a Harness where it says something.
fn plugin_compatibility(
    made_for: Harness,
    instead: impl Fn(Harness) -> Option<SearchCompatibility>,
) -> Vec<super::ResultCompatibility> {
    compatibility(|harness| {
        instead(harness).unwrap_or_else(|| match (made_for, harness) {
            (made_for, harness) if made_for == harness => SearchCompatibility::Works,
            (Harness::ClaudeCode, Harness::Codex) => SearchCompatibility::NotChecked {
                reason: NotCheckedReason::ClaudeCodePluginInCodex,
            },
            (made_for, _) => SearchCompatibility::Unsupported {
                reason: UnsupportedReason::OtherFormat { made_for },
            },
        })
    })
}
