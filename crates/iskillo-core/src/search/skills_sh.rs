//! skills.sh: `GET https://skills.sh/api/search?q=<query>` (see the sources
//! in [`super`]).

use super::{
    CatalogResult, CatalogSearch, CheckTarget, ResultKind, SearchCompatibility, check_link,
    compatibility, encoded, github_repo, outcome,
};
use crate::{Catalog, SourceClient};
use serde::Deserialize;

#[derive(Deserialize)]
struct Answer {
    skills: Vec<Hit>,
}

#[derive(Deserialize)]
struct Hit {
    #[serde(default)]
    id: String,
    name: String,
    #[serde(default)]
    source: String,
    #[serde(default)]
    installs: Option<u64>,
}

pub(super) fn search(
    sources: &dyn SourceClient,
    query: &str,
) -> (CatalogSearch, Vec<CatalogResult>) {
    let url = format!("https://skills.sh/api/search?q={}", encoded(query));
    let found = sources
        .get(&url)
        .map_err(|e| e.to_string())
        .and_then(|body| crate::parse::json_bytes::<Answer>(&body).map_err(String::from))
        .map(|answer| answer.skills.into_iter().map(result).collect());
    outcome(Catalog::SkillsSh, found)
}

fn result(hit: Hit) -> CatalogResult {
    // As `skills find` does: the repository is `source`, or the id without
    // its last part.
    let written = if hit.source.is_empty() {
        hit.id
            .rsplit_once('/')
            .map(|(repo, _)| repo.to_owned())
            .unwrap_or_default()
    } else {
        hit.source
    };
    let repo = github_repo(&written);
    CatalogResult {
        kind: ResultKind::Skill,
        name: hit.name,
        description: None,
        catalog: Catalog::SkillsSh,
        from: (!written.is_empty()).then_some(written),
        installs: hit.installs,
        compatibility: compatibility(|_| SearchCompatibility::Works),
        check: repo
            .map(|repo| check_link(&repo, None, None))
            .unwrap_or(CheckTarget::NotOnGitHub),
    }
}
