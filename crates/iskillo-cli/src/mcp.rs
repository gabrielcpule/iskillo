//! What `iskillo list --mcp` prints: one block per place MCP Servers are
//! defined, each server's state per AI tool and how it runs, with secret
//! values already hidden by the core.

use iskillo_core::inventory::{GroupCount, State};
use iskillo_core::mcp::{McpEntry, McpGroup, McpNotPossible, McpSource, Protocol, Transport};
use iskillo_core::{Inventory, Scope, Sharing};
use std::io::{self, Write};

const NAME_WIDTH: usize = 44;

pub(crate) fn render(out: &mut dyn Write, inventory: &Inventory) -> io::Result<()> {
    let tools: Vec<String> = inventory.harnesses.iter().map(|h| h.to_string()).collect();
    let widths: Vec<usize> = tools.iter().map(|t| t.chars().count().max(9)).collect();
    let columns = |cells: Vec<String>| -> String {
        cells
            .iter()
            .zip(&widths)
            .map(|(cell, width)| format!("{cell:<width$}"))
            .collect::<Vec<_>>()
            .join("  ")
            .trim_end()
            .to_owned()
    };
    let heading = match &inventory.scope {
        Scope::Project(folder) => format!(
            "MCP servers in {}",
            folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| folder.display().to_string())
        ),
        _ => "MCP servers, everywhere".to_owned(),
    };
    row(out, &heading, &columns(tools.clone()))?;
    let mut reasons: Vec<McpNotPossible> = Vec::new();
    for group in &inventory.mcp_servers {
        writeln!(out)?;
        row(
            out,
            &label(group),
            &columns(group.counts.iter().map(count).collect()),
        )?;
        for server in &group.items {
            let states = inventory
                .harnesses
                .iter()
                .map(|&harness| match server.entry(harness) {
                    Some(entry) => {
                        if let Some(reason) = entry.not_possible
                            && !reasons.contains(&reason)
                        {
                            reasons.push(reason);
                        }
                        state(entry)
                    }
                    None => "-".to_owned(),
                })
                .collect();
            row(out, &format!("  {}", server.name), &columns(states))?;
            if let Some(entry) = server.harnesses.first() {
                writeln!(out, "    {}", runs(&entry.transport))?;
            }
        }
    }
    writeln!(out)?;
    let totals: Vec<String> = inventory
        .mcp_counts()
        .iter()
        .map(|c| format!("{} of {} on in {}", c.on, c.of, c.harness))
        .collect();
    writeln!(
        out,
        "{} MCP server{}: {}",
        inventory.all_mcp_servers().count(),
        if inventory.all_mcp_servers().count() == 1 {
            ""
        } else {
            "s"
        },
        totals.join("; ")
    )?;
    for reason in reasons {
        writeln!(out, "* {}", reason_words(reason))?;
    }
    // The same settings files hold Skill switches and MCP servers, so what
    // couldn't be read can hide MCP servers too.
    crate::list::problems(out, &inventory.problems)
}

fn row(out: &mut dyn Write, left: &str, right: &str) -> io::Result<()> {
    let width = NAME_WIDTH.max(left.chars().count() + 2);
    writeln!(out, "{left:<width$}{right}")
}

fn state(entry: &McpEntry) -> String {
    let on = match entry.state {
        State::On => "on",
        State::Off => "off",
    };
    if entry.managed_by.is_some() {
        return format!("{on} (managed elsewhere)");
    }
    if entry.not_possible.is_some() {
        return format!("{on}*");
    }
    match entry.project.as_ref().and_then(|p| p.set_here) {
        Some(Sharing::JustMe) => format!("{on} (just me)"),
        Some(Sharing::SharedViaGit) => format!("{on} (shared via git)"),
        None => on.to_owned(),
    }
}

fn label(group: &McpGroup) -> String {
    match &group.source {
        McpSource::Settings => "Your settings".to_owned(),
        McpSource::Project {
            sharing: Sharing::JustMe,
        } => "This project, just for you".to_owned(),
        McpSource::Project {
            sharing: Sharing::SharedViaGit,
        } => "This project, shared via git".to_owned(),
        McpSource::Plugin { plugin, .. } => format!("{plugin} plugin"),
        McpSource::ClaudeAi => "Your claude.ai account".to_owned(),
        McpSource::Organization => "Your organization".to_owned(),
    }
}

fn count(count: &GroupCount) -> String {
    if count.of == 0 && count.managed_elsewhere > 0 {
        "managed elsewhere".to_owned()
    } else if count.of == 0 {
        "-".to_owned()
    } else {
        format!("{} of {} on", count.on, count.of)
    }
}

/// How a server runs, in plain words.
fn runs(transport: &Transport) -> String {
    match transport {
        Transport::Command { command, args, env } => {
            let mut words = format!("runs {command}");
            for arg in args {
                words.push(' ');
                words.push_str(arg);
            }
            if !env.is_empty() {
                words.push_str(&format!(" · given {} (values hidden)", env.join(", ")));
            }
            words
        }
        Transport::Url {
            url,
            protocol,
            headers,
            token_from,
        } => {
            let mut words = format!("talks to {url}");
            if *protocol == Protocol::Sse {
                words.push_str(" (server-sent events)");
            }
            if !headers.is_empty() {
                words.push_str(&format!(" · sends {} (values hidden)", headers.join(", ")));
            }
            if let Some(var) = token_from {
                words.push_str(&format!(" · token from ${var}"));
            }
            words
        }
        Transport::Unknown => "set up in your claude.ai account".to_owned(),
    }
}

fn reason_words(reason: McpNotPossible) -> &'static str {
    match reason {
        McpNotPossible::ClaudeCodeTurnsOffPerProject => {
            "Claude Code turns MCP servers off one project at a time: add --project <path>."
        }
        McpNotPossible::ClaudeCodeOffInYourSettings => {
            "Turned off for every project in your Claude Code settings (disabledMcpjsonServers)."
        }
        McpNotPossible::OpenCodeWouldCopyTheServer => {
            "OpenCode can only turn this off for one project by copying the whole server, keys included, into the project's shared file."
        }
        McpNotPossible::CodexProjectNotTrusted => {
            "Codex ignores this project's settings until you trust the project."
        }
    }
}
