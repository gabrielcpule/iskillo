//! The Safety Report: what a Safety Check found, as plain data for the UI,
//! the CLI and `--json`.

use serde::Serialize;

/// The full result of one Safety Check.
#[derive(Debug, Clone, Serialize)]
pub struct SafetyReport {
    /// Exactly what was checked.
    pub source: CheckedSource,
    /// What the Source would add.
    pub inventory: Inventory,
}

/// The repository and exact commit a Safety Check looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckedSource {
    /// `https://github.com/<owner>/<repo>`
    pub link: String,
    /// `<owner>/<repo>`
    pub repository: String,
    /// The branch, tag or SHA the link asked for (the default branch if none).
    pub reference: String,
    /// The full commit SHA that was fetched and checked. This exact version
    /// is what gets installed (ADR 0005).
    pub commit: String,
    /// The folder inside the repository the link pointed to, if any.
    pub subfolder: Option<String>,
}

/// Everything the Source would add.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Inventory {
    pub skills: Vec<SkillEntry>,
    /// How many files were fetched in all.
    pub files: usize,
}

/// A Skill: a folder with a `SKILL.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillEntry {
    pub name: String,
    pub description: Option<String>,
    /// The `SKILL.md`, from the checked folder.
    pub path: String,
}
