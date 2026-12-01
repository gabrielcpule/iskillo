//! `iskillo plugins`: each AI tool's Plugins, grouped by marketplace, with
//! version, what each contains and whether it's on, as readable text.

use iskillo_core::Sharing;
use iskillo_core::inventory::{Problem, Scope, State};
use iskillo_core::plugins::{Contents, Installed, NoSwitch, Plugin, Plugins};
use std::io::{self, Write};

const NAME_WIDTH: usize = 44;

pub(crate) fn render(out: &mut dyn Write, plugins: &Plugins) -> io::Result<()> {
    match &plugins.scope {
        Scope::Project(folder) => writeln!(
            out,
            "Plugins in {}",
            folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| folder.display().to_string())
        )?,
        _ => writeln!(out, "Plugins, everywhere")?,
    }
    let mut hooks = false;
    for harness in &plugins.harnesses {
        let groups: Vec<_> = plugins
            .groups
            .iter()
            .filter(|g| g.harness == *harness)
            .collect();
        writeln!(out)?;
        if groups.is_empty() {
            writeln!(out, "{harness}: no plugins")?;
            continue;
        }
        writeln!(out, "{harness}")?;
        for group in groups {
            match &group.repository {
                Some(repository) => writeln!(out, "  {} ({repository})", group.marketplace)?,
                None => writeln!(out, "  {}", group.marketplace)?,
            }
            for plugin in &group.plugins {
                hooks |= plugin.contents.hooks > 0;
                let name = format!("    {}", plugin.key);
                let width = NAME_WIDTH.max(name.chars().count() + 2);
                let mut parts = vec![state(plugin)];
                if let Some(version) = &plugin.version {
                    parts.push(version.clone());
                }
                let contents = contents(&plugin.contents);
                if !contents.is_empty() {
                    parts.push(contents);
                }
                if let Some(installed) = installed(&plugin.installed) {
                    parts.push(installed);
                }
                writeln!(out, "{name:<width$}{}", parts.join("  "))?;
            }
        }
    }
    let totals: Vec<String> = plugins
        .counts()
        .iter()
        .map(|c| format!("{} of {} on in {}", c.on, c.of, c.harness))
        .collect();
    writeln!(out)?;
    writeln!(out, "{}", totals.join("; "))?;
    if hooks {
        writeln!(
            out,
            "Hooks run commands; iskillo shows them but doesn't manage them."
        )?;
    }
    for problem in &plugins.problems {
        if let Problem::UnreadableFile { file, reason } = problem {
            writeln!(out, "couldn't read {}: {reason}", file.shown)?;
        }
    }
    Ok(())
}

fn state(plugin: &Plugin) -> String {
    let on = match plugin.state {
        _ if plugin.state_unknown => "unknown",
        State::On => "on",
        State::Off => "off",
    };
    let mut words = match plugin.no_switch {
        Some(NoSwitch::CodexRemotePlugin) => {
            format!("{on} (managed elsewhere: your ChatGPT account)")
        }
        Some(NoSwitch::OpenCodeIdUnknown) => {
            format!("{on} (no switch: its code sets the id OpenCode's switch needs)")
        }
        Some(NoSwitch::OpenCodeOffElsewhere) => {
            format!("{on} (no switch: another OpenCode setting turns it off)")
        }
        Some(NoSwitch::CodexPluginsOff) => {
            format!("{on} (no switch: [features] plugins = false turns every plugin off)")
        }
        Some(NoSwitch::Organization) => {
            format!("{on} (managed elsewhere: your organization's settings)")
        }
        None => on.to_owned(),
    };
    match plugin.project.as_ref().and_then(|p| p.set_here) {
        Some(Sharing::JustMe) => words.push_str(" (just me)"),
        Some(Sharing::SharedViaGit) => words.push_str(" (shared via git)"),
        None => {}
    }
    words
}

/// "1 skill, 2 commands, 1 hook", leaving out what it doesn't have.
fn contents(contents: &Contents) -> String {
    let part = |n: usize, one: &str, many: &str| match n {
        0 => None,
        1 => Some(format!("1 {one}")),
        n => Some(format!("{n} {many}")),
    };
    [
        part(contents.skills, "skill", "skills"),
        part(contents.mcp_servers, "MCP server", "MCP servers"),
        part(contents.commands, "command", "commands"),
        part(contents.agents, "agent", "agents"),
        part(contents.hooks, "hook", "hooks"),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(", ")
}

fn installed(installed: &Installed) -> Option<String> {
    match installed {
        Installed::User => None,
        Installed::Project { project } => Some(format!("installed for {}", project.shown)),
        Installed::Local { project } => Some(format!("installed for {} (just me)", project.shown)),
    }
}
