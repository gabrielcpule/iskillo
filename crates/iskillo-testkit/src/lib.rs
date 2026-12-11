//! Per-test fake home folders shaped like real machines.
//!
//! Every core test runs against a [`FakeHome`]: a temporary folder laid out
//! like a user's home, with the config files, Library, installer stores, links
//! and Projects iskillo meets in the wild. [`FakeHome::machine`] builds the
//! full machine-shaped fixture; [`FakeHome::builder`] picks pieces of it, for
//! tests that need, say, a machine without Codex.
//!
//! Directory links are symlinks on Unix and junctions on Windows (junctions
//! need no admin rights). Junctions can't be relative, so a relative link on
//! Unix becomes a junction to the same folder on Windows.
//!
//! All names in the fixture are invented. [`names`] lists the ones tests refer
//! to. [`github`] is a fake GitHub for Safety Check tests, and [`catalogs`]
//! fakes the catalogs Search and add asks. [`cpu`] times work by the CPU
//! time it takes, for tests that compare how long things take.

pub mod bundles;
pub mod catalogs;
pub mod cpu;
pub mod github;
mod link;
mod machine;
pub mod names;

pub use link::is_link;

use std::fs;
use std::path::{Path, PathBuf};
use tempfile::TempDir;

/// What [`FakeHome::git`] reads as git's system config, relative to the home.
pub const GIT_SYSTEM_CONFIG: &str = "etc/gitconfig";

/// A temporary home folder, removed when dropped.
pub struct FakeHome {
    _dir: TempDir,
    root: PathBuf,
}

/// Where a directory link points.
#[derive(Debug, Clone, Copy)]
pub enum LinkTarget<'a> {
    /// A relative path from the link's own folder, like `../../.agents/skills/x`.
    Relative(&'a str),
    /// An absolute path to this folder inside the fake home (given relative to
    /// the home, with `/` separators).
    InHome(&'a str),
}

/// One part of the machine-shaped fixture, roughly one per installer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Piece {
    // Order matters: link targets are created before the links that use them.
    Projects,
    Library,
    Orchestra,
    ClaudeCode,
    Codex,
    OpenCode,
}

/// Picks which pieces of the machine-shaped fixture to build.
#[derive(Debug, Default)]
pub struct FakeHomeBuilder {
    pieces: Vec<Piece>,
}

impl FakeHomeBuilder {
    /// `~/.claude/settings.json` (with `skillOverrides` and `enabledPlugins`),
    /// `~/.claude.json` (MCP Servers and projects), the Plugin cache and a
    /// real-folder Skill in `~/.claude/skills`.
    pub fn claude_code(self) -> Self {
        self.with(Piece::ClaudeCode)
    }

    /// `~/.codex/config.toml` (with comments, trusted projects, an MCP Server
    /// and a `[[skills.config]]` off switch) and a real-folder Skill in
    /// `~/.codex/skills`.
    pub fn codex(self) -> Self {
        self.with(Piece::Codex)
    }

    /// `~/.config/opencode/opencode.jsonc` with comments and trailing commas,
    /// and OpenCode's database recording that it was used in the notes-cli
    /// project.
    pub fn opencode(self) -> Self {
        self.with(Piece::OpenCode)
    }

    /// The Library as `npx skills` leaves it: real folders in
    /// `~/.agents/skills`, the v3 lock file `~/.agents/.skill-lock.json`, and
    /// relative links from `~/.claude/skills`.
    pub fn library(self) -> Self {
        self.with(Piece::Library)
    }

    /// Orchestra's store: `~/.orchestra/skills/<NN-category>/<skill>`, its
    /// lock file, and absolute links from `~/.claude/skills` and
    /// `~/.config/opencode/skills`.
    pub fn orchestra(self) -> Self {
        self.with(Piece::Orchestra)
    }

    /// Project folders: a git repo with a Claude Code worktree inside it and
    /// both Just-me and Shared-via-git Claude Code settings and project Skills
    /// in `.claude/skills` and `.agents/skills`, plus a second repo with
    /// OpenCode project settings. The missing Project is listed in Harness
    /// configs but never created.
    pub fn projects(self) -> Self {
        self.with(Piece::Projects)
    }

    /// Every piece: the full machine-shaped fixture.
    pub fn everything(self) -> Self {
        self.projects()
            .library()
            .orchestra()
            .claude_code()
            .codex()
            .opencode()
    }

    pub fn build(mut self) -> FakeHome {
        self.pieces.sort();
        self.pieces.dedup();
        let home = FakeHome::empty();
        for piece in self.pieces {
            machine::build(&home, piece);
        }
        home
    }

    fn with(mut self, piece: Piece) -> Self {
        self.pieces.push(piece);
        self
    }
}

impl FakeHome {
    /// An empty home folder.
    pub fn empty() -> FakeHome {
        let dir = TempDir::with_prefix("iskillo-home-").expect("create a temp dir");
        // Canonical, so paths match what the OS reports later: no /var vs
        // /private/var on macOS, no 8.3 short names on Windows, no `\\?\`.
        let root = dunce::canonicalize(dir.path()).expect("canonicalize the temp dir");
        FakeHome { _dir: dir, root }
    }

    /// The full machine-shaped fixture.
    pub fn machine() -> FakeHome {
        FakeHome::builder().everything().build()
    }

    pub fn builder() -> FakeHomeBuilder {
        FakeHomeBuilder::default()
    }

    /// The home folder itself.
    pub fn path(&self) -> &Path {
        &self.root
    }

    /// A path inside the home, given with `/` separators on every OS.
    pub fn join(&self, rel: &str) -> PathBuf {
        rel.split('/')
            .filter(|part| !part.is_empty())
            .fold(self.root.clone(), |path, part| path.join(part))
    }

    /// Writes a file (creating its folders), relative to the home.
    pub fn write(&self, rel: &str, contents: &str) -> PathBuf {
        let path = self.join(rel);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).unwrap_or_else(|e| panic!("create {parent:?}: {e}"));
        }
        fs::write(&path, contents).unwrap_or_else(|e| panic!("write {path:?}: {e}"));
        path
    }

    /// Writes a file after expanding path placeholders (see [`Self::render`]).
    pub fn write_template(&self, rel: &str, template: &str) -> PathBuf {
        self.write(rel, &self.render(template))
    }

    /// Expands placeholders into absolute paths inside this home, with native
    /// separators:
    ///
    /// - `{{path:<rel>}}`: escaped for a JSON or TOML basic string;
    /// - `{{raw:<rel>}}`: as is, for plain-text files such as git's `gitdir`.
    ///
    /// An empty `<rel>` is the home itself.
    pub fn render(&self, template: &str) -> String {
        let mut out = String::with_capacity(template.len());
        let mut rest = template;
        while let Some(start) = rest.find("{{") {
            out.push_str(&rest[..start]);
            let after = &rest[start + 2..];
            let end = after
                .find("}}")
                .unwrap_or_else(|| panic!("unclosed placeholder in {template:?}"));
            let (kind, rel) = after[..end]
                .split_once(':')
                .unwrap_or_else(|| panic!("bad placeholder {:?}", &after[..end]));
            let path = self.join(rel).display().to_string();
            match kind {
                "path" => out.push_str(&path.replace('\\', "\\\\").replace('"', "\\\"")),
                "raw" => out.push_str(&path),
                other => panic!("unknown placeholder kind {other:?}"),
            }
            rest = &after[end + 2..];
        }
        out.push_str(rest);
        out
    }

    /// `git <args>` in `dir`, ready to run, with only this home's config: the
    /// machine's own `GIT_*` settings, global config and system config never
    /// reach it ([`GIT_SYSTEM_CONFIG`] stands in for the system config). It
    /// leaves nothing running: git's own maintenance after a commit would
    /// otherwise go on in the background, writing in the repo under a test.
    pub fn git(&self, dir: &Path, args: &[&str]) -> std::process::Command {
        let mut command = std::process::Command::new("git");
        for (name, _) in std::env::vars_os() {
            if name.to_string_lossy().starts_with("GIT_") {
                command.env_remove(name);
            }
        }
        command
            .args(["-c", "user.name=Sam", "-c", "user.email=sam@example.com"])
            .args(["-c", "init.defaultBranch=main", "-c", "core.autocrlf=false"])
            .args(["-c", "maintenance.auto=false", "-c", "gc.auto=0"])
            .args([
                "-c",
                "maintenance.autoDetach=false",
                "-c",
                "gc.autoDetach=false",
            ])
            .args(["-c", "core.fsmonitor=false"])
            .args(args)
            .current_dir(dir)
            .env("HOME", self.path())
            .env("USERPROFILE", self.path())
            .env("XDG_CONFIG_HOME", self.join(".config"))
            .env("GIT_CONFIG_SYSTEM", self.join(GIT_SYSTEM_CONFIG));
        command
    }

    /// Creates a directory link at `link_rel` (relative to the home).
    pub fn link_dir(&self, link_rel: &str, target: LinkTarget<'_>) -> PathBuf {
        let link = self.join(link_rel);
        if let Some(parent) = link.parent() {
            fs::create_dir_all(parent).unwrap_or_else(|e| panic!("create {parent:?}: {e}"));
        }
        match target {
            LinkTarget::Relative(rel) => link::relative(&link, rel),
            LinkTarget::InHome(rel) => link::absolute(&link, &self.join(rel)),
        }
        link
    }
}
