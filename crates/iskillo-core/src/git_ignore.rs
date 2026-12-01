//! Whether git would commit a file, decided without running git.
//!
//! A Just-me setting (ADR 0006) lives in Claude Code's
//! `.claude/settings.local.json`. Claude Code keeps that file out of git by
//! itself, but a file iskillo creates isn't, so before a Just-me write iskillo
//! asks [`status`] what git would do with it:
//!
//! - outside a git working tree, nothing ([`GitStatus::NotInRepo`]);
//! - tracked in the index: it's shared with everyone who clones the repo
//!   ([`GitStatus::Tracked`]), so it can't hold a Just-me setting;
//! - ignored already ([`GitStatus::Ignored`]): nothing to do;
//! - otherwise ([`GitStatus::NotIgnored`]): one exact line in the repo's own
//!   `info/exclude` (in the common git folder, which every worktree reads, and
//!   never committed) keeps it out. A tracked `.gitignore` is never changed.
//!
//! "Ignored" follows git's rules (gitignore(5)), matched with `gix-ignore`:
//! `.gitignore` files from the repo root down to the file's folder (deeper
//! wins), then `info/exclude`, then `core.excludesFile` (the repo's config,
//! else the user's `~/.gitconfig`, else `$XDG_CONFIG_HOME/git/config`), which
//! defaults to `$XDG_CONFIG_HOME/git/ignore` (`~/.config/git/ignore`). A file
//! under an ignored folder is ignored. The index is read with `gix-index`.
//!
//! A `.gitignore` outranks `info/exclude`, so when one brings the file back
//! (`!settings.local.json`), no line of ours can keep it out: the project
//! means to share it, and it counts as shared like a tracked file.
//!
//! The user's git config is found from the home folder iskillo was given,
//! never the process's environment, so tests stay inside their fake home.
//! When in doubt iskillo errs towards keeping the file out: patterns that
//! can't be read match nothing (at worst an exclude line git didn't need), an
//! excludes file isn't relied on when the config includes other files (which
//! may replace it), and an index that can't be read refuses the write. Not
//! read: the system-wide config (`/etc/gitconfig`) and `config.worktree`.
//!
//! Undo takes the line out again, but not while another Just-me file or
//! setting still depends on it (see [`crate::writes`]).

use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::shown_from_home;
use crate::writes::read_optional;
use crate::{Iskillo, ShownPath};
use gix_ignore::glob::pattern::Case;
use gix_ignore::search::Ignore;
use std::path::{Path, PathBuf};

/// What a Just-me write to a file needs first (see
/// [`Iskillo::just_me_in_git`]).
// Made once per plan and taken apart at once, so its size doesn't matter.
#[allow(clippy::large_enum_variant)]
pub(crate) enum KeepOut {
    /// Nothing: it's not in a git repo, or git ignores it already.
    Nothing,
    /// One line added to the repo's `info/exclude`: `file`, read as `before`,
    /// with `doc` holding its text after `edit`. Written in the same plan as
    /// the Just-me file, and kept out of the plan's steps.
    Exclude {
        file: ShownPath,
        before: Option<String>,
        doc: Box<ConfigDoc>,
        edit: KeyEdit,
    },
    /// Git tracks it: it's shared with the team, so it can't be Just me.
    SharedThroughGit,
}

impl Iskillo {
    /// Before a Just-me write to `file` (Claude Code's
    /// `settings.local.json`): what keeps it out of git (see the module
    /// docs). Fails, with the file and why, only when the exclude file or
    /// git's index can't be read.
    pub(crate) fn just_me_in_git(&self, file: &Path) -> Result<KeepOut, (ShownPath, String)> {
        let shown = |path: PathBuf| ShownPath {
            shown: shown_from_home(self.home(), &path),
            path,
        };
        let found = status(
            file,
            self.home(),
            self.environment.xdg_config_home.as_deref(),
        )
        .map_err(|(index, reason)| (shown(index), reason))?;
        match found {
            GitStatus::NotInRepo | GitStatus::Ignored => Ok(KeepOut::Nothing),
            GitStatus::SharedThroughGit => Ok(KeepOut::SharedThroughGit),
            GitStatus::NotIgnored { exclude, line } => {
                let file = shown(exclude);
                let unreadable = |reason: String| (file.clone(), reason);
                let before = read_optional(&file.path).map_err(|e| unreadable(e.to_string()))?;
                let doc = ConfigDoc::parse(Format::Lines, before.as_deref()).map_err(unreadable)?;
                let edit = doc.add_line(&line).map_err(unreadable)?;
                Ok(KeepOut::Exclude {
                    file,
                    before,
                    doc: Box::new(doc),
                    edit,
                })
            }
        }
    }
}

/// What git would do with a file (see the module docs).
#[derive(Debug, Clone, PartialEq, Eq)]
enum GitStatus {
    NotInRepo,
    /// Tracked, or brought back by a `.gitignore` no `info/exclude` line
    /// can overrule.
    SharedThroughGit,
    Ignored,
    /// Adding `line` to `exclude` (the repo's `info/exclude`) makes git
    /// ignore it.
    NotIgnored {
        exclude: PathBuf,
        line: String,
    },
}

/// What git would do with `file` (which may not exist yet), with the user's
/// global git config read from `home` and `xdg_config_home`. Fails, with the
/// index file and why, when git's index is there but can't be read.
fn status(
    file: &Path,
    home: &Path,
    xdg_config_home: Option<&Path>,
) -> Result<GitStatus, (PathBuf, String)> {
    let Some(repo) = Repo::containing(file) else {
        return Ok(GitStatus::NotInRepo);
    };
    let Some(relative) = repo.relative(file) else {
        return Ok(GitStatus::NotInRepo);
    };
    let config = Config::read(&repo, home, xdg_config_home);
    if repo
        .tracks(&relative, config.object_hash)
        .map_err(|reason| (repo.git_dir.join("index"), reason))?
    {
        return Ok(GitStatus::SharedThroughGit);
    }
    if repo.ignores(&relative, &config, "") {
        return Ok(GitStatus::Ignored);
    }
    let line = exclude_line(&relative);
    if !repo.ignores(&relative, &config, &line) {
        return Ok(GitStatus::SharedThroughGit);
    }
    Ok(GitStatus::NotIgnored {
        exclude: repo.exclude_file(),
        line,
    })
}

/// The `info/exclude` of the repo `file` is in.
pub(crate) fn exclude_file_for(file: &Path) -> Option<PathBuf> {
    Repo::containing(file).map(|repo| repo.exclude_file())
}

/// A git working tree.
struct Repo {
    /// The folder with the `.git` in it.
    workdir: PathBuf,
    /// Its git folder: `.git`, or for a linked worktree the folder its `.git`
    /// file names (which holds its own index).
    git_dir: PathBuf,
    /// The repo's shared git folder (`commondir`): config and `info/exclude`.
    common_dir: PathBuf,
}

impl Repo {
    /// The working tree `file` is in: the nearest folder above it with a
    /// `.git` folder or `.git` file.
    fn containing(file: &Path) -> Option<Repo> {
        let mut at = file.parent();
        while let Some(here) = at {
            let dot_git = here.join(".git");
            let git_dir = if dot_git.is_dir() {
                Some(dot_git)
            } else if dot_git.is_file() {
                std::fs::read_to_string(&dot_git).ok().and_then(|text| {
                    let named = text
                        .lines()
                        .find_map(|line| line.strip_prefix("gitdir:"))?
                        .trim()
                        .to_owned();
                    Some(here.join(named))
                })
            } else {
                None
            };
            if let Some(git_dir) = git_dir {
                let git_dir = canonical(&git_dir)?;
                let common_dir = std::fs::read_to_string(git_dir.join("commondir"))
                    .ok()
                    .and_then(|common| canonical(&git_dir.join(common.trim())))
                    .unwrap_or_else(|| git_dir.clone());
                return Some(Repo {
                    workdir: canonical(here)?,
                    git_dir,
                    common_dir,
                });
            }
            at = here.parent();
        }
        None
    }

    /// `file`'s path from the top of the working tree, `/`-separated, when
    /// it's inside it (and not inside the git folder).
    fn relative(&self, file: &Path) -> Option<String> {
        let (existing, rest) = existing_ancestor(file)?;
        let mut path = canonical(&existing)?;
        path.extend(rest);
        let relative = path.strip_prefix(&self.workdir).ok()?;
        let parts: Vec<String> = relative
            .components()
            .map(|c| c.as_os_str().to_string_lossy().into_owned())
            .collect();
        if parts.is_empty() || parts[0] == ".git" {
            return None;
        }
        Some(parts.join("/"))
    }

    /// The repo's own exclude list, shared by its worktrees.
    fn exclude_file(&self) -> PathBuf {
        self.common_dir.join("info").join("exclude")
    }

    /// Whether the working tree's index has `relative`.
    fn tracks(&self, relative: &str, object_hash: gix_hash::Kind) -> Result<bool, String> {
        let index = self.git_dir.join("index");
        if !index.is_file() {
            return Ok(false);
        }
        gix_index::File::at(&index, object_hash, true, Default::default())
            .map(|index| index.entry_by_path(relative.into()).is_some())
            .map_err(|e| e.to_string())
    }

    /// Whether git ignores `relative`, or a folder it's in, were `extra`
    /// another line of `info/exclude`.
    fn ignores(&self, relative: &str, config: &Config, extra: &str) -> bool {
        let mut search = gix_ignore::Search::default();
        // Least important first: a match in a later list wins.
        let mut add_bytes = |bytes: &[u8], file: &Path, root: Option<&Path>| {
            let _ = search.add_patterns_buffer(bytes, file, root, Ignore::default());
        };
        if let Some(excludes) = &config.excludes_file
            && let Ok(bytes) = std::fs::read(excludes)
        {
            add_bytes(&bytes, excludes, None);
        }
        let exclude = self.exclude_file();
        if let Ok(bytes) = std::fs::read(&exclude) {
            add_bytes(&bytes, &exclude, None);
        }
        add_bytes(extra.as_bytes(), &exclude, None);
        let mut add = |file: &Path, root: Option<&Path>| {
            if let Ok(bytes) = std::fs::read(file) {
                add_bytes(&bytes, file, root);
            }
        };
        let parts: Vec<&str> = relative.split('/').collect();
        let mut folder = self.workdir.clone();
        for part in &parts[..parts.len() - 1] {
            add(&folder.join(".gitignore"), Some(&self.workdir));
            folder.push(part);
        }
        add(&folder.join(".gitignore"), Some(&self.workdir));

        // Git doesn't look inside an ignored folder, so a file there is
        // ignored whatever comes later.
        (1..=parts.len()).any(|n| {
            let path = parts[..n].join("/");
            let is_dir = n < parts.len();
            search
                .pattern_matching_relative_path(path.as_str().into(), Some(is_dir), config.case)
                .is_some_and(|found| !found.pattern.is_negative())
        })
    }
}

/// The bits of git config that matter here.
struct Config {
    excludes_file: Option<PathBuf>,
    case: Case,
    object_hash: gix_hash::Kind,
}

impl Config {
    /// Reads the user's global config (XDG, then `~/.gitconfig`) and the
    /// repo's, later ones winning.
    fn read(repo: &Repo, home: &Path, xdg_config_home: Option<&Path>) -> Config {
        let xdg = xdg_config_home
            .map(Path::to_path_buf)
            .unwrap_or_else(|| home.join(".config"))
            .join("git");
        let files: Vec<gix_config::File> = [
            xdg.join("config"),
            home.join(".gitconfig"),
            repo.common_dir.join("config"),
        ]
        .iter()
        .filter_map(|path| std::fs::read(path).ok())
        .filter_map(|mut bytes| {
            gix_config::File::from_bytes_owned(
                &mut bytes,
                gix_config::file::Metadata::from(gix_config::Source::User),
                Default::default(),
            )
            .ok()
        })
        .collect();
        let last_string = |key: &str| {
            files
                .iter()
                .rev()
                .find_map(|file| file.string(key))
                .map(|value| value.to_string())
        };
        // Included config isn't read, and may name another excludes file.
        let includes = files.iter().any(|file| {
            file.sections().any(|section| {
                matches!(
                    section
                        .header()
                        .name()
                        .to_string()
                        .to_ascii_lowercase()
                        .as_str(),
                    "include" | "includeif"
                )
            })
        });
        let excludes_file = match last_string("core.excludesFile") {
            _ if includes => None,
            Some(value) if value.is_empty() => None,
            Some(value) => Some(expand_home(&value, home)),
            None => Some(xdg.join("ignore")),
        };
        let ignore_case = files
            .iter()
            .rev()
            .find_map(|file| file.boolean("core.ignoreCase").ok().flatten())
            .unwrap_or(false);
        let object_hash = match last_string("extensions.objectFormat").as_deref() {
            Some(format) if format.eq_ignore_ascii_case("sha256") => gix_hash::Kind::Sha256,
            _ => gix_hash::Kind::Sha1,
        };
        Config {
            excludes_file,
            case: if ignore_case {
                Case::Fold
            } else {
                Case::Sensitive
            },
            object_hash,
        }
    }
}

/// A config path with a leading `~/` (or `~`) made absolute under `home`.
fn expand_home(value: &str, home: &Path) -> PathBuf {
    if value == "~" {
        return home.to_path_buf();
    }
    match value
        .strip_prefix("~/")
        .or_else(|| value.strip_prefix("~\\"))
    {
        Some(rest) => home.join(rest),
        None => PathBuf::from(value),
    }
}

/// The `info/exclude` line that matches exactly `relative` from the top of
/// the working tree: anchored with `/`, with glob characters escaped.
fn exclude_line(relative: &str) -> String {
    let mut line = String::from("/");
    for c in relative.chars() {
        if matches!(c, '*' | '?' | '[' | '\\') {
            line.push('\\');
        }
        line.push(c);
    }
    // Git drops trailing spaces unless they're escaped.
    let trailing = line.len() - line.trim_end_matches(' ').len();
    if trailing > 0 {
        line.truncate(line.len() - trailing);
        line.push_str(&"\\ ".repeat(trailing));
    }
    line
}

/// The nearest part of `path` that exists, and the names after it.
fn existing_ancestor(path: &Path) -> Option<(PathBuf, Vec<std::ffi::OsString>)> {
    let mut rest = Vec::new();
    let mut at = path;
    loop {
        if at.exists() {
            rest.reverse();
            return Some((at.to_path_buf(), rest));
        }
        rest.push(at.file_name()?.to_os_string());
        at = at.parent()?;
    }
}

fn canonical(path: &Path) -> Option<PathBuf> {
    dunce::canonicalize(path).ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_exclude_line_matches_only_that_path() {
        assert_eq!(
            exclude_line(".claude/settings.local.json"),
            "/.claude/settings.local.json"
        );
        assert_eq!(exclude_line("a [b]/*?.json"), "/a \\[b]/\\*\\?.json");
        assert_eq!(exclude_line("odd /x "), "/odd /x\\ ");
    }

    #[test]
    fn a_home_relative_excludes_file_is_expanded() {
        let home = Path::new("/home/sam");
        assert_eq!(
            expand_home("~/.gitignore_global", home),
            home.join(".gitignore_global")
        );
        assert_eq!(
            expand_home("/etc/ignore", home),
            PathBuf::from("/etc/ignore")
        );
    }
}
