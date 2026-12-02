//! What a fetched Source would add: Skills, MCP Servers, Plugins, hooks,
//! scripts and binaries. Read from the files only; nothing is run.

use super::bytes::Kind;
use super::report::{Inventory, SkillEntry};
use super::tree::{Tree, TreeFile};

/// File extensions of programs written as text.
const SCRIPT_EXTENSIONS: &[&str] = &[
    "sh",
    "bash",
    "zsh",
    "fish",
    "ps1",
    "psm1",
    "bat",
    "cmd",
    "py",
    "js",
    "mjs",
    "cjs",
    "ts",
    "mts",
    "cts",
    "rb",
    "pl",
    "php",
    "lua",
    "ksh",
    "csh",
    "dash",
    "command",
    "tool",
    "jsx",
    "tsx",
    "pyw",
    "vbs",
    "vbe",
    "wsf",
    "hta",
    "applescript",
    "awk",
    "tcl",
    "nu",
];

pub(crate) fn inventory(tree: &Tree) -> Inventory {
    let mut inventory = Inventory {
        files: tree.files.len(),
        ..Inventory::default()
    };
    for file in &tree.files {
        let name = file.name();
        if name == "SKILL.md" {
            inventory.skills.push(skill(file));
        }
        if file.kind == Kind::Program {
            inventory.binaries.push(file.path.clone());
        } else if is_script(file) {
            inventory.scripts.push(file.path.clone());
        }
    }
    let declared = tree.declared();
    inventory.plugins = declared.plugins.clone();
    inventory.mcp_servers = declared.servers.clone();
    inventory.hooks = declared.hooks.clone();
    inventory
}

fn skill(file: &TreeFile) -> SkillEntry {
    let frontmatter = frontmatter(file.text.as_deref().unwrap_or_default());
    let folder = file
        .path
        .rsplit_once('/')
        .map(|(folder, _)| folder)
        .unwrap_or("");
    let fallback = folder.rsplit('/').next().unwrap_or(folder);
    let field = |key: &str| {
        frontmatter
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.clone())
    };
    SkillEntry {
        name: field("name").unwrap_or_else(|| fallback.to_string()),
        description: field("description"),
        path: file.path.clone(),
    }
}

fn is_script(file: &TreeFile) -> bool {
    file.extension()
        .is_some_and(|ext| SCRIPT_EXTENSIONS.contains(&ext.as_str()))
        || (file.text.is_some() && file.head.starts_with(b"#!"))
}

/// The `key: value` lines of a Markdown file's `---` front matter. Only its
/// own fields: an indented line belongs to the field above it (such as a
/// `name` under `metadata`).
pub(crate) fn frontmatter(text: &str) -> Vec<(String, String)> {
    let mut lines = text.lines();
    if lines.next().map(str::trim) != Some("---") {
        return Vec::new();
    }
    lines
        .take_while(|line| line.trim() != "---")
        .filter(|line| !line.starts_with([' ', '\t']))
        .filter_map(|line| line.split_once(':'))
        .map(|(key, value)| {
            (
                key.trim().to_string(),
                value.trim().trim_matches(['"', '\'']).to_string(),
            )
        })
        .collect()
}
