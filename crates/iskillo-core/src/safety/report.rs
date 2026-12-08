//! The Safety Report: what a Safety Check found, as plain data for the UI,
//! the CLI and `--json`.

use serde::{Deserialize, Serialize};

/// The full result of one Safety Check.
#[derive(Debug, Clone, Serialize)]
pub struct SafetyReport {
    /// Exactly what was checked.
    pub source: CheckedSource,
    /// The plain-language verdict at the top.
    pub verdict: Verdict,
    /// "What it can do once it's on", most severe first.
    pub can_do: Vec<Capability>,
    /// Every warning sign, most severe first.
    pub findings: Vec<Finding>,
    /// What was looked at, for "Checked: scripts, hooks, ...", in the files
    /// that were read ([`SafetyReport::coverage`]).
    pub checked: Vec<String>,
    /// How much of the Source was read, and what wasn't.
    pub coverage: Coverage,
    /// What the Source would add.
    pub inventory: Inventory,
    /// "Who made it".
    pub signals: SourceSignals,
}

/// What a Safety Check read and what it didn't, so it never claims more.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Coverage {
    /// Text files read and scanned in full.
    pub read: usize,
    /// Images, fonts, sound and video: no text to read, so they were only
    /// searched for commands stuck onto them.
    pub searched: usize,
    /// Files that will be installed and weren't checked, or not in full.
    pub not_checked: Vec<NotChecked>,
    /// Files past the limit on how many are listed, besides those.
    pub unlisted: usize,
    /// Files in the download that aren't in the checked copy, so they won't
    /// be installed: links, mostly.
    pub left_out: Vec<String>,
}

/// A file that wasn't checked.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NotChecked {
    /// From the checked folder, with `/` separators.
    pub file: String,
    pub reason: Reason,
}

/// Why a file wasn't checked, or not in full.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Reason {
    /// A compiled program.
    Program,
    /// Python's own cache of a script beside it.
    PythonCache,
    /// A packed file, which isn't opened.
    Archive,
    /// A document whose text is encoded, such as a PDF.
    Document,
    /// Not text, and nothing else iskillo knows.
    Unknown,
    /// There was more to check than the limit.
    OverLimit,
    /// Settings that declare hooks, servers or the like, not understood.
    Settings,
    /// A hook or server names it, and it can't be read as a program.
    Run,
    /// A link that leads outside the folder, or nowhere.
    Link,
    /// Neither a file, a folder nor a link.
    Special,
}

/// "Who made it": what GitHub and the MCP Registry say about the Source.
/// `None` means it couldn't be fetched.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SourceSignals {
    pub repository_created: Option<String>,
    pub repository_age_days: Option<i64>,
    pub stars: Option<u64>,
    pub contributors: Option<u64>,
    /// GitHub lists one page of contributors; true means there are more.
    pub contributors_capped: bool,
    /// When the checked commit was made.
    pub last_change: Option<String>,
    pub last_change_days: Option<i64>,
    /// The licence GitHub detected (an SPDX id where it has one).
    pub license: Option<String>,
    pub owner: OwnerSignal,
    /// Only asked when the Source has MCP Servers; `None` otherwise.
    pub mcp_registry: Option<RegistryListing>,
    /// The rows to show, in order, with flagged ones marked.
    pub rows: Vec<SignalRow>,
    /// One plain line reading the signals.
    pub reading: String,
}

/// The account that owns the repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct OwnerSignal {
    pub login: String,
    pub organization: bool,
    pub created: Option<String>,
    pub age_days: Option<i64>,
}

/// Whether the official MCP Registry lists a server from this repository.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "status", rename_all = "kebab-case")]
pub enum RegistryListing {
    Listed {
        name: String,
    },
    NotListed,
    /// The Registry couldn't be reached.
    Unknown,
}

/// One row of "Who made it".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SignalRow {
    pub label: String,
    pub value: String,
    /// Shown with a warning icon.
    pub flagged: bool,
}

/// The one-sentence reading of the report, and the promise that installing
/// runs nothing (ADR 0007).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Verdict {
    /// "3 high-risk findings. Your commands get sent to hooks.quickship.invalid."
    pub headline: String,
    /// "Installing won't run install.sh or anything else in it. ..."
    pub install_note: String,
}

/// One severity scale everywhere. Ordered from least to most severe.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Severity {
    Info,
    Minor,
    CheckThis,
    HighRisk,
}

impl Severity {
    /// The label shown to users.
    pub fn label(self) -> &'static str {
        match self {
            Severity::HighRisk => "High risk",
            Severity::CheckThis => "Check this",
            Severity::Minor => "Minor",
            Severity::Info => "Info",
        }
    }
}

/// How a "What it can do" line is rated: a severity from its linked
/// Findings, or "Expected" when no Finding is linked.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Rating {
    Severity(Severity),
    Expected,
}

impl Rating {
    /// The label shown to users.
    pub fn label(self) -> &'static str {
        match self {
            Rating::Severity(severity) => severity.label(),
            Rating::Expected => "Expected",
        }
    }
}

impl Serialize for Rating {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        match self {
            Rating::Severity(severity) => severity.serialize(serializer),
            Rating::Expected => serializer.serialize_str("expected"),
        }
    }
}

/// A line of "What it can do once it's on".
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Capability {
    pub text: String,
    /// The most severe linked Finding's severity, or Expected.
    pub rating: Rating,
    /// Ids of the Findings this line is rated by.
    pub findings: Vec<String>,
}

/// A single warning sign.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct Finding {
    /// `f1`, `f2`, ... in report order.
    pub id: String,
    /// The rule behaviour (or combination) that raised it, such as
    /// `download-and-run`. Its severity is the same everywhere.
    pub behaviour: String,
    pub severity: Severity,
    pub title: String,
    pub explanation: String,
    /// Where to look. `None` for Findings about the Source as a whole.
    pub location: Option<Location>,
    /// Other places that are part of the same Finding.
    pub also_in: Vec<Location>,
}

/// A file and line in the checked copy.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Serialize)]
pub struct Location {
    /// From the checked folder, with `/` separators.
    pub file: String,
    /// 1-based; `None` for a whole file such as a compiled program.
    pub line: Option<usize>,
    /// The line itself, trimmed.
    pub snippet: Option<String>,
}

/// The repository and exact commit a Safety Check looked at.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct CheckedSource {
    /// `https://github.com/<owner>/<repo>`
    pub link: String,
    /// `<owner>/<repo>`
    pub repository: String,
    /// The branch, tag or SHA the link asked for (the default branch if none).
    pub reference: String,
    /// The full commit SHA that was fetched and checked. This exact version
    /// is what gets installed (ADR 0005).
    pub commit: String,
    /// The folder inside the repository the link pointed to, if any.
    pub subfolder: Option<String>,
}

/// Everything the Source would add.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct Inventory {
    pub plugins: Vec<PluginEntry>,
    pub skills: Vec<SkillEntry>,
    pub mcp_servers: Vec<McpServerEntry>,
    pub hooks: Vec<HookEntry>,
    /// Programs written as text (shell, Python, JavaScript...), by path.
    pub scripts: Vec<String>,
    /// Compiled programs and libraries, by path. Their code can't be read.
    pub binaries: Vec<String>,
    /// How many files were fetched in all.
    pub files: usize,
}

/// A Plugin, from its manifest.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PluginEntry {
    pub name: String,
    pub version: Option<String>,
    pub description: Option<String>,
    /// The manifest, such as `.claude-plugin/plugin.json`.
    pub manifest: String,
}

/// An MCP Server the Source declares.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct McpServerEntry {
    pub name: String,
    pub transport: McpTransport,
    /// The command line it runs on the user's computer (local servers).
    pub command: Option<String>,
    /// The endpoint it connects to (remote servers).
    pub url: Option<String>,
    /// The file that declares it.
    pub file: String,
}

/// How an MCP Server talks to the Harness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum McpTransport {
    /// A program on the user's computer.
    Stdio,
    /// A remote endpoint over streamable HTTP.
    Http,
    /// A remote endpoint over server-sent events.
    Sse,
}

/// A hook: a command a Harness runs by itself when something happens.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct HookEntry {
    /// When it runs, such as `PreToolUse` or `SessionStart`.
    pub event: String,
    /// Which tools it runs for, such as `Bash`, if limited.
    pub matcher: Option<String>,
    pub command: String,
    pub file: String,
    pub line: usize,
}

/// A Skill: a folder with a `SKILL.md`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct SkillEntry {
    pub name: String,
    pub description: Option<String>,
    /// The `SKILL.md`, from the checked folder.
    pub path: String,
}
