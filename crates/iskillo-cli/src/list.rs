//! The inventory `iskillo list` prints, as readable text: one block per
//! Source group with "x of y on" per AI tool, then each Skill's state.

use iskillo_core::inventory::{GroupCount, Placement, Problem, Source, SourceGroup, State};
use iskillo_core::{Inventory, Scope, Sharing};
use std::io::{self, Write};

/// Width of the name column, so states line up.
const NAME_WIDTH: usize = 44;

pub(crate) fn render(out: &mut dyn Write, inventory: &Inventory) -> io::Result<()> {
    let tools: Vec<String> = inventory.harnesses.iter().map(|h| h.to_string()).collect();
    // Each AI tool's cells are padded to its name, so the columns line up.
    let columns = |cells: Vec<String>| -> String {
        let padded: Vec<String> = cells
            .iter()
            .zip(&tools)
            .map(|(cell, tool)| format!("{cell:<width$}", width = tool.chars().count()))
            .collect();
        padded.join("  ").trim_end().to_owned()
    };
    let heading = match &inventory.scope {
        Scope::Project(folder) => format!(
            "Skills in {}",
            folder
                .file_name()
                .map(|name| name.to_string_lossy().into_owned())
                .unwrap_or_else(|| folder.display().to_string())
        ),
        _ => "Skills, everywhere".to_owned(),
    };
    row(out, &heading, &tools.join("  "))?;
    let in_project = matches!(inventory.scope, Scope::Project(_));
    if in_project {
        writeln!(
            out,
            "A plain on or off follows your Everywhere setting; this project's own settings say who they reach."
        )?;
    }
    for group in &inventory.skills {
        writeln!(out)?;
        let title = match &group.place {
            Some(place) => format!("{} ({})", label(group), place.shown),
            None => label(group),
        };
        row(
            out,
            &title,
            &columns(group.counts.iter().map(count).collect()),
        )?;
        for item in &group.items {
            let states: Vec<String> = inventory
                .harnesses
                .iter()
                .map(|&harness| match item.entry(harness) {
                    Some(entry) => {
                        let state = match (entry.state, entry.placement) {
                            (State::On, Placement::ManagedElsewhere) => "on (managed elsewhere)",
                            (State::Off, Placement::ManagedElsewhere) => "off (managed elsewhere)",
                            (State::On, _) => "on",
                            (State::Off, _) => "off",
                        };
                        let state = match entry.project.as_ref().and_then(|p| p.set_here) {
                            Some(Sharing::JustMe) => format!("{state} (just me)"),
                            Some(Sharing::SharedViaGit) => format!("{state} (shared via git)"),
                            None => state.to_owned(),
                        };
                        // A pin is Everywhere-only (#82): in a Project, its
                        // copy's cell says so next to the state it has here.
                        if in_project && entry.placement == Placement::Pinned {
                            format!("{state}, pinned Everywhere")
                        } else {
                            state
                        }
                    }
                    None => "-".to_owned(),
                })
                .collect();
            row(out, &format!("  {}", item.name), &columns(states))?;
        }
    }
    writeln!(out)?;
    let total = inventory.all_skills().count();
    let totals: Vec<String> = inventory
        .skill_counts()
        .iter()
        .map(|c| {
            let managed = if c.managed_elsewhere > 0 {
                format!(" ({} managed elsewhere)", c.managed_elsewhere)
            } else {
                String::new()
            };
            format!("{} of {} on in {}{managed}", c.on, c.of, c.harness)
        })
        .collect();
    writeln!(
        out,
        "{total} skill{}: {}",
        if total == 1 { "" } else { "s" },
        totals.join("; ")
    )?;
    for count in &inventory.seen_twice {
        if count.skills > 0 {
            writeln!(
                out,
                "{} sees {} skill{} twice: through more than one folder.",
                count.harness,
                count.skills,
                if count.skills == 1 { "" } else { "s" }
            )?;
        }
    }
    if in_project {
        pinned_everywhere(out, inventory)?;
    }
    problems(out, &inventory.problems)
}

/// In a Project, each pinned copy in plain words: a pin is set for every
/// Project at once (Pinned Everywhere), so it can't be set or changed for
/// this one (#82; see docs/architecture/pins.md). A copy whose Library Skill
/// is gone names Remove the copy instead of Unpin.
fn pinned_everywhere(out: &mut dyn Write, inventory: &Inventory) -> io::Result<()> {
    let pinned: Vec<_> = inventory
        .all_skills()
        .flat_map(|item| {
            item.harnesses
                .iter()
                .filter(|entry| entry.placement == Placement::Pinned)
                .map(move |entry| (item, entry))
        })
        .collect();
    if pinned.is_empty() {
        return Ok(());
    }
    writeln!(out)?;
    writeln!(
        out,
        "Pinned Everywhere: a pin is the same in every project, so it can't be set or changed for this one."
    )?;
    for (item, entry) in pinned {
        let tool = tool_flag(entry.harness);
        // Uninstalled since: Unpin has nothing to go back to (#82).
        let how = if entry.library_gone {
            format!(
                "its library skill is gone, so `iskillo unpin {} --tool {tool} --remove` removes the copy",
                item.name
            )
        } else {
            format!(
                "`iskillo unpin {} --tool {tool}` unpins it Everywhere",
                item.name
            )
        };
        writeln!(
            out,
            "  {} in {}: the frozen copy at {} ({how})",
            item.name, entry.harness, item.folder.shown
        )?;
    }
    Ok(())
}

/// What couldn't be read, under a heading; nothing when all could.
pub(crate) fn problems(out: &mut dyn Write, problems: &[Problem]) -> io::Result<()> {
    if problems.is_empty() {
        return Ok(());
    }
    writeln!(out)?;
    writeln!(out, "Problems")?;
    for problem in problems {
        match problem {
            Problem::DanglingLink { link, target, .. } => writeln!(
                out,
                "  {} points to a folder that's gone: {target}",
                link.shown
            )?,
            Problem::UnreadableFile { file, reason } => {
                writeln!(out, "  couldn't read {}: {reason}", file.shown)?
            }
            Problem::PinnedCopyReplaced {
                harness,
                skill,
                copy,
                replaced_by_link,
            } => writeln!(
                out,
                "  {}: pin it again, or forget the pin with `iskillo unpin {skill} --tool {} --forget`",
                if *replaced_by_link {
                    format!(
                        "npx skills replaced the copy of {skill} pinned for {harness} ({}) with its link again",
                        copy.shown
                    )
                } else {
                    format!(
                        "the copy of {skill} pinned for {harness} ({}) is gone",
                        copy.shown
                    )
                },
                tool_flag(*harness)
            )?,
        }
    }
    Ok(())
}

/// `left` padded to the name column (with at least two spaces), then `right`.
fn row(out: &mut dyn Write, left: &str, right: &str) -> io::Result<()> {
    let width = NAME_WIDTH.max(left.chars().count() + 2);
    writeln!(out, "{left:<width$}{right}")
}

fn label(group: &SourceGroup) -> String {
    match &group.source {
        Source::NpxSkills { repository, .. } => format!("{repository}, via npx skills"),
        Source::Library => "Skills library, origin unknown".to_owned(),
        Source::Orchestra => "Orchestra".to_owned(),
        Source::Folder => "Folders you added".to_owned(),
        Source::Project => "This project's own skills".to_owned(),
        Source::Plugin { plugin, .. } => format!("{plugin} plugin"),
    }
}

fn count(count: &GroupCount) -> String {
    if count.of == 0 && count.managed_elsewhere > 0 {
        "managed elsewhere".to_owned()
    } else if count.of == 0 {
        // The AI tool doesn't see any of the group.
        "-".to_owned()
    } else {
        format!("{} of {} on", count.on, count.of)
    }
}

/// The `--tool` value for `harness`.
fn tool_flag(harness: iskillo_core::Harness) -> &'static str {
    match harness {
        iskillo_core::Harness::ClaudeCode => "claude",
        iskillo_core::Harness::Codex => "codex",
        iskillo_core::Harness::OpenCode => "opencode",
    }
}
