//! The parts of a Bundle iskillo doesn't manage: hooks in the AI tools'
//! settings, lines in their instruction files, and programs. Read only, each
//! file through [`crate::read`] (a Project's through its [`Fence`]) and
//! parsed through [`crate::parse`]; a program is only looked for (a file
//! with its name exists), never read or run.
//!
//! Where each AI tool keeps these:
//!
//! - Claude Code: hooks under `hooks.<event>[].hooks[].command` in
//!   `~/.claude/settings.json`, and in a Project's `.claude/settings.json`
//!   and `.claude/settings.local.json`
//!   (<https://code.claude.com/docs/en/hooks>); instructions in
//!   `~/.claude/CLAUDE.md`, and a Project's `CLAUDE.md`, `.claude/CLAUDE.md`
//!   and `CLAUDE.local.md`, which include other files with `@path`
//!   (<https://code.claude.com/docs/en/memory>).
//! - Codex: hooks in `hooks.json` in its settings folder, the same shape
//!   (openai/codex `codex-rs/hooks/src/engine/discovery.rs`
//!   `load_hooks_json`, 5364d3a, December 2026): `~/.codex/hooks.json`, and a
//!   Project's `.codex/hooks.json`. Its `AGENTS.md` (`~/.codex/AGENTS.md`, a
//!   Project's `AGENTS.md`) is read for the lines tools such as RTK add
//!   there (rtk-ai/rtk `src/hooks/init/codex.rs`).
//! - OpenCode: its Plugins are code, listed with the Plugins; nothing here.

use super::{HookFrom, InstructionLine};
use crate::detect::Homes;
use crate::inventory::Problem;
use crate::inventory::folder::shown;
use crate::read::{self, Fence};
use crate::{Harness, Platform, ShownPath};
use std::path::{Path, PathBuf};

/// A hook command found in a settings file. The command is matched against
/// the definitions and never leaves this module's caller.
pub(crate) struct Hook {
    pub(crate) harness: Harness,
    /// See [`hook_event`].
    pub(crate) event: Option<String>,
    pub(crate) command: String,
    pub(crate) file: ShownPath,
}

impl Hook {
    pub(crate) fn from(&self) -> HookFrom {
        HookFrom::Settings {
            file: self.file.clone(),
        }
    }
}

/// An `@` include or a heading in an instruction file.
pub(crate) struct Line {
    pub(crate) harness: Harness,
    pub(crate) line: InstructionLine,
    pub(crate) file: ShownPath,
}

/// What [`read_outside`] found.
#[derive(Default)]
pub(crate) struct Outside {
    pub(crate) hooks: Vec<Hook>,
    pub(crate) lines: Vec<Line>,
}

/// Most hook commands read from one file; past it the rest are left out.
const MAX_HOOKS: usize = 500;
/// Most lines kept from one instruction file.
const MAX_LINES: usize = 200;
/// How many entries of a Plugin's `bin` folder are looked at.
const MAX_BIN_SCAN: usize = 1024;
/// How many programs a Plugin's `bin` folder gives, at most.
const MAX_BIN_ENTRIES: usize = 64;

/// Hook files, then instruction files, each with its Harness.
pub(crate) type Files = (Vec<(Harness, PathBuf)>, Vec<(Harness, PathBuf)>);

/// The user's hook files and instruction files, with their Harness (Codex's
/// in `$CODEX_HOME` when that's set: see [`Homes::join`]).
pub(crate) fn user_files(home: &Homes) -> Files {
    let claude = home.join(".claude");
    let codex = home.join(".codex");
    (
        vec![
            (Harness::ClaudeCode, claude.join("settings.json")),
            (Harness::Codex, codex.join("hooks.json")),
        ],
        vec![
            (Harness::ClaudeCode, claude.join("CLAUDE.md")),
            (Harness::Codex, codex.join("AGENTS.md")),
        ],
    )
}

/// A Project's own hook files and instruction files, with their Harness.
pub(crate) fn project_files(project: &Path) -> Files {
    let dot_claude = project.join(".claude");
    (
        vec![
            (Harness::ClaudeCode, dot_claude.join("settings.json")),
            (Harness::ClaudeCode, dot_claude.join("settings.local.json")),
            (Harness::Codex, project.join(".codex").join("hooks.json")),
        ],
        vec![
            (Harness::ClaudeCode, project.join("CLAUDE.md")),
            (Harness::ClaudeCode, dot_claude.join("CLAUDE.md")),
            (Harness::ClaudeCode, project.join("CLAUDE.local.md")),
            (Harness::Codex, project.join("AGENTS.md")),
        ],
    )
}

/// Reads the hooks and instruction lines for the user and, with `project`,
/// for that Project too (fenced to it).
pub(crate) fn read_outside(
    home: &Homes,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Outside {
    let mut outside = Outside::default();
    let (hook_files, instruction_files) = user_files(home);
    let user = Fence::none();
    let mut places = vec![(hook_files, instruction_files, user)];
    if let Some(project) = project {
        let (hook_files, instruction_files) = project_files(project);
        places.push((hook_files, instruction_files, Fence::of(home, project)));
    }
    for (hook_files, instruction_files, fence) in &places {
        for (harness, file) in hook_files {
            hooks_in(home, *harness, file, fence, &mut outside.hooks, problems);
        }
        for (harness, file) in instruction_files {
            lines_in(home, *harness, file, fence, &mut outside.lines, problems);
        }
    }
    outside
}

fn hooks_in(
    home: &Path,
    harness: Harness,
    file: &Path,
    fence: &Fence,
    hooks: &mut Vec<Hook>,
    problems: &mut Vec<Problem>,
) {
    let text = match fence.text(file, read::SETTINGS) {
        Ok(Some(text)) => text,
        Ok(None) => return,
        Err(refused) => {
            problems.push(Problem::UnreadableFile {
                file: shown(home, file),
                reason: refused.to_string(),
            });
            return;
        }
    };
    let value: serde_json::Value = match crate::parse::json(&text) {
        Ok(value) => value,
        Err(failure) => {
            problems.push(Problem::UnreadableFile {
                file: shown(home, file),
                reason: failure.to_string(),
            });
            return;
        }
    };
    let Some(events) = value.get("hooks").and_then(|h| h.as_object()) else {
        return;
    };
    let mut found = 0;
    for (event, groups) in events {
        for group in groups.as_array().into_iter().flatten() {
            for hook in group
                .get("hooks")
                .and_then(|h| h.as_array())
                .into_iter()
                .flatten()
            {
                let Some(command) = hook.get("command").and_then(|c| c.as_str()) else {
                    continue;
                };
                if found == MAX_HOOKS {
                    return;
                }
                found += 1;
                hooks.push(Hook {
                    harness,
                    event: hook_event(event),
                    command: command.to_string(),
                    file: shown(home, file),
                });
            }
        }
    }
}

fn lines_in(
    home: &Path,
    harness: Harness,
    file: &Path,
    fence: &Fence,
    lines: &mut Vec<Line>,
    problems: &mut Vec<Problem>,
) {
    let text = match fence.text(file, read::SETTINGS) {
        Ok(Some(text)) => text,
        Ok(None) => return,
        Err(refused) => {
            problems.push(Problem::UnreadableFile {
                file: shown(home, file),
                reason: refused.to_string(),
            });
            return;
        }
    };
    let mut in_code = false;
    let mut kept = 0;
    for raw in text.lines() {
        let line = raw.trim();
        if line.starts_with("```") || line.starts_with("~~~") {
            in_code = !in_code;
            continue;
        }
        if in_code || kept == MAX_LINES {
            continue;
        }
        let mut found = includes(line)
            .map(|file| InstructionLine::Include { file })
            .collect::<Vec<_>>();
        if let Some(heading) = heading(line) {
            found.push(InstructionLine::Section { heading });
        }
        for line in found {
            kept += 1;
            lines.push(Line {
                harness,
                line,
                file: shown(home, file),
            });
        }
    }
}

/// The file names `line` includes with `@path` (outside inline code), when
/// they're plain names: letters, digits, `.`, `_` and `-`, ending `.md`.
/// Only names are kept, never the rest of the line.
fn includes(line: &str) -> impl Iterator<Item = String> + '_ {
    let mut in_code = false;
    line.split_inclusive(char::is_whitespace)
        .filter_map(move |word| {
            let ticks = word.matches('`').count();
            let skip = in_code || word.starts_with('`');
            if ticks % 2 == 1 {
                in_code = !in_code;
            }
            let word = word.trim();
            let path = word.strip_prefix('@').filter(|_| !skip)?;
            let name = path.rsplit(['/', '\\']).next()?;
            let name = name.trim_end_matches([',', ';', ')', '.']);
            let name = if name.ends_with(".md") || name.ends_with(".MD") {
                name
            } else {
                return None;
            };
            plain_name(name).then(|| name.to_string())
        })
}

/// The text of a Markdown heading on `line`, when it's a plain name.
fn heading(line: &str) -> Option<String> {
    let rest = line.trim_start_matches('#');
    let level = line.len() - rest.len();
    if !(1..=6).contains(&level) || !rest.starts_with(char::is_whitespace) {
        return None;
    }
    let text = rest.trim();
    plain_name(text).then(|| text.to_string())
}

/// The hook events Claude Code and Codex document. Codex's are its
/// `hook_event_name_label` (openai/codex `codex-rs/hooks/src/engine/dispatcher.rs`
/// at 5364d3a80e08998a55f1d7929c4d8c1568475430); Claude Code's are from its
/// hooks reference (code.claude.com/docs/en/hooks).
const HOOK_EVENTS: &[&str] = &[
    "PreToolUse",
    "PermissionRequest",
    "PostToolUse",
    "PostToolUseFailure",
    "PreCompact",
    "PostCompact",
    "PreModelRequest",
    "PostModelRequest",
    "SessionStart",
    "SessionEnd",
    "UserPromptSubmit",
    "Notification",
    "SubagentStart",
    "SubagentStop",
    "Stop",
    "Interrupt",
];

/// `name` when it's a hook event a Harness documents, else `None`: an event
/// is a key in a file iskillo doesn't control, so it can hold anything, and
/// only a known name may reach a front end.
pub(crate) fn hook_event(name: &str) -> Option<String> {
    HOOK_EVENTS.contains(&name).then(|| name.to_string())
}

fn plain_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '_' | '-'))
}

/// Finds programs by name in folders, the way a shell would on `PATH`, but
/// only checks that a file of that name exists: nothing is read or run.
pub(crate) struct Programs {
    folders: Vec<PathBuf>,
    platform: Platform,
}

impl Programs {
    /// The folders in `folders` (the `PATH`), then the user's own program
    /// folders that tools commonly install into whether or not the app was
    /// started with them on its `PATH`: `~/.local/bin` (uv, pipx) and
    /// `~/.cargo/bin` (cargo).
    pub(crate) fn new(home: &Path, folders: &[PathBuf], platform: Platform) -> Programs {
        let mut all: Vec<PathBuf> = folders.to_vec();
        for own in [
            home.join(".local").join("bin"),
            home.join(".cargo").join("bin"),
        ] {
            if !all.contains(&own) {
                all.push(own);
            }
        }
        Programs {
            folders: all,
            platform,
        }
    }

    /// Where the program `name` is, when one of the folders has a file of
    /// that name (on Windows also with `.exe`, `.cmd` or `.bat`).
    pub(crate) fn find(&self, name: &str) -> Option<PathBuf> {
        if !plain_name(name) {
            return None;
        }
        let names: Vec<String> = match self.platform {
            Platform::Windows => ["", ".exe", ".cmd", ".bat"]
                .iter()
                .map(|ext| format!("{name}{ext}"))
                .collect(),
            _ => vec![name.to_string()],
        };
        self.folders.iter().find_map(|folder| {
            names
                .iter()
                .map(|n| folder.join(n))
                .find(|path| path.is_file())
        })
    }
}

/// The names of the files in a Plugin's `bin` folder (names only, a few at
/// most, the same ones every time), which are programs it brings. A link
/// counts only when it leads to a file inside the Plugin's folder.
pub(crate) fn bin_programs(plugin_folder: &Path) -> Vec<(String, PathBuf)> {
    let bin = plugin_folder.join("bin");
    let Ok(entries) = std::fs::read_dir(&bin) else {
        return Vec::new();
    };
    let inside = std::fs::canonicalize(plugin_folder).ok();
    let mut programs: Vec<(String, PathBuf)> = entries
        .take(MAX_BIN_SCAN)
        .flatten()
        .filter_map(|entry| {
            let name = entry.file_name().to_str()?.to_string();
            plain_name(&name).then(|| (name, entry.path()))
        })
        .filter(|(_, path)| match std::fs::symlink_metadata(path) {
            Ok(meta) if meta.file_type().is_file() => true,
            Ok(meta) if meta.file_type().is_symlink() => {
                let (Some(inside), Ok(target)) = (&inside, std::fs::canonicalize(path)) else {
                    return false;
                };
                target.starts_with(inside) && target.is_file()
            }
            _ => false,
        })
        .collect();
    programs.sort();
    programs.truncate(MAX_BIN_ENTRIES);
    programs
}

/// `name` without the extension a program file may have (`.sh`, `.exe`,
/// `.cmd`, `.bat`, `.js`, `.py`, `.ps1`).
pub(crate) fn program_stem(name: &str) -> &str {
    for ext in [".sh", ".exe", ".cmd", ".bat", ".js", ".py", ".ps1"] {
        if let Some(stem) = name.strip_suffix(ext) {
            return stem;
        }
    }
    name
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_includes_by_file_name_only() {
        let found: Vec<String> = includes("See @RTK.md and @/home/sam/.codex/RTK.md.").collect();
        assert_eq!(found, ["RTK.md", "RTK.md"]);
        assert_eq!(includes("`@RTK.md` is inline code").count(), 0);
        assert_eq!(includes("mail me @sam").count(), 0);
        assert_eq!(includes("@notes/my file.md").count(), 0);
    }

    #[test]
    fn a_plugins_programs_are_the_same_every_time_and_never_lead_outside_it() {
        let root = tempfile::tempdir().expect("temp dir");
        let plugin = root.path().join("plugin");
        let bin = plugin.join("bin");
        std::fs::create_dir_all(bin.join("a-folder")).expect("folders");
        for n in (0..70).rev() {
            std::fs::write(bin.join(format!("p{n:02}")), "").expect("program");
        }
        let names: Vec<String> = bin_programs(&plugin).into_iter().map(|(n, _)| n).collect();
        let expected: Vec<String> = (0..64).map(|n| format!("p{n:02}")).collect();
        assert_eq!(names, expected);

        #[cfg(unix)]
        {
            let lone = root.path().join("lone");
            let bin = lone.join("bin");
            std::fs::create_dir_all(&bin).expect("folders");
            std::fs::write(root.path().join("outside"), "").expect("file");
            std::fs::write(lone.join("inside"), "").expect("file");
            std::os::unix::fs::symlink(root.path().join("outside"), bin.join("away"))
                .expect("link");
            std::os::unix::fs::symlink(lone.join("inside"), bin.join("here")).expect("link");
            let names: Vec<String> = bin_programs(&lone).into_iter().map(|(n, _)| n).collect();
            assert_eq!(names, ["here"]);
        }
    }

    #[test]
    fn finds_plain_headings() {
        assert_eq!(heading("## graphify").as_deref(), Some("graphify"));
        assert_eq!(heading("#graphify"), None);
        assert_eq!(heading("## a sentence, not a name"), None);
    }
}
