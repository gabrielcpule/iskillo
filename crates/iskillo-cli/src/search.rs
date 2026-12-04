//! `iskillo search <query>`: what each catalog found, one result per block,
//! then any catalog that couldn't be searched.

use iskillo_core::{
    Catalog, CatalogOutcome, CatalogResult, CheckTarget, ResultKind, SearchCompatibility,
    SearchResults,
};
use std::io::{self, Write};

pub(crate) fn render(out: &mut dyn Write, results: &SearchResults) -> io::Result<()> {
    if let Some(link) = &results.link {
        writeln!(
            out,
            "That's a GitHub link: check it with `iskillo check {link}`."
        )?;
        return Ok(());
    }
    if results.not_checkable {
        writeln!(
            out,
            "That address can't be checked yet: paste a github.com/owner/repo link. It wasn't sent to any catalog."
        )?;
        return Ok(());
    }
    if results.query.is_empty() {
        writeln!(out, "Type what you're looking for, or a GitHub link.")?;
        return Ok(());
    }
    match results.results.len() {
        0 => writeln!(
            out,
            "Nothing found for {:?}. If you know where it lives, run `iskillo check <github-url>`.",
            results.query
        )?,
        1 => writeln!(out, "1 result for {:?}:", results.query)?,
        n => writeln!(out, "{n} results for {:?}:", results.query)?,
    }
    for result in &results.results {
        writeln!(out)?;
        self::result(out, result)?;
    }
    for searched in &results.catalogs {
        match &searched.outcome {
            CatalogOutcome::Searched { .. } => {}
            CatalogOutcome::TooShort { least } => {
                writeln!(out)?;
                writeln!(
                    out,
                    "{} wasn't searched: it needs at least {least} characters.",
                    catalog(&searched.catalog)
                )?;
            }
            CatalogOutcome::Failed { reason } => {
                writeln!(out)?;
                writeln!(
                    out,
                    "Couldn't search {}: {reason}",
                    catalog(&searched.catalog)
                )?;
            }
        }
    }
    Ok(())
}

fn result(out: &mut dyn Write, result: &CatalogResult) -> io::Result<()> {
    let mut source = catalog(&result.catalog);
    if let Some(from) = &result.from {
        source.push_str(", ");
        source.push_str(from);
    }
    if let Some(installs) = result.installs {
        source.push_str(&format!(", {installs} installs"));
    }
    writeln!(out, "{}  [{}]  {source}", result.name, kind(result.kind))?;
    if let Some(description) = &result.description {
        writeln!(out, "  {description}")?;
    }
    let chips: Vec<String> = result
        .compatibility
        .iter()
        .map(|c| format!("{}: {}", c.harness, level(&c.compatibility)))
        .collect();
    writeln!(out, "  {}", chips.join(", "))?;
    match &result.check {
        CheckTarget::Link { link } => writeln!(out, "  check: {link}"),
        CheckTarget::NotOnGitHub => writeln!(out, "  not on GitHub, so it can't be checked yet"),
    }
}

fn catalog(catalog: &Catalog) -> String {
    match catalog {
        Catalog::SkillsSh => "skills.sh".to_owned(),
        Catalog::McpRegistry => "MCP Registry".to_owned(),
        Catalog::Marketplace { harness, name } => format!("{harness} marketplace {name}"),
    }
}

fn kind(kind: ResultKind) -> &'static str {
    match kind {
        ResultKind::Skill => "skill",
        ResultKind::McpServer => "MCP server",
        ResultKind::Plugin => "plugin",
    }
}

fn level(level: &SearchCompatibility) -> &'static str {
    match level {
        SearchCompatibility::Works => "works",
        SearchCompatibility::Unsupported { .. } => "doesn't work",
        SearchCompatibility::NotChecked { .. } => "not checked",
    }
}
