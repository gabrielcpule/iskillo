//! Detecting the Harnesses on the machine, and the AI tools iskillo noticed
//! but doesn't support yet.

use crate::{Harness, HarnessCommand, HarnessRunner};
use serde::Serialize;
use std::path::{Path, PathBuf};

/// What iskillo found out about the AI tools in the home folder.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Detection {
    /// Every supported Harness, installed or not, in [`Harness`] order.
    pub harnesses: Vec<DetectedHarness>,
    /// AI tools found on the machine that iskillo doesn't support yet.
    pub unsupported: Vec<UnsupportedTool>,
}

/// One supported Harness, as found on the machine.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DetectedHarness {
    pub harness: Harness,
    /// Whether its settings were found or its command line answered.
    pub installed: bool,
    /// The version it reports, when it could be asked.
    pub version: Option<String>,
    /// Where its settings live, most important first. Empty when none exist.
    pub config: Vec<ShownPath>,
    /// Its official install page, for when it isn't installed.
    pub install_url: &'static str,
}

/// An AI tool iskillo noticed but doesn't support yet, such as Continue.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct UnsupportedTool {
    pub name: &'static str,
    /// The folder that gave it away.
    pub folder: ShownPath,
}

/// A file or folder in the home, with the short form shown to people.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, serde::Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ShownPath {
    pub path: PathBuf,
    /// The path from the home folder, like `~/.codex/config.toml`.
    pub shown: String,
}

/// Where a Harness keeps its settings and Skills, relative to the home, with
/// `/`, as the defaults put them: found through [`Homes::join`], which
/// follows `$CODEX_HOME` and `$XDG_CONFIG_HOME`. The one table of
/// per-Harness facts: detection and the inventory both read it.
pub(crate) struct Description {
    pub(crate) harness: Harness,
    /// Its command line, asked for `--version`.
    program: &'static str,
    /// The folder that holds its settings.
    pub(crate) folder: &'static str,
    /// Its main config files (and folders), in the order they're shown. When
    /// none exist but `folder` does, the folder is shown instead.
    config: &'static [&'static str],
    install_url: &'static str,
    /// The folders it loads Global Skills from, its own folder first. A Skill
    /// in a later folder may also be seen through an earlier one.
    pub(crate) skill_folders: &'static [&'static str],
    /// The file that holds its Global Skill on/off switches (ADR 0002).
    pub(crate) skill_switches: &'static str,
}

const HARNESSES: [Description; 3] = [
    Description {
        harness: Harness::ClaudeCode,
        program: "claude",
        folder: ".claude",
        config: &[".claude", ".claude.json"],
        install_url: "https://code.claude.com/docs/en/setup",
        skill_folders: &[".claude/skills"],
        // `skillOverrides: { "<name>": "off" }`.
        skill_switches: ".claude/settings.json",
    },
    Description {
        harness: Harness::Codex,
        program: "codex",
        folder: ".codex",
        config: &[".codex/config.toml"],
        install_url: "https://developers.openai.com/codex/cli",
        // Codex reads the Library natively.
        skill_folders: &[".agents/skills", ".codex/skills"],
        // `[[skills.config]] enabled = false` (verify before writing it).
        skill_switches: ".codex/config.toml",
    },
    Description {
        harness: Harness::OpenCode,
        program: "opencode",
        folder: ".config/opencode",
        config: &[
            ".config/opencode/opencode.jsonc",
            ".config/opencode/opencode.json",
        ],
        install_url: "https://opencode.ai/docs/",
        // OpenCode also reads the Library and Claude Code's folder. Listed in
        // the order it prefers them: for the same id, its own folder beats
        // the Library, which beats Claude Code's (https://opencode.ai/docs/skills/).
        skill_folders: &[
            ".config/opencode/skills",
            ".agents/skills",
            ".claude/skills",
        ],
        // A `permissions` rule `{ "action": "skill", "resource": "<id>",
        // "effect": "deny" }`, verified (see `crate::opencode`). Written to
        // `opencode.json` instead when that exists and this doesn't.
        skill_switches: ".config/opencode/opencode.jsonc",
    },
];

/// The description of `harness`.
pub(crate) fn description(harness: Harness) -> &'static Description {
    HARNESSES
        .iter()
        .find(|d| d.harness == harness)
        .expect("every Harness has a description")
}

/// AI tools that aren't Harnesses yet, by name and the folder (relative to
/// the home, with `/`) each one keeps its settings in.
const UNSUPPORTED: [(&str, &str); 5] = [
    ("Continue", ".continue"),
    ("Cursor", ".cursor"),
    ("Gemini CLI", ".gemini"),
    ("Kiro", ".kiro"),
    ("Windsurf", ".codeium/windsurf"),
];

pub(crate) fn detect(home: &Homes, runner: &dyn HarnessRunner) -> Detection {
    // Each Harness is asked for its version at the same time: a slow one
    // shouldn't hold up the others.
    let harnesses = std::thread::scope(|scope| {
        let asking: Vec<_> = HARNESSES
            .iter()
            .map(|description| scope.spawn(move || detect_one(home, runner, description)))
            .collect();
        asking
            .into_iter()
            .map(|handle| handle.join().expect("detecting a Harness doesn't panic"))
            .collect()
    });
    let unsupported = UNSUPPORTED
        .iter()
        .filter_map(|&(name, folder)| {
            existing(home, folder).map(|folder| UnsupportedTool { name, folder })
        })
        .collect();
    Detection {
        harnesses,
        unsupported,
    }
}

fn detect_one(
    home: &Homes,
    runner: &dyn HarnessRunner,
    description: &Description,
) -> DetectedHarness {
    let mut config: Vec<ShownPath> = description
        .config
        .iter()
        .filter_map(|rel| existing(home, rel))
        .collect();
    if config.is_empty() {
        config.extend(existing(home, description.folder));
    }
    let answer = ask_version(runner, description.program);
    DetectedHarness {
        harness: description.harness,
        installed: !config.is_empty() || answer.is_some(),
        version: answer.and_then(|printed| version_in(&printed)),
        config,
        install_url: description.install_url,
    }
}

/// What `program --version` printed, when it ran and succeeded.
fn ask_version(runner: &dyn HarnessRunner, program: &str) -> Option<String> {
    let output = runner
        .run(&HarnessCommand::new(program, ["--version"]))
        .ok()?;
    (output.exit_code == Some(0)).then_some(output.stdout)
}

/// The version number in what a Harness printed, such as
/// `2.0.14 (Claude Code)` or `codex-cli 0.46.0`.
fn version_in(printed: &str) -> Option<String> {
    printed
        .split_whitespace()
        .map(|word| word.trim_start_matches('v'))
        .find(|word| looks_like_a_version(word))
        .map(str::to_owned)
}

/// Digits, then at least one more dot-separated part, like `0.46.0`.
fn looks_like_a_version(word: &str) -> bool {
    let mut parts = word.split('.');
    let first = parts.next().unwrap_or_default();
    !first.is_empty()
        && first.chars().all(|c| c.is_ascii_digit())
        && parts
            .next()
            .is_some_and(|second| second.starts_with(|c: char| c.is_ascii_digit()))
}

/// `rel` (with `/` separators, see [`Homes::join`]), when it exists.
fn existing(home: &Homes, rel: &str) -> Option<ShownPath> {
    let path = home.join(rel);
    path.exists().then(|| ShownPath {
        shown: shown_from_home(&home.home, &path),
        path,
    })
}

/// `path` as `~/...`, with native separators, when it's inside `home`.
pub(crate) fn shown_from_home(home: &Path, path: &Path) -> String {
    match path.strip_prefix(home) {
        Ok(rel) if rel.as_os_str().is_empty() => "~".to_owned(),
        Ok(rel) => format!("~{}{}", std::path::MAIN_SEPARATOR, rel.display()),
        Err(_) => path.display().to_string(),
    }
}

/// `rel` (with `/` separators) inside `home`, with native separators. Never
/// for a path in Codex's or OpenCode's folder, which `$CODEX_HOME` and
/// `$XDG_CONFIG_HOME` move: [`Homes::join`] finds those, and
/// [`in_folder`] a Project's own `.codex` files.
pub(crate) fn join(home: &Path, rel: &str) -> PathBuf {
    debug_assert!(
        !moved_by_a_variable(rel),
        "{rel} is found through Homes::join"
    );
    in_folder(home, rel)
}

/// `rel` (with `/` separators) inside the Project folder `project` (or
/// another folder that isn't the home), with native separators. Also for a
/// path a file names (a Plugin's manifest) or a folder name read from disk:
/// those are never Codex's or OpenCode's folders, whatever they look like.
pub(crate) fn in_folder(folder: &Path, rel: &str) -> PathBuf {
    rel.split('/')
        .fold(folder.to_path_buf(), |path, part| path.join(part))
}

/// Whether `rel`, from the home, is in a folder `$CODEX_HOME` or
/// `$XDG_CONFIG_HOME` moves.
fn moved_by_a_variable(rel: &str) -> bool {
    [CODEX_FOLDER, OPENCODE_FOLDER].iter().any(|folder| {
        rel == *folder
            || rel
                .strip_prefix(folder)
                .is_some_and(|rest| rest.starts_with('/'))
    })
}

/// Codex's folder, relative to the home, where `$CODEX_HOME` doesn't move it.
pub(crate) const CODEX_FOLDER: &str = ".codex";
/// OpenCode's settings folder, relative to the home, where
/// `$XDG_CONFIG_HOME` doesn't move it.
pub(crate) const OPENCODE_FOLDER: &str = ".config/opencode";

/// The home, and where Codex and OpenCode keep their own folders in it or
/// elsewhere (#84, #46): `$CODEX_HOME` moves `~/.codex`, and
/// `$XDG_CONFIG_HOME` moves `~/.config` and with it `~/.config/opencode`
/// (see [`Environment::codex_home`](crate::Environment::codex_home)). Every
/// path iskillo uses in those folders is written relative to the home, as
/// the defaults put it (`.codex/config.toml`, `.config/opencode/skills`),
/// and found through [`Homes::join`], so the same tables serve both.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Homes {
    /// The home folder.
    pub(crate) home: PathBuf,
    /// `$CODEX_HOME`, when it moves `~/.codex`.
    codex_home: Option<PathBuf>,
    /// `$XDG_CONFIG_HOME`, when it moves `~/.config`.
    xdg_config_home: Option<PathBuf>,
}

/// The home folder itself, for everything that isn't in Codex's or
/// OpenCode's folder.
impl std::ops::Deref for Homes {
    type Target = Path;

    fn deref(&self) -> &Path {
        &self.home
    }
}

impl Homes {
    pub(crate) fn new(
        home: &Path,
        codex_home: Option<&Path>,
        xdg_config_home: Option<&Path>,
    ) -> Homes {
        Homes {
            home: home.to_path_buf(),
            codex_home: codex_home.map(Path::to_path_buf),
            xdg_config_home: xdg_config_home.map(Path::to_path_buf),
        }
    }

    /// `rel` (from the home, with `/` separators), with native separators:
    /// in Codex's folder when it starts with `.codex`, in OpenCode's when it
    /// starts with `.config/opencode`, else in the home.
    pub(crate) fn join(&self, rel: &str) -> PathBuf {
        let moved = [
            (CODEX_FOLDER, self.codex_home.clone()),
            (
                OPENCODE_FOLDER,
                self.xdg_config_home
                    .as_ref()
                    .map(|config| config.join("opencode")),
            ),
        ];
        for (folder, at) in moved {
            let Some(at) = at else { continue };
            if rel == folder {
                return at;
            }
            if let Some(rest) = rel.strip_prefix(folder).and_then(|r| r.strip_prefix('/')) {
                return in_folder(&at, rest);
            }
        }
        in_folder(&self.home, rel)
    }

    /// The folder `path` is in, of `$CODEX_HOME`, `$XDG_CONFIG_HOME` and the
    /// home, the innermost first: where folders iskillo makes for a Harness
    /// start. The home when it's in none of them.
    pub(crate) fn root_of(&self, path: &Path) -> &Path {
        [&self.codex_home, &self.xdg_config_home]
            .into_iter()
            .flatten()
            .filter(|root| path.starts_with(root))
            .max_by_key(|root| root.components().count())
            .map_or(&self.home, |root| root.as_path())
    }

    /// The same places from the real paths of the home and of each folder
    /// that moves one (where it exists; see
    /// [`crate::inventory::folder::canonical`]), as code comparing them
    /// with real paths needs. A Harness's folder in the home keeps its own
    /// name, link or not, as with the home alone.
    pub(crate) fn canonical(&self) -> Homes {
        let real = |path: &Path| {
            crate::inventory::folder::canonical(path).unwrap_or_else(|_| path.to_path_buf())
        };
        Homes {
            home: real(&self.home),
            codex_home: self.codex_home.as_deref().map(real),
            xdg_config_home: self.xdg_config_home.as_deref().map(real),
        }
    }
}
