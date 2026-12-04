//! The built-in Bundle definitions, data files in
//! `crates/iskillo-core/rules/bundles/` (design decision Q16), one per tool.
//!
//! # Definition file format
//!
//! Each file is one tool. Its comments cite the tool's repository, at a
//! named commit, for every part it lists. Keys:
//!
//! - `id`: stable, unique across files; `name`, `description`: plain copy;
//! - `repository`: the tool's own repository, `owner/repo` on GitHub;
//! - `programs`: program names looked for in the program folders (a file
//!   there with that name; it's never run or read);
//! - `marketplaces`: Plugin marketplaces that are the tool's own: every
//!   Plugin from one is a part, and so is every Skill and MCP server that
//!   comes with one of those Plugins;
//! - `repositories`: repositories (`owner/repo`, any case) that are the
//!   tool's own: Skills `npx skills` installed from one, and Plugins from a
//!   marketplace that comes from one;
//! - `plugins`: Plugin keys (`<name>@<marketplace>`) or, for a Plugin
//!   without a marketplace (an OpenCode Plugin), its name;
//! - `skills`, `mcp_servers`: names;
//! - `hook_commands`: regular expressions (Rust `regex` syntax) for hook
//!   commands in the AI tools' settings that the tool added; the commands
//!   themselves are never shown;
//! - `instruction_includes`: file names an instruction file (`CLAUDE.md`,
//!   `AGENTS.md`) includes with an `@` line, like `RTK.md`;
//! - `instruction_headings`: headings of sections the tool adds to one.
//!
//! Every key but `id`, `name` and `repository` is optional.

use regex::Regex;
use serde::Deserialize;
use std::sync::OnceLock;

/// The built-in definition files, by name.
const FILES: &[(&str, &str)] = &[
    (
        "caveman.toml",
        include_str!("../../rules/bundles/caveman.toml"),
    ),
    (
        "graphify.toml",
        include_str!("../../rules/bundles/graphify.toml"),
    ),
    (
        "headroom.toml",
        include_str!("../../rules/bundles/headroom.toml"),
    ),
    ("rtk.toml", include_str!("../../rules/bundles/rtk.toml")),
];

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct File {
    id: String,
    name: String,
    #[serde(default)]
    description: Option<String>,
    repository: String,
    #[serde(default)]
    programs: Vec<String>,
    #[serde(default)]
    marketplaces: Vec<String>,
    #[serde(default)]
    repositories: Vec<String>,
    #[serde(default)]
    plugins: Vec<String>,
    #[serde(default)]
    skills: Vec<String>,
    #[serde(default)]
    mcp_servers: Vec<String>,
    #[serde(default)]
    hook_commands: Vec<String>,
    #[serde(default)]
    instruction_includes: Vec<String>,
    #[serde(default)]
    instruction_headings: Vec<String>,
}

/// One tool's definition, ready to match.
#[derive(Debug)]
pub(crate) struct Definition {
    pub(crate) id: String,
    pub(crate) name: String,
    pub(crate) description: Option<String>,
    pub(crate) repository: String,
    pub(crate) programs: Vec<String>,
    pub(crate) marketplaces: Vec<String>,
    pub(crate) repositories: Vec<String>,
    pub(crate) plugins: Vec<String>,
    pub(crate) skills: Vec<String>,
    pub(crate) mcp_servers: Vec<String>,
    pub(crate) hook_commands: Vec<Regex>,
    pub(crate) instruction_includes: Vec<String>,
    pub(crate) instruction_headings: Vec<String>,
}

impl Definition {
    /// Whether `repository` is one of the tool's own, in any case.
    pub(crate) fn owns_repository(&self, repository: &str) -> bool {
        self.repositories
            .iter()
            .any(|own| own.eq_ignore_ascii_case(repository))
    }

    pub(crate) fn owns_marketplace(&self, marketplace: &str) -> bool {
        self.marketplaces.iter().any(|own| own == marketplace)
    }

    /// Whether the Plugin with `key` (`<name>@<marketplace>`, or a name)
    /// and `name` is listed.
    pub(crate) fn lists_plugin(&self, key: &str, name: &str) -> bool {
        self.plugins.iter().any(|listed| {
            listed == key || (!listed.contains('@') && !key.contains('@') && listed == name)
        })
    }

    pub(crate) fn runs_hook(&self, command: &str) -> bool {
        self.hook_commands.iter().any(|re| re.is_match(command))
    }
}

/// The built-in definitions, sorted by name; panics if a file is broken
/// (a test reads them all).
pub(crate) fn built_in() -> &'static [Definition] {
    static DEFINITIONS: OnceLock<Vec<Definition>> = OnceLock::new();
    DEFINITIONS.get_or_init(|| {
        let mut definitions: Vec<Definition> = FILES
            .iter()
            .map(|(name, text)| {
                parse(text).unwrap_or_else(|e| panic!("built-in rules/bundles/{name}: {e}"))
            })
            .collect();
        definitions.sort_by_key(|d| d.name.to_lowercase());
        definitions
    })
}

fn parse(text: &str) -> Result<Definition, String> {
    let file: File = toml::from_str(text).map_err(|e| e.to_string())?;
    let hook_commands = file
        .hook_commands
        .iter()
        .map(|pattern| Regex::new(pattern).map_err(|e| format!("{pattern:?}: {e}")))
        .collect::<Result<_, _>>()?;
    Ok(Definition {
        id: file.id,
        name: file.name,
        description: file.description,
        repository: file.repository,
        programs: file.programs,
        marketplaces: file.marketplaces,
        repositories: file.repositories,
        plugins: file.plugins,
        skills: file.skills,
        mcp_servers: file.mcp_servers,
        hook_commands,
        instruction_includes: file.instruction_includes,
        instruction_headings: file.instruction_headings,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::HashSet;

    #[test]
    fn every_built_in_definition_reads_and_its_ids_are_unique() {
        let definitions = built_in();
        assert_eq!(definitions.len(), FILES.len());
        let ids: HashSet<&str> = definitions.iter().map(|d| d.id.as_str()).collect();
        assert_eq!(ids.len(), definitions.len());
    }

    #[test]
    fn every_definition_cites_its_repository_at_a_commit() {
        for (name, text) in FILES {
            let definition = parse(text).expect("reads");
            assert!(
                text.contains(&format!("Verified against {}", definition.repository)),
                "{name} doesn't say where it was verified"
            );
            let cites_commit = text.lines().any(|line| {
                line.split_whitespace()
                    .any(|word| word.len() == 40 && word.chars().all(|c| c.is_ascii_hexdigit()))
            });
            assert!(
                cites_commit,
                "{name} doesn't name the commit it was verified at"
            );
        }
    }

    #[test]
    fn each_definition_names_something_besides_a_program() {
        for definition in built_in() {
            let others = definition.marketplaces.len()
                + definition.repositories.len()
                + definition.plugins.len()
                + definition.skills.len()
                + definition.mcp_servers.len()
                + definition.hook_commands.len()
                + definition.instruction_includes.len()
                + definition.instruction_headings.len();
            assert!(others > 0, "{} is only programs", definition.id);
        }
    }

    #[test]
    fn a_definition_with_an_unknown_key_is_refused() {
        let refused = parse("id = \"x\"\nname = \"x\"\nrepository = \"a/b\"\nprogram = [\"x\"]\n");
        assert!(refused.is_err());
    }
}
