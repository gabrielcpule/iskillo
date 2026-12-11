//! Projects: the folders the user works in with one or more Harnesses.
//!
//! Found, never configured (ADR 0004): each time they're asked for, Projects
//! are read from what the Harnesses themselves record, plus the folders the
//! user added in iskillo:
//!
//! - Claude Code: the `projects` object in `~/.claude.json`, keyed by folder,
//!   with `lastStartTime` (milliseconds) when Claude Code last started there.
//! - Codex: `[projects."<folder>"]` tables in `~/.codex/config.toml` with
//!   `trust_level = "trusted"` (Codex's `ProjectConfig` has only that key).
//! - OpenCode: the `project` table of its SQLite database,
//!   `$XDG_DATA_HOME/opencode/opencode.db` (`~/.local/share/...` when unset),
//!   with `worktree` (the folder) and `time_updated` (milliseconds). The row
//!   with id `global` is OpenCode's "no project". The database is copied to a
//!   temporary folder and read there, so OpenCode's own files are never
//!   opened for writing, not even for SQLite's `-shm` and `-wal` files.
//! - Added folders and pins: `projects.json` in iskillo's data folder, an
//!   extra a Harness never needs.
//!
//! Folders that are gone are hidden and counted. A git worktree (a folder
//! whose `.git` is a file naming its `gitdir`, whose `commondir` leads back to
//! the main repository's `.git`) is listed under its repo, as a row that
//! follows it. The home folder itself isn't a Project: its project settings
//! are the Global ones.

use crate::detect::{Homes, join, shown_from_home};
use crate::{Harness, Iskillo, ShownPath};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

/// The file in iskillo's data folder that keeps added folders and pins.
pub const PROJECTS_FILE: &str = "projects.json";

/// Every Project iskillo knows of, and the folders it hid because they're gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Projects {
    /// Pinned first, then the most recently used, then by name.
    pub projects: Vec<Project>,
    /// Folders a Harness (or the user) listed that don't exist any more.
    /// Hidden, but counted ("1 missing folder hidden").
    pub missing: Vec<ShownPath>,
}

/// One Project.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Project {
    /// The folder's name, like `acme-web`.
    pub name: String,
    pub folder: ShownPath,
    /// Who listed it, in the order Claude Code, Codex, OpenCode, added.
    pub found_in: Vec<FoundIn>,
    /// When a Harness was last used here, in milliseconds since 1970, when
    /// one records it.
    pub last_used: Option<u64>,
    pub pinned: bool,
    /// Worktrees of this repo. Shown read-only: they follow this Project.
    pub worktrees: Vec<Worktree>,
}

/// A git worktree of a Project's repo.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Worktree {
    pub name: String,
    pub folder: ShownPath,
}

/// Who listed a Project.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[serde(rename_all = "camelCase")]
pub enum FoundIn {
    #[serde(rename = "claude")]
    ClaudeCode,
    Codex,
    #[serde(rename = "opencode")]
    OpenCode,
    /// The user added it in iskillo.
    Added,
}

impl From<Harness> for FoundIn {
    fn from(harness: Harness) -> FoundIn {
        match harness {
            Harness::ClaudeCode => FoundIn::ClaudeCode,
            Harness::Codex => FoundIn::Codex,
            Harness::OpenCode => FoundIn::OpenCode,
        }
    }
}

/// Why adding, forgetting or pinning a Project didn't happen. Nothing was
/// changed.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProjectError {
    #[error("{0} isn't a folder")]
    NotAFolder(String),
    #[error("that's your home folder: its settings are the Everywhere ones")]
    HomeFolder,
    #[error("{0} wasn't added in iskillo, so there's nothing to forget")]
    NotAdded(String),
    #[error("couldn't save {file}: {reason}")]
    Io { file: String, reason: String },
}

/// What `projects.json` keeps.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
struct Kept {
    added: Vec<PathBuf>,
    pinned: Vec<PathBuf>,
}

impl Iskillo {
    /// Every Project the Harnesses record, plus the folders added in
    /// iskillo (see the module docs). Reads only; changes nothing.
    pub fn projects(&self) -> Projects {
        let env = &self.environment;
        discover(&self.homes(), &env.data_dir, env.xdg_data_home.as_deref())
    }

    /// Adds `folder` to the Projects, remembered in iskillo's data folder.
    /// Adding a folder that's already listed only remembers it.
    pub fn add_project(&self, folder: &Path) -> Result<(), ProjectError> {
        let folder = self.project_folder(folder)?;
        let mut kept = self.kept();
        if !kept.added.contains(&folder) {
            kept.added.push(folder);
        }
        self.keep(&kept)
    }

    /// Takes a folder added in iskillo off the list (and unpins it). Folders a
    /// Harness records stay: iskillo never edits what they record.
    pub fn forget_project(&self, folder: &Path) -> Result<(), ProjectError> {
        let folder = canonical(folder).unwrap_or_else(|| folder.to_path_buf());
        let mut kept = self.kept();
        let before = kept.added.len();
        kept.added.retain(|added| *added != folder);
        if kept.added.len() == before {
            return Err(ProjectError::NotAdded(folder.display().to_string()));
        }
        kept.pinned.retain(|pinned| *pinned != folder);
        self.keep(&kept)
    }

    /// Pins `folder` to the top of the Projects, or unpins it.
    pub fn pin_project(&self, folder: &Path, pinned: bool) -> Result<(), ProjectError> {
        let folder = self.project_folder(folder)?;
        let mut kept = self.kept();
        kept.pinned.retain(|p| *p != folder);
        if pinned {
            kept.pinned.push(folder);
        }
        self.keep(&kept)
    }

    fn project_folder(&self, folder: &Path) -> Result<PathBuf, ProjectError> {
        let resolved = canonical(folder)
            .filter(|f| f.is_dir())
            .ok_or_else(|| ProjectError::NotAFolder(folder.display().to_string()))?;
        if Some(&resolved) == canonical(&self.environment.home).as_ref() {
            return Err(ProjectError::HomeFolder);
        }
        Ok(resolved)
    }

    fn kept(&self) -> Kept {
        read_kept(&self.environment.data_dir)
    }

    fn keep(&self, kept: &Kept) -> Result<(), ProjectError> {
        let file = self.environment.data_dir.join(PROJECTS_FILE);
        let text = serde_json::to_string_pretty(kept).expect("serializes") + "\n";
        crate::writes::write_atomic(&file, text.as_bytes()).map_err(|e| ProjectError::Io {
            file: file.display().to_string(),
            reason: e.to_string(),
        })
    }
}

fn read_kept(data_dir: &Path) -> Kept {
    std::fs::read_to_string(data_dir.join(PROJECTS_FILE))
        .ok()
        .and_then(|text| crate::parse::json(&text).ok())
        .unwrap_or_default()
}

/// One folder as one source listed it.
struct Listed {
    folder: PathBuf,
    found_in: FoundIn,
    last_used: Option<u64>,
}

pub(crate) fn discover(home: &Homes, data_dir: &Path, xdg_data_home: Option<&Path>) -> Projects {
    let home_canonical = canonical(home).unwrap_or_else(|| home.to_path_buf());
    let kept = read_kept(data_dir);
    let mut listed = Vec::new();
    listed.extend(claude_code(home));
    listed.extend(codex(home));
    listed.extend(opencode(home, xdg_data_home));
    listed.extend(kept.added.iter().map(|folder| Listed {
        folder: folder.clone(),
        found_in: FoundIn::Added,
        last_used: None,
    }));

    let shown = |path: &Path| ShownPath {
        path: path.to_path_buf(),
        shown: shown_from_home(&home_canonical, path),
    };
    let mut missing: Vec<ShownPath> = Vec::new();
    let mut projects: Vec<Project> = Vec::new();
    let mut worktrees: Vec<(PathBuf, Listed)> = Vec::new();
    for item in listed {
        let Some(folder) = canonical(&item.folder).filter(|f| f.is_dir()) else {
            if !item.folder.exists() && !missing.iter().any(|m| m.path == item.folder) {
                missing.push(shown(&item.folder));
            }
            continue;
        };
        if folder == home_canonical {
            continue;
        }
        if let Some(main) = main_checkout_of_worktree(&folder) {
            worktrees.push((main, Listed { folder, ..item }));
            continue;
        }
        merge(
            &mut projects,
            &folder,
            item.found_in,
            item.last_used,
            &shown,
        );
    }
    for (main, worktree) in worktrees {
        if main == home_canonical || !main.is_dir() {
            continue;
        }
        let project = merge(
            &mut projects,
            &main,
            worktree.found_in,
            worktree.last_used,
            &shown,
        );
        if !project
            .worktrees
            .iter()
            .any(|w| w.folder.path == worktree.folder)
        {
            project.worktrees.push(Worktree {
                name: file_name(&worktree.folder),
                folder: shown(&worktree.folder),
            });
            project.worktrees.sort_by(|a, b| a.name.cmp(&b.name));
        }
    }
    for project in &mut projects {
        project.pinned = kept.pinned.contains(&project.folder.path);
    }
    projects.sort_by(|a, b| {
        b.pinned
            .cmp(&a.pinned)
            .then(b.last_used.cmp(&a.last_used))
            .then(a.name.cmp(&b.name))
            .then(a.folder.path.cmp(&b.folder.path))
    });
    missing.sort_by(|a, b| a.path.cmp(&b.path));
    Projects { projects, missing }
}

/// Adds `found_in` and `last_used` to the Project at `folder`, creating it.
fn merge<'a>(
    projects: &'a mut Vec<Project>,
    folder: &Path,
    found_in: FoundIn,
    last_used: Option<u64>,
    shown: &impl Fn(&Path) -> ShownPath,
) -> &'a mut Project {
    let at = match projects.iter().position(|p| p.folder.path == folder) {
        Some(at) => at,
        None => {
            projects.push(Project {
                name: file_name(folder),
                folder: shown(folder),
                found_in: Vec::new(),
                last_used: None,
                pinned: false,
                worktrees: Vec::new(),
            });
            projects.len() - 1
        }
    };
    let project = &mut projects[at];
    if !project.found_in.contains(&found_in) {
        project.found_in.push(found_in);
        project.found_in.sort();
    }
    project.last_used = project.last_used.max(last_used);
    project
}

fn claude_code(home: &Path) -> Vec<Listed> {
    // Only the part iskillo reads (see `crate::claude_state`).
    let Ok(Some(state)) = crate::claude_state::read(home) else {
        return Vec::new();
    };
    let Some(projects) = state
        .get(crate::claude_state::PROJECTS)
        .and_then(|p| p.as_object())
    else {
        return Vec::new();
    };
    projects
        .iter()
        .map(|(folder, project)| Listed {
            folder: PathBuf::from(folder),
            found_in: FoundIn::ClaudeCode,
            last_used: project
                .get(crate::claude_state::LAST_START)
                .and_then(|t| t.as_u64()),
        })
        .collect()
}

fn codex(home: &Homes) -> Vec<Listed> {
    let Some(config) = crate::read::settings(&home.join(".codex/config.toml"))
        .ok()
        .and_then(|text| crate::parse::toml_table(&text).ok())
    else {
        return Vec::new();
    };
    let Some(projects) = config.get("projects").and_then(|p| p.as_table()) else {
        return Vec::new();
    };
    projects
        .iter()
        .filter(|(_, project)| {
            project.get("trust_level").and_then(|t| t.as_str()) == Some("trusted")
        })
        .map(|(folder, _)| Listed {
            folder: PathBuf::from(folder),
            found_in: FoundIn::Codex,
            last_used: None,
        })
        .collect()
}

/// OpenCode's projects, read from a copy of its database.
fn opencode(home: &Path, xdg_data_home: Option<&Path>) -> Vec<Listed> {
    let folder = xdg_data_home
        .map(Path::to_path_buf)
        .unwrap_or_else(|| join(home, ".local/share"))
        .join("opencode");
    let db = folder.join("opencode.db");
    if !db.is_file() {
        return Vec::new();
    }
    let Ok(copy) = tempfile::Builder::new()
        .prefix("iskillo-opencode-")
        .tempdir()
    else {
        return Vec::new();
    };
    let copied = copy.path().join("opencode.db");
    if std::fs::copy(&db, &copied).is_err() {
        return Vec::new();
    }
    // Changes OpenCode hasn't moved into the database yet are in its log.
    let wal = folder.join("opencode.db-wal");
    if wal.is_file() {
        let _ = std::fs::copy(&wal, copy.path().join("opencode.db-wal"));
    }
    let Ok(conn) = rusqlite::Connection::open(&copied) else {
        return Vec::new();
    };
    let Ok(mut query) =
        conn.prepare("SELECT worktree, time_updated FROM project WHERE id != 'global'")
    else {
        return Vec::new();
    };
    let rows = query.query_map([], |row| {
        Ok((row.get::<_, String>(0)?, row.get::<_, Option<i64>>(1)?))
    });
    let Ok(rows) = rows else {
        return Vec::new();
    };
    rows.filter_map(Result::ok)
        .map(|(worktree, updated)| Listed {
            folder: PathBuf::from(worktree),
            found_in: FoundIn::OpenCode,
            last_used: updated.and_then(|t| u64::try_from(t).ok()),
        })
        .collect()
}

/// When `folder` is a linked git worktree, its repo's main checkout: its
/// `.git` file names the worktree's git folder, whose `commondir` leads to
/// the repo's `.git` folder. Only for a linked worktree git itself made (see
/// [`crate::read::git_dirs`]): a `.git` file that names another repo's git
/// folder, or a submodule's, never leads to another checkout.
pub(crate) fn main_checkout_of_worktree(folder: &Path) -> Option<PathBuf> {
    if std::fs::symlink_metadata(folder.join(".git")).is_ok_and(|about| about.is_dir()) {
        return None;
    }
    let dirs = crate::read::git_dirs(folder).ok()??;
    if dirs.kind != crate::read::GitKind::LinkedWorktree {
        return None;
    }
    let common = dirs.common_dir;
    if common.file_name()? != ".git" {
        return None;
    }
    Some(common.parent()?.to_path_buf())
}

/// The canonical form of `path`, when it exists.
fn canonical(path: &Path) -> Option<PathBuf> {
    dunce::canonicalize(path).ok()
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_else(|| path.display().to_string())
}
