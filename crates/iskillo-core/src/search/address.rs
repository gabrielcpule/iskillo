//! Queries that are addresses: a link, a git remote, a path on this computer
//! (`/home/…`, `~/…`, `./…`, `C:\…`, `\\server\…`). These are never sent to a
//! catalog (a private repository's name, a folder or a user name would leave
//! the computer); one that names a GitHub repository becomes the link its
//! Safety Check takes, rebuilt from its parts so nothing else typed (a
//! `?token=…`) is kept, and any other can't be checked.

use super::github_repo;
use crate::safety::link::GitHubLink;
use regex::Regex;
use std::sync::LazyLock;

/// `user@host:path`, as git writes an SSH remote.
static SCP_LIKE: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"^[^\s/@]+@[^\s/:]+:").expect("valid"));
/// A host name followed by a path of at least two parts, as a repository's
/// address has (`gitlab.com/owner/repo`). One part isn't enough: an MCP
/// Registry name such as `io.github.acme/pdf` is a search.
/// `C:\` or `C:/`, a Windows drive.
static DRIVE: LazyLock<Regex> = LazyLock::new(|| Regex::new(r"^[A-Za-z]:[\\/]").expect("valid"));
static HOST_AND_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?i)^(www\.)?([a-z0-9-]+\.)+[a-z]{2,}(:[0-9]+)?/[^/]+/").expect("valid")
});

/// `None` when `query` is a search; `Some(Some(link))` when it's an address
/// naming a GitHub repository; `Some(None)` when it's an address iskillo
/// can't check. A query with any word that's an address counts as one.
pub(super) fn read(query: &str) -> Option<Option<String>> {
    let words: Vec<&str> = query.split_whitespace().collect();
    if !words.iter().any(|word| is_address(word)) {
        return None;
    }
    if words.len() != 1 {
        return Some(None);
    }
    let word = words[0];
    let without_query = word.split(['?', '#']).next().unwrap_or_default();
    if HOST_AND_PATH.is_match(strip_scheme(without_query))
        && let Ok(link) = GitHubLink::parse(without_query)
    {
        // A repository, or a folder or commit in one, from its parts.
        let mut rebuilt = format!("https://github.com/{}/{}", link.owner, link.repo);
        if let Some(reference) = &link.reference {
            rebuilt.push_str(&format!("/tree/{reference}"));
            if let Some(folder) = &link.subfolder {
                rebuilt.push_str(&format!("/{folder}"));
            }
        }
        return Some(Some(rebuilt));
    }
    Some(github_repository(word).map(|repo| format!("https://github.com/{repo}")))
}

fn is_address(word: &str) -> bool {
    let lower = word.to_ascii_lowercase();
    word.contains("://")
        || lower.starts_with("git@")
        // A path on this computer or a network share.
        || ["/", "~", "./", "../"].iter().any(|start| word.starts_with(start))
        || word.contains('\\')
        || DRIVE.is_match(word)
        // Anything on github.com, even a part of an address.
        || lower.starts_with("github.com")
        || lower.starts_with("www.github.com")
        || SCP_LIKE.is_match(word)
        || HOST_AND_PATH.is_match(word)
}

fn strip_scheme(word: &str) -> &str {
    word.split_once("://").map_or(word, |(_, rest)| rest)
}

/// `owner/repo` of any address on github.com: a remote
/// (`git@github.com:o/r.git`, `ssh://git@github.com/o/r`) or a link to any
/// page of the repository (`/pull/3`, `/blob/main/README.md`).
fn github_repository(word: &str) -> Option<String> {
    let lower = word.to_ascii_lowercase();
    let rest = ["git@github.com:", "ssh://git@github.com/"]
        .iter()
        .find(|prefix| lower.starts_with(*prefix))
        .map(|prefix| &word[prefix.len()..])
        .or_else(|| {
            let rest = strip_scheme(word);
            if word.contains("://")
                && !(lower.starts_with("https://") || lower.starts_with("http://"))
            {
                return None;
            }
            let rest = rest
                .strip_prefix("www.")
                .or_else(|| rest.strip_prefix("WWW."))
                .unwrap_or(rest);
            rest.get(..11)
                .filter(|host| host.eq_ignore_ascii_case("github.com/"))
                .map(|_| &rest[11..])
        })?;
    let rest = rest.split(['?', '#']).next().unwrap_or_default();
    let mut parts = rest.split('/').filter(|p| !p.is_empty());
    let owner = parts.next()?;
    let repo = parts.next()?;
    github_repo(&format!("{owner}/{repo}"))
}

#[cfg(test)]
mod tests {
    use super::read;

    #[test]
    fn searches_are_not_addresses() {
        for query in ["pdf", "pdf tools", "io.github.acme/pdf", "c++", "node.js"] {
            assert_eq!(read(query), None, "{query}");
        }
    }

    #[test]
    fn github_addresses_become_the_repository_link() {
        for (query, link) in [
            ("https://github.com/a/b", "https://github.com/a/b"),
            (
                "https://github.com/a/b/tree/main/x",
                "https://github.com/a/b/tree/main/x",
            ),
            ("git@github.com:a/b.git", "https://github.com/a/b"),
            ("ssh://git@github.com/a/b.git", "https://github.com/a/b"),
            ("https://github.com/a/b/pull/3", "https://github.com/a/b"),
            (
                "github.com/a/b/blob/main/README.md",
                "https://github.com/a/b",
            ),
        ] {
            assert_eq!(read(query), Some(Some(link.to_owned())), "{query}");
        }
    }

    #[test]
    fn other_addresses_cant_be_checked() {
        for query in [
            "https://gitlab.com/a/b",
            "gitlab.com/a/b",
            "user@git.example.com:a/b.git",
            "file:///home/me/b",
            "pdf https://github.com/a/b",
            "https://github.com/a",
            "/home/alice/b",
            "~/b",
            "./b/skills",
            "../b",
            "C:\\Users\\b",
            "d:/b",
            "\\\\server\\share\\b",
            "b\\skills",
            "github.com/a",
            "GitHub.com:a/b",
        ] {
            assert_eq!(read(query), Some(None), "{query}");
        }
    }
}
