//! What `iskillo projects` prints: each project, pinned first then most
//! recent, with its worktrees under it and how many missing folders were
//! hidden.

use iskillo_core::{FoundIn, Projects};
use std::io::{self, Write};

pub(crate) fn render(out: &mut dyn Write, projects: &Projects) -> io::Result<()> {
    if projects.projects.is_empty() {
        writeln!(
            out,
            "No projects yet. Use Claude Code, Codex or OpenCode in a folder and it shows up here."
        )?;
    }
    for project in &projects.projects {
        let pin = if project.pinned { " (pinned)" } else { "" };
        let found: Vec<&str> = project.found_in.iter().map(|f| found_in(*f)).collect();
        writeln!(
            out,
            "{}{pin}  {}  ({})",
            project.name,
            project.folder.shown,
            found.join(", ")
        )?;
        for worktree in &project.worktrees {
            writeln!(
                out,
                "  {}  {}  follows {}",
                worktree.name, worktree.folder.shown, project.name
            )?;
        }
    }
    let missing = projects.missing.len();
    if missing > 0 {
        writeln!(
            out,
            "{missing} missing folder{} hidden.",
            if missing == 1 { "" } else { "s" }
        )?;
    }
    Ok(())
}

fn found_in(found: FoundIn) -> &'static str {
    match found {
        FoundIn::ClaudeCode => "Claude Code",
        FoundIn::Codex => "Codex",
        FoundIn::OpenCode => "OpenCode",
        FoundIn::Added => "added by you",
    }
}
