//! What a fetched Source would add: Skills, MCP Servers, Plugins, hooks,
//! scripts and binaries. Read from the files only; nothing is run.

use super::report::{Inventory, SkillEntry};
use super::tree::Tree;

pub(crate) fn inventory(tree: &Tree) -> Inventory {
    let mut inventory = Inventory {
        files: tree.files.len(),
        ..Inventory::default()
    };
    for file in &tree.files {
        if file.name() == "SKILL.md" {
            let frontmatter = frontmatter(file.text.as_deref().unwrap_or_default());
            let folder = file
                .path
                .rsplit_once('/')
                .map(|(folder, _)| folder)
                .unwrap_or("");
            let fallback = folder.rsplit('/').next().unwrap_or(folder);
            inventory.skills.push(SkillEntry {
                name: frontmatter
                    .iter()
                    .find(|(k, _)| k == "name")
                    .map(|(_, v)| v.clone())
                    .unwrap_or_else(|| fallback.to_string()),
                description: frontmatter
                    .iter()
                    .find(|(k, _)| k == "description")
                    .map(|(_, v)| v.clone()),
                path: file.path.clone(),
            });
        }
    }
    inventory
}

/// The `key: value` lines of a Markdown file's `---` front matter, with line
/// numbers.
pub(crate) fn frontmatter(text: &str) -> Vec<(String, String)> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Vec::new();
    }
    lines
        .take_while(|line| line.trim() != "---")
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| {
            (
                key.trim().to_string(),
                value.trim().trim_matches(['"', '\'']).to_string(),
            )
        })
        .collect()
}
