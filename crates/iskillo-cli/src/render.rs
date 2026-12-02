//! The Safety Report as readable text, in the order the Safety Check screen
//! shows it: verdict, what it can do, Findings, what's inside, who made it.

use iskillo_core::SafetyReport;
use iskillo_core::safety::{Finding, Location};
use std::io::{self, Write};

/// Width of the `[High risk]` column, so text lines up.
const LABEL_WIDTH: usize = 13;

/// Files named in one line before "and 3 more".
const MAX_NAMED: usize = 5;

pub(crate) fn report(out: &mut dyn Write, report: &SafetyReport) -> io::Result<()> {
    let source = &report.source;
    let inventory = &report.inventory;
    let name = match (inventory.plugins.as_slice(), inventory.skills.as_slice()) {
        ([plugin], _) => plugin.name.clone(),
        ([], [skill]) => skill.name.clone(),
        _ => source.repository.clone(),
    };
    let place = match &source.subfolder {
        Some(folder) => format!("{} ({folder})", source.link),
        None => source.link.clone(),
    };
    writeln!(out, "{name} · {place}")?;
    writeln!(
        out,
        "Checked commit {} ({}). This exact version is what gets installed.",
        source.commit, source.reference
    )?;
    writeln!(out)?;
    writeln!(out, "{}", report.verdict.headline)?;
    writeln!(out, "{}", report.verdict.install_note)?;

    writeln!(out)?;
    writeln!(out, "What it can do once it's on")?;
    for line in &report.can_do {
        writeln!(out, "  {}{}", label(line.rating.label()), line.text)?;
    }

    writeln!(out)?;
    if report.findings.is_empty() {
        writeln!(out, "Findings: none")?;
    } else {
        writeln!(out, "Findings ({})", report.findings.len())?;
        for finding in &report.findings {
            self::finding(out, finding)?;
        }
    }

    writeln!(out)?;
    writeln!(out, "What's inside")?;
    for plugin in &inventory.plugins {
        let version = plugin
            .version
            .as_ref()
            .map(|v| format!(" {v}"))
            .unwrap_or_default();
        item(
            out,
            "Plugin",
            &format!("{}{version} ({})", plugin.name, plugin.manifest),
        )?;
    }
    for skill in &inventory.skills {
        item(out, "Skill", &format!("{} ({})", skill.name, skill.path))?;
    }
    for server in &inventory.mcp_servers {
        let transport = serde_json::to_value(server.transport)
            .ok()
            .and_then(|v| v.as_str().map(str::to_string))
            .unwrap_or_default();
        let target = server
            .command
            .as_deref()
            .or(server.url.as_deref())
            .unwrap_or("");
        item(
            out,
            "MCP server",
            &format!("{} ({transport}): {target} ({})", server.name, server.file),
        )?;
    }
    for hook in &inventory.hooks {
        let when = match &hook.matcher {
            Some(matcher) => format!("{}, {matcher}", hook.event),
            None => hook.event.clone(),
        };
        item(
            out,
            "Hook",
            &format!("{when}: {} ({}:{})", hook.command, hook.file, hook.line),
        )?;
    }
    for script in &inventory.scripts {
        item(out, "Script", script)?;
    }
    for binary in &inventory.binaries {
        item(out, "Binary", binary)?;
    }
    writeln!(
        out,
        "  {} file{} in all",
        inventory.files,
        if inventory.files == 1 { "" } else { "s" }
    )?;

    writeln!(out)?;
    writeln!(out, "Who made it")?;
    let width = report
        .signals
        .rows
        .iter()
        .map(|r| r.label.len())
        .max()
        .unwrap_or(0)
        + 2;
    for row in &report.signals.rows {
        let flag = if row.flagged { "  (!)" } else { "" };
        writeln!(out, "  {:width$}{}{flag}", row.label, row.value)?;
    }
    writeln!(out, "  {}", report.signals.reading)?;

    writeln!(out)?;
    checked(out, report)
}

/// What was checked and what wasn't, never claiming more than was read.
fn checked(out: &mut dyn Write, report: &SafetyReport) -> io::Result<()> {
    let coverage = &report.coverage;
    let things = report.checked.join(", ");
    // Images and media were only searched, so they aren't counted as read.
    let not_checked = coverage.not_checked.len() + coverage.unlisted;
    if not_checked == 0 {
        writeln!(out, "Checked: {things}")?;
    } else {
        let all = coverage.read + coverage.searched + not_checked;
        writeln!(out, "Checked in {} of {all} files: {things}", coverage.read)?;
    }
    match coverage.searched {
        0 => {}
        1 => writeln!(
            out,
            "1 image, font or media file was only searched for hidden commands"
        )?,
        n => writeln!(
            out,
            "{n} images, fonts or media files were only searched for hidden commands"
        )?,
    }
    let names = |files: &mut dyn Iterator<Item = &str>, count: usize| {
        let mut names = files.take(MAX_NAMED).collect::<Vec<_>>().join(", ");
        if count > MAX_NAMED {
            names.push_str(&format!(" and {} more", count - MAX_NAMED));
        }
        names
    };
    if not_checked > 0 {
        writeln!(
            out,
            "{not_checked} file{} checked: {}",
            if not_checked == 1 {
                " wasn't"
            } else {
                "s weren't"
            },
            names(
                &mut coverage.not_checked.iter().map(|n| n.file.as_str()),
                not_checked
            )
        )?;
    }
    let left_out = coverage.left_out.len();
    if left_out > 0 {
        writeln!(
            out,
            "{left_out} file{} be installed: {}",
            if left_out == 1 { " won't" } else { "s won't" },
            names(&mut coverage.left_out.iter().map(String::as_str), left_out)
        )?;
    }
    Ok(())
}

fn finding(out: &mut dyn Write, finding: &Finding) -> io::Result<()> {
    let indent = " ".repeat(2 + LABEL_WIDTH);
    writeln!(
        out,
        "  {}{}",
        label(finding.severity.label()),
        finding.title
    )?;
    writeln!(out, "{indent}{}", finding.explanation)?;
    if let Some(location) = &finding.location {
        // Other lines in the same file go on the same line: "SKILL.md:34, 36".
        let mut lines: Vec<String> = location.line.iter().map(usize::to_string).collect();
        let mut elsewhere: Vec<&Location> = Vec::new();
        for other in &finding.also_in {
            match other.line {
                Some(line) if other.file == location.file => lines.push(line.to_string()),
                _ => elsewhere.push(other),
            }
        }
        if lines.is_empty() {
            writeln!(out, "{indent}{}", location.file)?;
        } else {
            writeln!(out, "{indent}{}:{}", location.file, lines.join(", "))?;
        }
        for other in elsewhere {
            writeln!(out, "{indent}also {}", place(other))?;
        }
    }
    Ok(())
}

fn place(location: &Location) -> String {
    match location.line {
        Some(line) => format!("{}:{line}", location.file),
        None => location.file.clone(),
    }
}

fn item(out: &mut dyn Write, kind: &str, text: &str) -> io::Result<()> {
    writeln!(out, "  {kind:<12}{text}")
}

fn label(text: &str) -> String {
    format!("{:<LABEL_WIDTH$}", format!("[{text}]"))
}
