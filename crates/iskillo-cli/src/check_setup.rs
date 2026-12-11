//! `iskillo check-setup`: Check my setup as readable text, most severe
//! first, with paths as secondary lines under each Finding.

use iskillo_core::{
    Covered, NotCheckedItem, NotCovered, SetupCheck, SetupFinding, SetupFindingKind, SetupLocation,
    SkipReason,
};
use std::io::{self, Write};

/// Width of the `[High risk]` column, so text lines up.
const LABEL_WIDTH: usize = 13;

pub(crate) fn render(out: &mut dyn Write, check: &SetupCheck) -> io::Result<()> {
    let count = check.findings.len();
    writeln!(
        out,
        "Check my setup: {}. {} installed skills, plugins, MCP servers, settings files and folders checked whole{}. Read only; nothing changed.",
        match count {
            0 => "nothing to look at in what was checked".to_owned(),
            1 => "1 finding".to_owned(),
            n => format!("{n} findings"),
        },
        check.items_checked,
        match check.items_partly_checked {
            0 => String::new(),
            n => format!(", {n} checked in part"),
        },
    )?;
    let checked: Vec<&str> = check.checked.iter().map(|c| covered(*c)).collect();
    writeln!(out, "Checked: {}.", checked.join("; "))?;
    let not: Vec<&str> = check.not_checked.iter().map(|c| not_covered(*c)).collect();
    writeln!(out, "Not checked: {}.", not.join("; "))?;
    for finding in &check.findings {
        writeln!(out)?;
        self::finding(out, finding)?;
    }
    Ok(())
}

fn covered(covered: Covered) -> &'static str {
    match covered {
        Covered::SkillsEverywhere => "skills loaded everywhere",
        Covered::Plugins => "every plugin, with its hooks, in Claude Code, Codex and OpenCode",
        Covered::McpServers => "how each MCP server runs, with secret values hidden",
        Covered::Projects => "projects' own skills, plugins and MCP servers",
        Covered::SettingsHooks => {
            "hooks in Claude Code's and Codex's settings, yours and each project's"
        }
        Covered::CommandsAndAgents => "commands and agents, yours and each project's",
        Covered::Setup => "switches, links and leftovers",
    }
}

fn not_covered(not: NotCovered) -> &'static str {
    match not {
        NotCovered::McpValues => "the values MCP servers are given (environment and headers)",
        NotCovered::OpenCodePackages => "OpenCode plugins installed as packages",
        NotCovered::AccountConnectors => "claude.ai connectors",
        NotCovered::InstructionFiles => "instruction files (CLAUDE.md, AGENTS.md)",
        NotCovered::CommandsInSettings => {
            "commands and agents written inside settings files, and managed settings"
        }
        NotCovered::Worktrees => "worktrees of a project",
    }
}

fn why(reason: SkipReason) -> &'static str {
    match reason {
        SkipReason::Unreadable => "couldn't be read",
        SkipReason::LinkLeavesItem => "a link to something outside the folder",
        SkipReason::NotUnderstood => "sets up hooks or servers, but isn't valid JSON or TOML",
        SkipReason::Special => "not a file",
        SkipReason::GitFolder => "git history",
        SkipReason::BrokenLink => "a link to something that's gone",
        SkipReason::Package => "a package OpenCode installs itself, which iskillo doesn't open",
        SkipReason::Connector => {
            "a claude.ai connector, defined in your account, not on this computer"
        }
    }
}

/// What wasn't read: one item's files, or several items' names.
fn not_checked(items: &[NotCheckedItem]) -> Vec<String> {
    let [item] = items else {
        let names: Vec<String> = items.iter().map(|i| i.name.clone()).collect();
        return vec![first_few(&names)];
    };
    let mut lines: Vec<String> = item
        .skipped
        .iter()
        .map(|s| format!("{}: {}", s.file.shown, why(s.reason)))
        .collect();
    if item.more > 0 {
        lines.push(format!("and {} more files", item.more));
    }
    lines
}

fn finding(out: &mut dyn Write, finding: &SetupFinding) -> io::Result<()> {
    let label = format!("[{}]", finding.severity.label());
    writeln!(out, "{label:<LABEL_WIDTH$}{}", finding.title)?;
    let indent = " ".repeat(LABEL_WIDTH);
    let mut secondary = Vec::new();
    match (&finding.item, &finding.location) {
        (Some(item), Some(location)) => {
            secondary.push(format!("{} · {}", item.name, place(location)))
        }
        (None, Some(location)) => secondary.push(place(location)),
        (_, None) => {}
    }
    match &finding.kind {
        SetupFindingKind::LeftoverFolder { folder, .. } => secondary.push(folder.shown.clone()),
        SetupFindingKind::NotChecked { items } => secondary.extend(not_checked(items)),
        SetupFindingKind::DanglingLink { link, .. } => secondary.push(link.shown.clone()),
        SetupFindingKind::Mismatch { skills, .. } | SetupFindingKind::SeenTwice { skills, .. } => {
            secondary.push(first_few(skills))
        }
        _ => {}
    }
    for location in &finding.also_in {
        secondary.push(format!("also {}", place(location)));
    }
    for line in secondary {
        writeln!(out, "{indent}{line}")?;
    }
    writeln!(out, "{indent}{}", finding.explanation)?;
    if let Some(fix) = &finding.fix {
        writeln!(
            out,
            "{indent}Fix offered: {} ({}) In the app; nothing changes until you choose it.",
            fix.label, fix.outcome
        )?;
    }
    if let Some(blocked) = &finding.fix_blocked {
        writeln!(out, "{indent}No fix offered: {blocked}.")?;
    }
    Ok(())
}

/// Up to eight names, then how many more (`--json` has them all).
fn first_few(names: &[String]) -> String {
    const SHOWN: usize = 8;
    if names.len() <= SHOWN {
        return names.join(", ");
    }
    format!(
        "{} and {} more",
        names[..SHOWN].join(", "),
        names.len() - SHOWN
    )
}

fn place(location: &SetupLocation) -> String {
    match location.line {
        Some(line) => format!("{}:{line}", location.file.shown),
        None => location.file.shown.clone(),
    }
}
