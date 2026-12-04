//! `iskillo bundles`: each tool recognised as a Bundle, with its parts, as
//! readable text. Skills, MCP servers and Plugins show their state per AI
//! tool; programs, hooks and instruction lines are managed outside iskillo.

use iskillo_core::bundles::{BundlePart, Bundles, Clue, HookFrom, InstructionLine, Recognised};
use iskillo_core::inventory::{Problem, Scope, State};
use std::io::{self, Write};

pub(crate) fn render(out: &mut dyn Write, bundles: &Bundles) -> io::Result<()> {
    match &bundles.scope {
        Scope::Project(folder) => writeln!(
            out,
            "Bundles in {}",
            folder
                .file_name()
                .map(|n| n.to_string_lossy().into_owned())
                .unwrap_or_else(|| folder.display().to_string())
        )?,
        _ => writeln!(out, "Bundles, everywhere")?,
    }
    if bundles.bundles.is_empty() {
        writeln!(out)?;
        writeln!(out, "No bundles found.")?;
    }
    for bundle in &bundles.bundles {
        writeln!(out)?;
        let how = match &bundle.recognised {
            Recognised::Known { repository } => repository.clone(),
            Recognised::Guessed { clue } => match clue {
                Clue::PluginWithProgramAndHooks | Clue::IncludeAndProgram => "guessed".into(),
            },
        };
        writeln!(out, "{} ({how})", bundle.name)?;
        for part in &bundle.parts {
            writeln!(out, "  {}", line(part))?;
        }
    }
    for problem in &bundles.problems {
        if let Problem::UnreadableFile { file, reason } = problem {
            writeln!(out, "couldn't read {}: {reason}", file.shown)?;
        }
    }
    Ok(())
}

fn on(state: State) -> &'static str {
    match state {
        State::On => "on",
        State::Off => "off",
    }
}

fn line(part: &BundlePart) -> String {
    const OUTSIDE: &str = "managed outside iskillo";
    match part {
        BundlePart::Program { name, at } => format!("program {name}  {}  {OUTSIDE}", at.shown),
        BundlePart::Plugin { plugin } => format!(
            "plugin {}  {} in {}",
            plugin.key,
            on(plugin.state),
            plugin.harness
        ),
        BundlePart::Skill { item } => {
            let states: Vec<String> = item
                .harnesses
                .iter()
                .map(|e| format!("{} in {}", on(e.state), e.harness))
                .collect();
            format!("skill {}  {}", item.name, states.join(", "))
        }
        BundlePart::McpServer { server } => {
            let states: Vec<String> = server
                .harnesses
                .iter()
                .map(|e| format!("{} in {}", on(e.state), e.harness))
                .collect();
            format!("MCP server {}  {}", server.name, states.join(", "))
        }
        BundlePart::Hook {
            harness,
            event,
            from,
        } => {
            let place = match from {
                HookFrom::Plugin { plugin } => format!("comes with {plugin}"),
                HookFrom::Settings { file } => file.shown.clone(),
            };
            let when = match event {
                Some(event) => format!("hook on {event}"),
                None => "a hook".to_string(),
            };
            format!("{when} in {harness}  {place}  {OUTSIDE}")
        }
        BundlePart::Instructions {
            harness,
            line,
            file,
        } => {
            let what = match line {
                InstructionLine::Include { file } => format!("@{file} line"),
                InstructionLine::Section { heading } => format!("{heading} section"),
            };
            format!("{what} for {harness}  {}  {OUTSIDE}", file.shown)
        }
    }
}
