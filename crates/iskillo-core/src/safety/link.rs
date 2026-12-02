//! Reading a pasted GitHub link.

use super::CheckError;

/// What a GitHub link points at.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct GitHubLink {
    pub owner: String,
    pub repo: String,
    /// A branch, tag or SHA; `None` means the default branch.
    pub reference: Option<String>,
    /// A folder inside the repository (`/` separators), for `/tree/<ref>/<path>`.
    pub subfolder: Option<String>,
}

impl GitHubLink {
    /// Accepts `https://github.com/<owner>/<repo>` with or without the scheme,
    /// `www.`, a `.git` suffix or a trailing slash, plus `/tree/<ref>[/<path>]`
    /// and `/commit/<sha>`.
    pub fn parse(link: &str) -> Result<GitHubLink, CheckError> {
        let not_github = || CheckError::NotAGitHubLink(link.to_string());
        let trimmed = link.trim();
        let rest = trimmed
            .strip_prefix("https://")
            .or_else(|| trimmed.strip_prefix("http://"))
            .unwrap_or(trimmed);
        let rest = rest.strip_prefix("www.").unwrap_or(rest);
        let rest = rest.strip_prefix("github.com/").ok_or_else(not_github)?;
        let rest = rest.split(['?', '#']).next().unwrap_or_default();
        let mut parts = rest.split('/').filter(|p| !p.is_empty());
        let owner = parts.next().ok_or_else(not_github)?;
        let repo = parts.next().ok_or_else(not_github)?;
        let repo = repo.strip_suffix(".git").unwrap_or(repo);
        if !is_name(owner) || !is_name(repo) {
            return Err(not_github());
        }
        let (reference, subfolder) = match parts.next() {
            None => (None, None),
            Some("tree") | Some("commit") => {
                let reference = parts.next().ok_or_else(not_github)?;
                let path: Vec<&str> = parts.collect();
                if path.iter().any(|p| *p == ".." || *p == ".") {
                    return Err(not_github());
                }
                let subfolder = (!path.is_empty()).then(|| path.join("/"));
                (Some(reference.to_string()), subfolder)
            }
            Some(_) => return Err(not_github()),
        };
        Ok(GitHubLink {
            owner: owner.to_string(),
            repo: repo.to_string(),
            reference,
            subfolder,
        })
    }
}

fn is_name(part: &str) -> bool {
    part.chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
        && part != "."
        && part != ".."
}
