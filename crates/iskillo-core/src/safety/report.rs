//! The Safety Report: what a Safety Check found, as plain data for the UI,
//! the CLI and `--json`.

use serde::Serialize;

/// The full result of one Safety Check.
#[derive(Debug, Clone, Serialize)]
pub struct SafetyReport {
    /// Exactly what was checked.
    pub source: CheckedSource,
    /// What the Source would add.
    pub inventory: Inventory,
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
