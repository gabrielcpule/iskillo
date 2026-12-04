//! Fix duplicates (#36): the part of making each Skill show up once in
//! OpenCode that iskillo can do safely, offered on Check my setup's Seen twice
//! Finding.
//!
//! OpenCode reads its own Skills folder, the Library and Claude Code's folder,
//! and of two Skills with the same id (the folder name) it loads the one in
//! the folder it reads last: its own, then the Library, then Claude Code's
//! (see [`crate::opencode`]). So:
//!
//! - **Extra links**: a link in OpenCode's own folder to the same real folder
//!   as a Library entry *with the same name* adds nothing: OpenCode loads the
//!   same files under the same id, with the same permission rule, from either.
//!   The fix removes it. A link under another name is left alone: it's a
//!   second id, so removing it would change the name OpenCode knows the
//!   Skill by and the rule that turns it off ([`Duplicates::other_names`]).
//!   Nothing that isn't a link is ever removed.
//! - **Linked in**: a Skill OpenCode only finds in Claude Code's folder would
//!   disappear from OpenCode once the user stops it reading that folder (the
//!   guided step: iskillo never writes OpenCode's service settings). The fix
//!   links each one into OpenCode's own folder under the same name, so the id
//!   and its rule stay. Until that step they're seen in both folders.
//!
//! Neither changes what OpenCode loads or whether a Skill is on: one Activity
//! entry, whose Undo makes each removed link again holding exactly what it
//! held and removes each link it made (`folders.rs`, through `writes.rs`).

use crate::detect::join;
use crate::inventory::{HarnessEntry, Inventory};
use crate::plan::{Change, FolderWrite, Plan, Step};
use crate::{Harness, Iskillo, ShownPath, folders, library, opencode};
use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

const HARNESS: Harness = Harness::OpenCode;

/// What Fix duplicates would do now, and what it leaves alone.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(crate) struct Duplicates {
    /// Skill names whose extra link in OpenCode's own folder it removes.
    pub(crate) extra_links: Vec<String>,
    /// Skill names it links into OpenCode's own folder.
    pub(crate) linked_in: Vec<String>,
    /// Skills OpenCode sees under more than one folder name, left alone.
    pub(crate) other_names: Vec<String>,
    /// Whether OpenCode still reads Claude Code's Skills folder.
    pub(crate) reads_claude: bool,
    /// The fix's folder writes and steps, in order.
    writes: Vec<(FolderWrite, Step)>,
}

impl Duplicates {
    /// Whether the fix has anything to do.
    pub(crate) fn has_fix(&self) -> bool {
        !self.writes.is_empty()
    }

    /// The fix as one plan, or `None` when it has nothing to do.
    pub(crate) fn plan(&self, summary: String) -> Option<Plan> {
        self.has_fix().then(|| Plan {
            summary,
            steps: self.writes.iter().map(|(_, step)| step.clone()).collect(),
            folders: self.writes.iter().map(|(write, _)| write.clone()).collect(),
            ..Plan::default()
        })
    }
}

impl Iskillo {
    /// What Fix duplicates would do over `inventory` (Global scope).
    pub(crate) fn opencode_duplicates(&self, inventory: &Inventory) -> Duplicates {
        let paths = self.inventory_paths(&[]);
        let reads_claude = crate::inventory::opencode_reads_claude_skills(&paths);
        let mut found = Duplicates {
            reads_claude,
            ..Duplicates::default()
        };
        if !inventory.harnesses.contains(&HARNESS) {
            return found;
        }
        let home = dunce::canonicalize(self.home()).unwrap_or_else(|_| self.home().to_path_buf());
        // The inventory records each path in a Skills folder's real place,
        // so a folder that is itself a link (dotfiles) is matched there.
        let real = |rel: &str| {
            let path = join(&home, rel);
            dunce::canonicalize(&path).unwrap_or(path)
        };
        let own = join(&home, opencode::OWN_SKILLS);
        let own_real = real(opencode::OWN_SKILLS);
        let library = real(library::FOLDER);
        let claude = real(opencode::CLAUDE_SKILLS);
        // OpenCode's folder linked to the Library or Claude Code's: its
        // entries are theirs, and removing one would remove theirs.
        let separate = own_real != library && own_real != claude;
        let shown = |path: &Path| ShownPath {
            shown: crate::detect::shown_from_home(&home, path),
            path: path.to_path_buf(),
        };
        let step = |change: Change, at: &Path| Step {
            harness: Some(HARNESS),
            change,
            file: shown(at),
            sharing: None,
            project: None,
            kind: Default::default(),
        };
        let mut other_names = BTreeSet::new();
        let mut linked_in = BTreeSet::new();
        let mut extra = BTreeSet::new();
        for item in inventory.all_skills() {
            let Some(entry) = item.entry(HARNESS) else {
                continue;
            };
            let names: BTreeSet<_> = entry
                .seen_at
                .iter()
                .filter_map(|at| at.path.file_name())
                .collect();
            if entry.seen_twice() && names.len() > 1 {
                other_names.insert(item.name.clone());
            }
            if !separate {
                continue;
            }
            let within = |folder: &Path| -> Vec<&PathBuf> {
                entry
                    .seen_at
                    .iter()
                    .map(|at| &at.path)
                    .filter(|path| path.parent() == Some(folder))
                    .collect()
            };
            if entry.seen_twice() {
                for link in within(&own_real) {
                    let Some(name) = link.file_name() else {
                        continue;
                    };
                    let same_in_library = library.join(name);
                    let redundant = within(&library).contains(&&same_in_library)
                        && folders::is_link(link)
                        && same_real_folder(link, &same_in_library);
                    if !redundant {
                        continue;
                    }
                    if let Ok(target) = folders::link_target(link) {
                        extra.insert(item.name.clone());
                        found.writes.push((
                            FolderWrite::RemoveLink {
                                at: shown(link),
                                target,
                            },
                            step(
                                Change::Unlink {
                                    item: item.name.clone(),
                                },
                                link,
                            ),
                        ));
                    }
                }
            }
            if let Some(name) = only_in_claude_folder(entry, &claude) {
                let at = own.join(&name);
                let taken = folders::exists(&at) || folders::exists(&library.join(&name));
                if reads_claude && !taken {
                    linked_in.insert(item.name.clone());
                    found.writes.push((
                        FolderWrite::AddLink {
                            at: shown(&at),
                            target: item.folder.path.clone(),
                        },
                        step(
                            Change::Link {
                                item: item.name.clone(),
                            },
                            &at,
                        ),
                    ));
                }
            }
        }
        found.extra_links = extra.into_iter().collect();
        found.linked_in = linked_in.into_iter().collect();
        found.other_names = other_names.into_iter().collect();
        found
    }
}

/// The folder name of a Skill OpenCode sees through Claude Code's folder and
/// nowhere else.
fn only_in_claude_folder(entry: &HarnessEntry, claude: &Path) -> Option<std::ffi::OsString> {
    match entry.seen_at.as_slice() {
        [only] if only.path.parent() == Some(claude) => only.path.file_name().map(Into::into),
        _ => None,
    }
}

fn same_real_folder(a: &Path, b: &Path) -> bool {
    match (dunce::canonicalize(a), dunce::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}
