//! What `iskillo off|on`, `iskillo activity` and `iskillo undo` print: plans,
//! Activity entries and their files, in plain words.

use iskillo_core::inventory::ItemKind;
use iskillo_core::{ActivityEntry, Change, Harness, Plan, Step};
use std::io::{self, Write};

/// When a change reaches each Harness. Claude Code reads its settings when a
/// session starts. Codex's docs say "Restart Codex after changing the
/// configuration" (https://learn.chatgpt.com/docs/build-skills). OpenCode's
/// background service holds its settings until they're reloaded (`opencode
/// reload`, or Reload configuration in OpenCode); running sessions then pick
/// the change up at their next step.
pub(crate) fn takes_effect(harness: Harness) -> String {
    match harness {
        Harness::Codex => "Restart Codex to pick this up.".to_owned(),
        Harness::OpenCode => {
            "Takes effect once OpenCode reloads its settings: run opencode reload.".to_owned()
        }
        _ => format!("Takes effect in new {harness} sessions."),
    }
}

/// When a Plugin change reaches each Harness. Claude Code: "run
/// `/reload-plugins` in the session or start a new session"
/// (https://code.claude.com/docs/en/plugins/loading). Codex reads its
/// Plugins when it starts. OpenCode loads Plugins when it starts.
pub(crate) fn plugin_takes_effect(harness: Harness) -> String {
    match harness {
        Harness::ClaudeCode => {
            "Takes effect in new Claude Code sessions, or after /reload-plugins.".to_owned()
        }
        Harness::Codex => "Restart Codex to pick this up.".to_owned(),
        Harness::OpenCode => "Restart OpenCode to pick this up.".to_owned(),
    }
}

/// A step in the past tense: "Turned off chart-maker in Claude Code
/// everywhere."
pub(crate) fn done(step: &Step) -> String {
    let (verb, item) = match &step.change {
        Change::TurnOn { item } => ("Turned on", item),
        Change::TurnOff { item } => ("Turned off", item),
        Change::UseEverywhere { item } => ("Set back to the Everywhere setting:", item),
        Change::SetForProject { item } => ("Put back the project's own setting for", item),
        Change::AddToLibrary { item } => ("Added to your library:", item),
        Change::RemoveFromLibrary { item } => ("Removed from your library:", item),
        Change::Link { item } => ("Linked", item),
        Change::Unlink { item } => ("Removed the link to", item),
        Change::Uninstall { item } => ("Uninstalled", item),
        Change::Reinstall { item } => ("Put back in your library:", item),
        Change::ClearSetting { item } => ("Cleared the setting for", item),
        Change::RestoreSetting { item } => ("Put back the setting for", item),
        Change::AddItem { item } => ("Add", item),
        Change::RemoveItem { item } => ("Remove", item),
        Change::Pin { item } => ("Pinned a copy of", item),
        Change::Unpin { item } => ("Unpinned", item),
        Change::ForgetPin { item } => ("Forgot the pin of", item),
        Change::RememberPin { item } => ("Put back the pin record of", item),
    };
    match step.harness {
        Some(harness) => format!("{verb} {item} in {harness} {}.", where_(step)),
        None => format!("{verb} {item} ({}).", step.file.shown),
    }
}

fn where_(step: &Step) -> String {
    let project = step
        .project
        .as_ref()
        .and_then(|p| p.path.file_name())
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| "this project".to_owned());
    match step.sharing {
        None => "everywhere".to_owned(),
        Some(iskillo_core::Sharing::JustMe) => format!("in {project} (just me)"),
        Some(iskillo_core::Sharing::SharedViaGit) => format!("in {project} (shared via git)"),
    }
}

/// `--dry-run`: what applying the plan would do.
pub(crate) fn plan(out: &mut dyn Write, plan: &Plan) -> io::Result<()> {
    let summary = plan
        .summary
        .strip_prefix("Turn")
        .map(|rest| format!("Would turn{rest}"))
        .unwrap_or_else(|| format!("Would: {}", plan.summary));
    writeln!(out, "{summary}")?;
    for step in &plan.steps {
        let who = step.harness.map_or("Library".to_owned(), |h| h.to_string());
        writeln!(out, "  {who}: writes {}", step.file.shown)?;
    }
    for folder in &plan.folders {
        let what = match folder {
            iskillo_core::FolderWrite::AddFolder { .. } => "makes a copy at",
            iskillo_core::FolderWrite::RemoveFolder { .. } => "removes the folder",
            iskillo_core::FolderWrite::AddLink { .. } => "makes the link",
            iskillo_core::FolderWrite::RemoveLink { .. } => "removes the link",
            iskillo_core::FolderWrite::MoveAside { .. } => "keeps in iskillo's data folder",
            iskillo_core::FolderWrite::MoveBack { .. } => "puts back",
            iskillo_core::FolderWrite::MakeFolder { .. } => "makes the folder",
            iskillo_core::FolderWrite::RemoveEmptyFolder { .. } => "removes the empty folder",
        };
        writeln!(out, "  {what} {}", folder.at().shown)?;
    }
    for note in &plan.notes {
        writeln!(out, "Note: {note}")?;
    }
    writeln!(out, "Nothing was changed.")
}

/// After a change: what happened, the files written, and how to undo it.
pub(crate) fn applied(out: &mut dyn Write, entry: &ActivityEntry) -> io::Result<()> {
    for step in &entry.steps {
        writeln!(out, "{}", done(step))?;
    }
    for note in &entry.notes {
        writeln!(out, "Note: {note}")?;
    }
    for file in &entry.files {
        writeln!(out, "  Changed {} (backed up first)", file.file.shown)?;
    }
    if let Some(step) = entry
        .steps
        .iter()
        .find(|s| s.sharing == Some(iskillo_core::Sharing::SharedViaGit))
    {
        if step.harness == Some(Harness::OpenCode) {
            writeln!(
                out,
                "OpenCode has no Just me setting for a project, so this is saved in the project's own files."
            )?;
        }
        writeln!(
            out,
            "Shared via git: teammates get this once {} is committed.",
            step.file.shown
        )?;
    }
    let mut notes: Vec<String> = entry
        .steps
        .iter()
        .filter_map(|s| {
            s.harness.map(|harness| match s.kind {
                ItemKind::Plugin => plugin_takes_effect(harness),
                _ => takes_effect(harness),
            })
        })
        .collect();
    notes.dedup();
    for note in notes {
        writeln!(out, "{note}")?;
    }
    writeln!(out, "Undo with: iskillo undo {}", entry.id)
}

/// After an undo.
pub(crate) fn undone(out: &mut dyn Write, entry: &ActivityEntry) -> io::Result<()> {
    let what: Vec<String> = entry.steps.iter().map(done).collect();
    writeln!(out, "Undid #{}: {}", entry.id, what.join(" "))?;
    for file in &entry.files {
        writeln!(out, "  Restored {}", file.file.shown)?;
    }
    Ok(())
}

/// `iskillo activity`: every change, newest first, with its files.
pub(crate) fn list(out: &mut dyn Write, entries: &[ActivityEntry]) -> io::Result<()> {
    if entries.is_empty() {
        return writeln!(
            out,
            "Nothing changed yet. Turn a skill on or off and it shows up here."
        );
    }
    for entry in entries {
        let what: Vec<String> = entry.steps.iter().map(done).collect();
        let undone = match &entry.undone_at {
            Some(at) => format!("  (undone at {})", time(at)),
            None => String::new(),
        };
        // iskillo stopped (killed, the computer off) partway through it.
        let stopped = entry.unfinished && entry.undone_at.is_none();
        writeln!(
            out,
            "#{}  {}  {}{}{undone}",
            entry.id,
            time(&entry.at),
            if stopped { "Didn't finish: " } else { "" },
            what.join(" ")
        )?;
        if stopped {
            writeln!(
                out,
                "      iskillo stopped partway. Undo puts back what it changed: iskillo undo {}",
                entry.id
            )?;
        } else if entry.undoing && entry.undone_at.is_none() {
            writeln!(
                out,
                "      Its undo stopped partway. Finish it with: iskillo undo {}",
                entry.id
            )?;
        }
        for file in &entry.files {
            writeln!(out, "      {}", file.file.shown)?;
        }
    }
    Ok(())
}

/// `2026-11-25T14:03:09Z` as `2026-11-25 14:03 UTC`.
fn time(at: &str) -> String {
    match (at.get(..10), at.get(11..16)) {
        (Some(date), Some(clock)) if at.ends_with('Z') => format!("{date} {clock} UTC"),
        _ => at.to_owned(),
    }
}

/// `iskillo uninstall --dry-run`: the impact preview.
pub(crate) fn uninstall_preview(
    out: &mut dyn Write,
    preview: &iskillo_core::UninstallPlan,
) -> io::Result<()> {
    writeln!(
        out,
        "Would {}",
        preview.plan.summary.replacen("Uninstall", "uninstall", 1)
    )?;
    for harness in &preview.harnesses {
        if harness.reads_library {
            writeln!(
                out,
                "  {}: stops seeing it, because it's gone from your library.",
                harness.harness
            )?;
        }
    }
    for step in &preview.plan.steps {
        let who = step.harness.map_or("Library".to_owned(), |h| h.to_string());
        let what = match &step.change {
            Change::Uninstall { .. } if step.file == preview.folder => "removes",
            Change::Uninstall { .. } => "removes its record from",
            Change::Unlink { .. } => "removes the link",
            _ => "clears its setting in",
        };
        writeln!(out, "  {who}: {what} {}", step.file.shown)?;
    }
    for broken in &preview.broken_links {
        writeln!(
            out,
            "  Stops working in {}: the link {} will lead nowhere (iskillo leaves a project's own files alone).",
            broken.project.as_deref().unwrap_or("a project"),
            broken.link.shown
        )?;
    }
    for kept in &preview.kept {
        let why = match &kept.reason {
            iskillo_core::KeptReason::SharedViaGit => {
                "it's shared with your team via git".to_owned()
            }
            iskillo_core::KeptReason::OtherSkillsUseIt { skills } => {
                format!("it's also about {}", skills.join(", "))
            }
            iskillo_core::KeptReason::OutsideProject => "it leads outside the project".to_owned(),
            iskillo_core::KeptReason::PinnedThere => {
                "it keeps the library's copy off while the pinned copy is on".to_owned()
            }
        };
        writeln!(
            out,
            "  Stays: {}'s setting in {} ({why}).",
            kept.harness, kept.file.shown
        )?;
    }
    for pinned in &preview.pinned {
        writeln!(
            out,
            "  Stays: the copy pinned for {} at {}, which keeps working.",
            pinned.harness, pinned.copy.shown
        )?;
    }
    writeln!(
        out,
        "Every file is backed up first, and the folder is kept in iskillo's data folder: you can undo this."
    )?;
    writeln!(out, "Nothing was changed.")
}
