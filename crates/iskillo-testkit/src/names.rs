//! Names and home-relative paths in the machine-shaped fixture, so tests don't
//! repeat string literals. Paths use `/`; pass them to [`crate::FakeHome::join`].

/// A git repo used with Claude Code, Codex and OpenCode. Has Just-me and
/// Shared-via-git Claude Code settings and a project Skill.
pub const ACME_WEB: &str = "code/acme-web";
/// A Claude Code worktree of [`ACME_WEB`], listed as its own project.
pub const ACME_WEB_WORKTREE: &str = "code/acme-web/.claude/worktrees/fix-login";
/// A second git repo, trusted in Codex.
pub const NOTES_CLI: &str = "code/notes-cli";
/// Skills in the Library (`~/.agents/skills`), installed by `npx skills` and
/// Linked into `~/.claude/skills` with relative links.
pub const LIBRARY_SKILLS: [&str; 3] = ["release-notes", "sql-formatter", "legacy-deploy"];

/// Skills in Orchestra's store, as `(category folder, Skill)`. Stored at
/// `~/.orchestra/skills/<category>/<skill>` and Linked into `~/.claude/skills`
/// and `~/.config/opencode/skills` with absolute links.
pub const ORCHESTRA_SKILLS: [(&str, &str); 3] = [
    ("01-data-tools", "csv-wrangler"),
    ("01-data-tools", "chart-maker"),
    ("02-testing", "flaky-test-hunter"),
];

/// Skills that are plain folders in a Harness's own folder (no link, no lock
/// file), as home-relative paths.
pub const REAL_FOLDER_SKILLS: [&str; 3] = [
    ".claude/skills/meeting-notes",
    ".codex/skills/commit-style",
    "code/acme-web/.claude/skills/acme-release",
];

/// Listed in Harness configs, but the folder was deleted.
pub const MISSING_PROJECT: &str = "code/old-prototype";

/// A project Skill in [`ACME_WEB`]'s `.agents/skills`, which Codex and
/// OpenCode read in that project.
pub const ACME_WEB_AGENTS_SKILL: &str = "acme-lint";
/// A project Skill in [`ACME_WEB`]'s `.claude/skills`, which Claude Code and
/// OpenCode read in that project.
pub const ACME_WEB_CLAUDE_SKILL: &str = "acme-release";
/// OpenCode's database, where it records the projects it was used in.
pub const OPENCODE_DB: &str = ".local/share/opencode/opencode.db";
