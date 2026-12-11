//! OpenCode's Global Skills. OpenCode reads its own folder, the Library and
//! Claude Code's folder (https://opencode.ai/docs/skills/), so the same Skill
//! is often reached twice: once through a link in `~/.claude/skills`, once in
//! the Library. Each Skill gets one OpenCode entry listing every path, which
//! is how duplicates are counted.
//!
//! When OpenCode's background service is set not to read Claude Code's
//! folder (see [`crate::opencode`]), that folder isn't read here either.
//!
//! Its on/off state comes from OpenCode's permission rules (see
//! [`crate::opencode`]), keyed by the Skill's id: the folder name OpenCode
//! loads it from.

use super::folder::{self, Read};
use super::sources::{self, Origin, Stores};
use super::{Found, HarnessEntry, Item, ItemKind, Paths, Placement, Problem};
use crate::Harness;
use crate::detect::{description, join};
use crate::opencode::{self, Rule};
use std::path::Path;

const HARNESS: Harness = Harness::OpenCode;

/// Adds OpenCode's entry to every Skill it sees in `found` (matched by the
/// folder its files really are in), and new Items for Skills only OpenCode
/// sees; `reads_claude` from [`reads_claude_skills`]. Returns false, changing nothing, when OpenCode's settings folder
/// isn't there.
pub(crate) fn global_skills(
    paths: &Paths<'_>,
    reads_claude: bool,
    found: &mut Vec<Found>,
    problems: &mut Vec<Problem>,
) -> bool {
    let home = folder::canonical(paths.home).unwrap_or_else(|_| paths.home.to_path_buf());
    let home = home.as_path();
    if !join(home, opencode::FOLDER).is_dir() {
        return false;
    }
    let rules = read_rules(paths, home, problems);
    let stores = Stores::in_home(home);
    // Claude Code's adapter already reported any problem with the lock.
    let lock = sources::read_lock(home, paths.xdg_state_home, &mut Vec::new());

    // OpenCode's folders, the one it prefers first: a Skill's id (and so its
    // permission) comes from the first path it's seen through.
    let folders = description(HARNESS)
        .skill_folders
        .iter()
        .filter(|rel| reads_claude || **rel != opencode::CLAUDE_SKILLS);
    for (n, rel) in folders.enumerate() {
        for read in folder::read(&join(home, rel)) {
            let entry = match read {
                Read::Skill(entry) => entry,
                // Links in the other folders are Claude Code's or the
                // Library's, and reported there.
                Read::Dangling { link, target } => {
                    if n == 0 {
                        problems.push(Problem::DanglingLink {
                            harness: HARNESS,
                            link: folder::shown(home, &link),
                            target,
                        });
                    }
                    continue;
                }
                Read::Unreadable { file, reason } => {
                    folder::report_unreadable(home, &file, reason, problems);
                    continue;
                }
            };
            let seen = folder::shown(home, &entry.seen_at);
            let native = stores
                .library
                .as_ref()
                .is_some_and(|library| entry.seen_at.parent() == Some(library.as_path()));
            let at = match found
                .iter()
                .position(|f| f.item.folder.path == entry.resolved)
            {
                Some(at) => at,
                None => {
                    found.push(new_item(home, &stores, lock.as_ref(), found, &entry));
                    found.len() - 1
                }
            };
            let item = &mut found[at].item;
            match item.harnesses.iter_mut().find(|e| e.harness == HARNESS) {
                Some(existing) => {
                    if !existing.seen_at.contains(&seen) {
                        existing.seen_at.push(seen);
                    }
                    if native {
                        existing.placement = Placement::Native;
                    }
                }
                None => {
                    let placement = if native {
                        Placement::Native
                    } else if entry.linked {
                        Placement::Linked
                    } else {
                        Placement::OwnFolder
                    };
                    item.harnesses.push(HarnessEntry {
                        harness: HARNESS,
                        state: opencode::skill_state(&rules, &entry.folder_name),
                        placement,
                        seen_at: vec![seen],
                        project: None,
                        listing: None,
                        no_switch: None,
                        library_gone: false,
                    });
                    item.harnesses.sort_by_key(|e| e.harness);
                }
            }
        }
    }
    true
}

/// Whether OpenCode reads `.claude/skills` (`~/.claude`'s and each
/// Project's): unless its background service is set to skip them (see
/// [`crate::opencode`]). A service file that can't be read is reported in
/// `problems`, and counts as not set, as OpenCode's own default.
pub(crate) fn reads_claude_skills(
    paths: &Paths<'_>,
    home: &Path,
    problems: &mut Vec<Problem>,
) -> bool {
    let file = join(home, opencode::SERVICE_FILE);
    if !paths.has(&file) {
        return true;
    }
    let skips = paths
        .text(&file)
        .map_err(|e| e.to_string())
        .and_then(|text| opencode::service_skips_claude_skills(&text));
    match skips {
        Ok(skips) => !skips,
        Err(reason) => {
            problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &file),
                reason,
            });
            true
        }
    }
}

/// An Item for a Skill no other Harness sees, with an id no other Item has.
fn new_item(
    home: &Path,
    stores: &Stores,
    lock: Option<&crate::library::SkillLock>,
    found: &[Found],
    entry: &folder::Entry,
) -> Found {
    let Origin {
        group_id,
        source,
        place,
        category,
    } = sources::origin(home, stores, lock, entry);
    let base = format!("{group_id}/{}", entry.folder_name);
    let taken = |id: &str| found.iter().any(|f| f.item.id == id);
    let id = (1..)
        .map(|n| {
            if n == 1 {
                base.clone()
            } else {
                format!("{base}-{n}")
            }
        })
        .find(|id| !taken(id))
        .unwrap_or(base);
    Found {
        item: Item {
            id,
            kind: ItemKind::Skill,
            name: entry
                .skill
                .name
                .clone()
                .unwrap_or_else(|| entry.folder_name.clone()),
            description: entry.skill.description.clone(),
            category,
            folder: folder::shown(home, &entry.resolved),
            harnesses: Vec::new(),
            unseen: Vec::new(),
        },
        group_id,
        source,
        place,
    }
}

/// The permission rules in OpenCode's settings files, in the order OpenCode
/// applies them. A file that isn't valid JSONC is reported and skipped.
pub(super) fn read_rules(paths: &Paths<'_>, home: &Path, problems: &mut Vec<Problem>) -> Vec<Rule> {
    let mut rules = Vec::new();
    let files = opencode::every_settings_file(home);
    for file in files.into_iter().filter(|file| paths.has(file)) {
        let parsed = paths
            .text(&file)
            .map_err(|e| e.to_string())
            .and_then(|text| opencode::parse(&text));
        match parsed {
            Ok(settings) => rules.extend(opencode::rules_in(&settings)),
            Err(reason) => problems.push(Problem::UnreadableFile {
                file: folder::shown(home, &file),
                reason,
            }),
        }
    }
    rules
}
