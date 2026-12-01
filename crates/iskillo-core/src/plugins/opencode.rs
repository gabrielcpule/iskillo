//! OpenCode's Plugins (OpenCode 2.x).
//!
//! Verified against OpenCode's source (anomalyco/opencode `dev`, 2.4.1,
//! November 2026) and <https://opencode.ai/docs/plugins/>:
//!
//! - Settings list Plugins in `plugins` ("Ordered plugin enablement
//!   directives and external package declarations",
//!   `packages/schema/src/config.ts`); the older `plugin` list is still read
//!   and goes first (`packages/core/src/config/normalize.ts`). An entry is a
//!   package spec (`name@version`), a path, or `{ package, options }`.
//! - OpenCode also loads `.ts`/`.js` files and folders it finds in a
//!   `plugin` or `plugins` folder of `~/.config/opencode` and of a Project's
//!   `.opencode` (`packages/core/src/plugin/source-directory.ts`).
//! - "Prefix an ID or wildcard with `-` to disable it, use `*` for every
//!   plugin, and use `.*` to match an ID prefix" (the docs; `parse` in
//!   `packages/core/src/config/plugin/source.ts`). Directives apply in
//!   order, found folders first, then each settings file in the order it's
//!   read, global before Project (`resolve` in
//!   `packages/core/src/plugin/supervisor.ts`), so a later entry turns a
//!   Plugin back on. That's OpenCode's own off switch: turning off appends
//!   `-<id>`; nothing is removed.
//! - The id `-<id>` names is the one the Plugin's code exports ("Plugin must
//!   export a default definition with an id", `packages/core/src/plugin/module.ts`),
//!   whatever its package or file is called; `-<anything else>` does nothing.
//!   iskillo never runs the code, so it offers a switch only where the id can
//!   be read: a found file whose default export starts with a literal `id`.
//!   Every other Plugin is listed under its package, folder or file name, with
//!   [`NoSwitch::OpenCodeIdUnknown`].
//! - "A later ID re-enables a plugin" (the docs). An entry that matches known
//!   ids, is a wildcard or starts with `opencode.` selects Plugins; only
//!   others load a package (`resolve` in `supervisor.ts`). So turning on
//!   writes the id, which can't install anything.
//! - "configured plugin path must be a directory": a file listed in `plugins`
//!   is dropped (`scan` in `config/plugin/source.ts`).
//! - OpenCode 1.x has no per-Plugin switch; iskillo targets 2.x, like its
//!   Skill switches (see [`crate::opencode`]).

use super::turn::{Edited, PluginTurnError};
use super::{Contents, Found, Installed, NoSwitch, Plugin};
use crate::config_doc::Format;
use crate::detect::join;
use crate::inventory::folder;
use crate::inventory::{NotPossible, Problem, ProjectSetting, ProjectSwitch, State};
use crate::{Harness, Iskillo, Sharing, ShownPath, opencode};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const HARNESS: Harness = Harness::OpenCode;
const PLUGINS: &str = "plugins";
/// The folders OpenCode finds Plugins in, inside its settings folder or a
/// Project's `.opencode`.
const FOLDERS: [&str; 2] = ["plugin", "plugins"];
/// Extensions of the Plugin files OpenCode loads from those folders.
const EXTENSIONS: [&str; 2] = ["ts", "js"];

/// Whether OpenCode is on the machine: its settings folder exists.
pub(crate) fn on_machine(home: &Path) -> bool {
    join(home, opencode::FOLDER).is_dir()
}

/// One directive, in the order OpenCode applies them.
#[derive(Debug, Clone)]
enum Directive {
    /// Load the Plugin `spec` (a package or a path).
    Add {
        spec: String,
        folder: Option<PathBuf>,
    },
    /// Don't load Plugins matching `pattern` (`id`, `*` or `prefix.*`).
    Remove { pattern: String },
}

/// Where a directive came from: found in a folder, or in a settings file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum From {
    Global,
    Project,
}

/// The directives in one settings file's text: its older `plugin` list,
/// then `plugins`.
fn directives_in(text: &str, file: &Path) -> Result<Vec<Directive>, String> {
    let settings = opencode::parse(text)?;
    let base = file.parent().map(Path::to_path_buf);
    let mut directives = Vec::new();
    for key in ["plugin", PLUGINS] {
        for entry in settings
            .get(key)
            .and_then(Value::as_array)
            .into_iter()
            .flatten()
        {
            let spec = match entry {
                Value::String(spec) => spec.clone(),
                Value::Array(pair) => match pair.first().and_then(Value::as_str) {
                    Some(spec) => spec.to_owned(),
                    None => continue,
                },
                Value::Object(object) => match object.get("package").and_then(Value::as_str) {
                    Some(spec) => spec.to_owned(),
                    None => continue,
                },
                _ => continue,
            };
            directives.push(match spec.strip_prefix('-') {
                Some(pattern) => Directive::Remove {
                    pattern: pattern.to_owned(),
                },
                None => {
                    let folder = local_path(&spec, base.as_deref());
                    if folder.as_deref().is_some_and(Path::is_file) {
                        // OpenCode drops a listed path that isn't a folder.
                        continue;
                    }
                    Directive::Add { spec, folder }
                }
            });
        }
    }
    Ok(directives)
}

/// The file or folder a path spec names, resolved from the settings file's
/// folder; `None` for a package.
fn local_path(spec: &str, base: Option<&Path>) -> Option<PathBuf> {
    let path = spec.strip_prefix("file://").unwrap_or(spec);
    if path.starts_with("./") || path.starts_with("../") {
        return base.map(|base| base.join(path));
    }
    Path::new(path).is_absolute().then(|| PathBuf::from(path))
}

/// The `plugin(s)` folders OpenCode looks for Plugins in, inside `dir`.
pub(crate) fn folders(dir: &Path) -> Vec<PathBuf> {
    FOLDERS.iter().map(|name| dir.join(name)).collect()
}

/// The Plugin files and folders OpenCode finds in `dir`'s `plugin(s)`
/// folders, sorted.
fn found_in(dir: &Path) -> Vec<Directive> {
    let mut found = Vec::new();
    for name in FOLDERS {
        let mut entries: Vec<PathBuf> = fs::read_dir(dir.join(name))
            .into_iter()
            .flatten()
            .filter_map(Result::ok)
            .map(|e| e.path())
            .filter(|p| {
                !file_name(p).starts_with('.')
                    && (p.is_dir()
                        || p.extension()
                            .is_some_and(|e| EXTENSIONS.iter().any(|x| e == *x)))
            })
            .collect();
        entries.sort();
        found.extend(entries.into_iter().map(|path| Directive::Add {
            spec: path.display().to_string(),
            folder: Some(path),
        }));
    }
    found
}

fn file_name(path: &Path) -> String {
    path.file_name()
        .map(|n| n.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// What a Plugin is listed as.
struct Identity {
    /// The id its code exports, or (when that can't be read) the name of its
    /// package, folder or file.
    id: String,
    /// Whether `id` is the one its code exports.
    declared: bool,
    /// The version its spec pins.
    version: Option<String>,
}

fn identify(spec: &str, folder: Option<&Path>) -> Identity {
    let named = |id: String| Identity {
        id,
        declared: false,
        version: None,
    };
    if let Some(path) = folder {
        if path.is_dir() {
            return named(file_name(path));
        }
        if let Some(id) = declared_id(path) {
            return Identity {
                id,
                declared: true,
                version: None,
            };
        }
        return named(
            path.file_stem()
                .map(|s| s.to_string_lossy().into_owned())
                .unwrap_or_default(),
        );
    }
    let spec = spec.strip_prefix("npm:").unwrap_or(spec);
    // `@scope/name@1.2.0` or `name@1.2.0`: the version follows the last `@`
    // that isn't the first character.
    match spec.rfind('@').filter(|&at| at > 0) {
        Some(at) => Identity {
            version: Some(spec[at + 1..].to_owned()),
            ..named(spec[..at].to_owned())
        },
        None => named(spec.to_owned()),
    }
}

/// The id a Plugin file's default export starts with, when it's written out:
/// `export default { id: "acme.notify", ... }`, with or without
/// `Plugin.define(`. Read from the text; the code is never run. Anything less
/// plain (a variable, a later `id`) is `None` rather than a guess.
fn declared_id(file: &Path) -> Option<String> {
    static DEFAULT_EXPORT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r#"(?m)^export\s+default\s+(?:(?:Plugin\.)?define\(\s*)?\{\s*id\s*:\s*(?:"([^"\\\n]+)"|'([^'\\\n]+)')\s*[,}]"#,
        )
        .expect("a valid pattern")
    });
    let text = fs::read_to_string(file).ok()?;
    let mut found = DEFAULT_EXPORT.captures_iter(&text);
    let only = found.next().filter(|_| found.next().is_none())?;
    only.get(1)
        .or_else(|| only.get(2))
        .map(|id| id.as_str().to_owned())
}

/// Whether `pattern` (`*`, `prefix.*` or an id) matches `id`.
fn matches(pattern: &str, id: &str) -> bool {
    if pattern == "*" {
        return true;
    }
    match pattern.strip_suffix(".*") {
        Some(prefix) => id.starts_with(&format!("{prefix}.")),
        None => pattern == id,
    }
}

/// Every directive that applies, with where it came from, in OpenCode's
/// order. `replace` swaps one settings file's text for another (to see what
/// an edit would give).
fn directives(
    home: &Path,
    project: Option<&Path>,
    replace: Option<(&Path, &str)>,
    problems: &mut Vec<Problem>,
) -> Vec<(From, Directive)> {
    let mut all: Vec<(From, Directive)> = Vec::new();
    all.extend(
        found_in(&join(home, opencode::FOLDER))
            .into_iter()
            .map(|d| (From::Global, d)),
    );
    if let Some(project) = project {
        all.extend(
            found_in(&project.join(".opencode"))
                .into_iter()
                .map(|d| (From::Project, d)),
        );
    }
    let mut files: Vec<(From, PathBuf)> = opencode::settings_files(home)
        .into_iter()
        .map(|f| (From::Global, f))
        .collect();
    if let Some(project) = project {
        files.extend(
            opencode::project_settings_files(project)
                .into_iter()
                .map(|f| (From::Project, f)),
        );
    }
    if let Some((replaced, _)) = replace
        && !files.iter().any(|(_, f)| f == replaced)
    {
        let from = if project.is_some_and(|p| replaced.starts_with(p)) {
            From::Project
        } else {
            From::Global
        };
        files.push((from, replaced.to_path_buf()));
    }
    for (from, file) in files {
        let text = match replace {
            Some((replaced, text)) if replaced == file => Ok(text.to_owned()),
            _ => fs::read_to_string(&file).map_err(|e| e.to_string()),
        };
        match text.and_then(|text| directives_in(&text, &file)) {
            Ok(found) => all.extend(found.into_iter().map(|d| (from, d))),
            // A file that isn't valid is reported by the Skills inventory.
            Err(reason) => {
                let shown = folder::shown(home, &file);
                if !problems
                    .iter()
                    .any(|p| matches!(p, Problem::UnreadableFile { file, .. } if *file == shown))
                {
                    problems.push(Problem::UnreadableFile {
                        file: shown,
                        reason,
                    });
                }
            }
        }
    }
    all
}

/// One Plugin as the directives leave it.
struct Listed {
    id: String,
    /// Whether `id` is the one its code exports, which the switch needs.
    declared: bool,
    version: Option<String>,
    folder: Option<PathBuf>,
    on: bool,
    on_everywhere: bool,
    set_here: bool,
    only_here: bool,
}

/// Applies the directives in order: each Plugin they add, and whether it
/// ends up on (here, and with the global ones alone).
fn resolve(all: &[(From, Directive)]) -> Vec<Listed> {
    let mut listed: Vec<Listed> = Vec::new();
    for (from, directive) in all {
        let global = *from == From::Global;
        match directive {
            Directive::Add { spec, folder } => {
                let selects = |l: &Listed| matches(spec, &l.id);
                let selector = folder.is_none()
                    && (spec == "*"
                        || spec.ends_with(".*")
                        || spec.starts_with("opencode.")
                        || listed.iter().any(selects));
                let identity = identify(spec, folder.as_deref());
                let mut any = false;
                for l in listed.iter_mut().filter(|l| {
                    if selector {
                        matches(spec, &l.id)
                    } else {
                        l.id == identity.id
                    }
                }) {
                    any = true;
                    l.on = true;
                    if global {
                        l.on_everywhere = true;
                    } else {
                        l.set_here = true;
                    }
                }
                if !selector && !any {
                    listed.push(Listed {
                        id: identity.id,
                        declared: identity.declared,
                        version: identity.version,
                        folder: folder.clone(),
                        on: true,
                        on_everywhere: global,
                        set_here: !global,
                        only_here: !global,
                    });
                }
            }
            Directive::Remove { pattern } => {
                for l in listed.iter_mut().filter(|l| matches(pattern, &l.id)) {
                    l.on = false;
                    if global {
                        l.on_everywhere = false;
                    } else {
                        l.set_here = true;
                    }
                }
            }
        }
    }
    listed
}

pub(crate) fn plugins(
    home: &Path,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let all = directives(home, project, None, problems);
    resolve(&all)
        .into_iter()
        .map(|l| {
            let state = if l.on { State::On } else { State::Off };
            let setting = project.map(|_| ProjectSetting {
                everywhere: if l.on_everywhere && !l.only_here {
                    State::On
                } else {
                    State::Off
                },
                set_here: l.set_here.then_some(Sharing::SharedViaGit),
                switch: if l.declared {
                    ProjectSwitch::Saves {
                        sharing: Sharing::SharedViaGit,
                        choices: vec![Sharing::SharedViaGit],
                    }
                } else {
                    ProjectSwitch::NotPossible {
                        reason: NotPossible::OpenCodeIdUnknown,
                    }
                },
            });
            let installed = match (l.only_here, project) {
                (true, Some(project)) => Installed::Project {
                    project: folder::shown(home, project),
                },
                _ => Installed::User,
            };
            Found {
                repository: None,
                plugin: Plugin {
                    id: format!("opencode:{}", l.id),
                    key: l.id.clone(),
                    name: l.id.clone(),
                    marketplace: if l.folder.is_some() { "files" } else { "npm" }.to_owned(),
                    harness: HARNESS,
                    description: None,
                    version: l.version,
                    folder: l.folder.as_deref().map(|f| folder::shown(home, f)),
                    // An OpenCode Plugin is code OpenCode runs; what it adds
                    // is only known by running it.
                    contents: Contents::default(),
                    hook_events: Vec::new(),
                    runs_code: true,
                    state,
                    installed,
                    no_switch: (!l.declared).then_some(NoSwitch::OpenCodeIdUnknown),
                    project: setting,
                },
            }
        })
        .collect()
}

/// A `-<id>` directive in OpenCode's settings (the Project's, in a Project),
/// or, turning on, that file's own `-<id>` taken out (and the id added only
/// if something else still turns it off). Only for a Plugin whose id its code
/// exports plainly (see [`declared_id`]).
pub(crate) fn switch(
    iskillo: &Iskillo,
    plugin: &Plugin,
    on: bool,
    project: Option<&Path>,
) -> Result<Edited, PluginTurnError> {
    let home = folder::canonical(iskillo.home()).unwrap_or_else(|_| iskillo.home().to_path_buf());
    let (file, sharing): (ShownPath, Option<Sharing>) = match project {
        Some(project) => (
            opencode::project_settings_file(iskillo.home(), project),
            Some(Sharing::SharedViaGit),
        ),
        None => (opencode::settings_file(iskillo.home()), None),
    };
    let mut edited = Edited::open(file, Format::Jsonc, sharing)?;
    let unreadable = super::turn::unreadable(&edited.file);
    let list = vec![PLUGINS.to_owned()];
    let off = Value::from(format!("-{}", plugin.key));
    if on {
        while let Some(index) = edited.doc.elements(&list).iter().rposition(|e| *e == off) {
            let edit = edited
                .doc
                .remove_element(&list, index)
                .map_err(&unreadable)?;
            edited.edits.push(edit);
        }
        if edited.doc.get(&list) == Some(Value::Array(Vec::new())) {
            edited.set(&list, None)?;
        }
    }
    let text = edited.doc.text();
    let after = resolve(&directives(
        &home,
        project,
        Some((&edited.file.path, &text)),
        &mut Vec::new(),
    ));
    let listed = after.iter().find(|l| l.id == plugin.key);
    let still = listed.is_some_and(|l| l.on) != on;
    if still {
        let directive = if on {
            Value::from(plugin.key.clone())
        } else {
            off
        };
        let edit = edited
            .doc
            .push_element(&list, directive)
            .map_err(&unreadable)?;
        edited.edits.push(edit);
    }
    Ok(edited)
}
