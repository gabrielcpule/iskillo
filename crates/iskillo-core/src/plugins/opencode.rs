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
//!   iskillo never runs the code, so it offers a switch only where the id is
//!   certain from the text: a found file that ends in a plain default export
//!   with a literal `id` (see [`declared_id`], which refuses anything it
//!   isn't sure of). Every other Plugin is listed under its package, folder or
//!   file name, apart from any that look alike, with
//!   [`NoSwitch::OpenCodeIdUnknown`]; an entry that may or may not name it
//!   makes its state unknown, never Off.
//! - "A later ID re-enables a plugin" (the docs), but an entry that matches no
//!   known id is loaded as a package, installing it when needed
//!   (`modules.load(operation, { install })` in `supervisor.ts`). In a
//!   Project that would be a teammate's machine. So iskillo never adds an id:
//!   turning on only takes out a `-<id>` in the file it would write, and where
//!   that isn't enough there's no switch ([`NoSwitch::OpenCodeOffElsewhere`]).
//! - "configured plugin path must be a directory": a file listed in `plugins`
//!   is dropped (`scan` in `config/plugin/source.ts`).
//! - OpenCode 1.x has no per-Plugin switch; iskillo targets 2.x, like its
//!   Skill switches (see [`crate::opencode`]).

use super::turn::{Edited, PluginTurnError, cant_edit_for};
use super::{Contents, Found, Installed, NoSwitch, Plugin, masked, read};
use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::Homes;
use crate::inventory::folder;
use crate::inventory::{NotPossible, Problem, ProjectSetting, ProjectSwitch, State};
use crate::read::Fence;
use crate::{Harness, Iskillo, Sharing, ShownPath, opencode};
use serde_json::Value;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

const HARNESS: Harness = Harness::OpenCode;
pub(crate) const PLUGINS: &str = "plugins";
/// The folders OpenCode finds Plugins in, inside its settings folder or a
/// Project's `.opencode`.
const FOLDERS: [&str; 2] = ["plugin", "plugins"];
/// Extensions of the Plugin files OpenCode loads from those folders.
const EXTENSIONS: [&str; 2] = ["ts", "js"];

/// Whether OpenCode is on the machine: its settings folder exists.
pub(crate) fn on_machine(home: &Homes) -> bool {
    home.join(opencode::FOLDER).is_dir()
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
    /// The id its code exports, or (when that isn't certain) the name of its
    /// package, folder or file, with anything secret in it hidden.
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
            if let Some(id) = folder_entry(path).and_then(|entry| declared_id(&entry)) {
                return Identity {
                    id,
                    declared: true,
                    version: None,
                };
            }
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
    if spec.contains(':') {
        // An address, such as `git+https://…`: no version to split off.
        return named(masked(spec));
    }
    // `@scope/name@1.2.0` or `name@1.2.0`: the version follows the last `@`
    // that isn't the first character.
    match spec.rfind('@').filter(|&at| at > 0) {
        Some(at) => Identity {
            version: Some(masked(&spec[at + 1..])),
            ..named(masked(&spec[..at]))
        },
        None => named(masked(spec)),
    }
}

/// The file OpenCode runs for the Plugin folder `dir`, when that's certain
/// without running anything: a folder without a `package.json` (whose
/// `exports` would decide) loads `server`, else `index`, at its top
/// (`Host.resolve` in `packages/plugin/src/host.ts`, anomalyco/opencode
/// `a29add5`). Only a folder with exactly one such file, a `.ts` or `.js`,
/// and nothing else by that name (a file without an extension, a folder, or
/// another kind of module, any of which module resolution could pick) counts.
pub(crate) fn folder_entry(dir: &Path) -> Option<PathBuf> {
    if dir.join("package.json").exists() {
        return None;
    }
    let names: Vec<String> = fs::read_dir(dir)
        .ok()?
        .filter_map(Result::ok)
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect();
    for stem in ["server", "index"] {
        let named: Vec<&String> = names
            .iter()
            .filter(|name| {
                name.as_str() == stem
                    || name
                        .strip_prefix(stem)
                        .is_some_and(|rest| rest.starts_with('.'))
            })
            .collect();
        match named.as_slice() {
            [] => continue,
            [only] => {
                let path = dir.join(only.as_str());
                let plain = fs::symlink_metadata(&path).is_ok_and(|m| m.is_file());
                let extension_ok = EXTENSIONS
                    .iter()
                    .any(|ext| only.as_str() == format!("{stem}.{ext}"));
                return (plain && extension_ok).then_some(path);
            }
            _ => return None,
        }
    }
    None
}

/// The id a Plugin file's code exports, when its text leaves no doubt. Read,
/// never run. The file has to end in `export default { id: "…", … }`, or that
/// object in `Plugin.define(…)` with `Plugin` imported from OpenCode's own
/// package, and `id` can't appear anywhere else in it. Anything that could
/// make the text mean something else is refused, whatever it's for: block
/// comments, template strings, escapes, spreads, computed keys, regular
/// expressions and divisions.
pub(crate) fn declared_id(file: &Path) -> Option<String> {
    static EXPORT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r#"(?m)^export[ \t]+default[ \t]+(Plugin\.define\([ \t\r\n]*)?\{[ \t\r\n]*id[ \t]*:[ \t]*(?:"([A-Za-z0-9._@/-]+)"|'([A-Za-z0-9._@/-]+)')[ \t\r\n]*[,}]"#,
        )
        .expect("a valid pattern")
    });
    static IMPORT: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(
            r#"(?m)^import[ \t]*\{[ \t]*Plugin[ \t]*\}[ \t]*from[ \t]*["']@opencode/plugin["'][ \t]*;?[ \t]*\r?$"#,
        )
        .expect("a valid pattern")
    });
    static COMPUTED: LazyLock<regex::Regex> = LazyLock::new(|| {
        regex::Regex::new(r"[{,]\s*(?:async\s*|get\s+|set\s+|\*\s*)*\[").expect("a valid pattern")
    });
    static ID: LazyLock<regex::Regex> =
        LazyLock::new(|| regex::Regex::new(r"\bid\b").expect("a valid pattern"));

    let text = read::shipped(file).ok()??;
    if ["`", "\\", "/*", "...", "\u{2028}", "\u{2029}", "__proto__"]
        .iter()
        .any(|doubt| text.contains(doubt))
        || COMPUTED.is_match(&text)
        || ID.find_iter(&text).count() != 1
    {
        return None;
    }
    let mut exports = EXPORT.captures_iter(&text);
    let export = exports.next().filter(|_| exports.next().is_none())?;
    let defined = export.get(1).is_some();
    if defined && IMPORT.find_iter(&text).count() != 1 {
        return None;
    }
    let whole = export.get(0)?;
    let open = whole.start() + whole.as_str().find('{')?;
    let rest = after_object(&text[open..])?.trim_start();
    let rest = if defined {
        rest.strip_prefix(')')?.trim_start()
    } else {
        rest
    };
    if !rest.strip_prefix(';').unwrap_or(rest).trim().is_empty() {
        return None;
    }
    export
        .get(2)
        .or_else(|| export.get(3))
        .map(|id| id.as_str().to_owned())
}

/// What follows the object `text` starts with. `None` when its end isn't
/// certain: an unfinished string, or a `/` that isn't a line comment (it
/// could start a regular expression).
fn after_object(text: &str) -> Option<&str> {
    let mut depth = 0_usize;
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        match c {
            '"' | '\'' => loop {
                match chars.next()? {
                    (_, end) if end == c => break,
                    (_, '\n' | '\r') => return None,
                    _ => {}
                }
            },
            '/' => {
                if chars.next()?.1 != '/' {
                    return None;
                }
                while chars.next_if(|(_, c)| *c != '\n' && *c != '\r').is_some() {}
            }
            '{' | '[' | '(' => depth += 1,
            '}' | ']' | ')' => {
                depth = depth.checked_sub(1)?;
                if depth == 0 {
                    return (c == '}').then_some(&text[at + c.len_utf8()..]);
                }
            }
            _ => {}
        }
    }
    None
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
    home: &Homes,
    project: Option<&Path>,
    replace: Option<(&Path, &str)>,
    problems: &mut Vec<Problem>,
) -> Vec<(From, Directive)> {
    let mut all: Vec<(From, Directive)> = Vec::new();
    all.extend(
        found_in(&home.join(opencode::FOLDER))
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
    let fence = match project {
        Some(project) => Fence::of(home, project),
        None => Fence::none(),
    };
    for (from, file) in files {
        let text = match replace {
            Some((replaced, text)) if replaced == file => Ok(text.to_owned()),
            _ => read::text_in(&fence, &file).map(Option::unwrap_or_default),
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

/// Whether a Plugin ends up on, as far as the settings tell.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Seen {
    On,
    Off,
    /// An entry may or may not be about it: its id isn't known.
    Unknown,
}

/// One Plugin as the directives leave it.
struct Listed {
    /// Unique: what it's known by here.
    key: String,
    name: String,
    /// Whether `name` is the id its code exports, which the switch needs.
    declared: bool,
    spec: String,
    version: Option<String>,
    folder: Option<PathBuf>,
    here: Seen,
    everywhere: Seen,
    set_here: bool,
    only_here: bool,
}

impl Listed {
    fn set(&mut self, from: From, seen: Seen) {
        self.here = seen;
        match from {
            From::Global => self.everywhere = seen,
            From::Project => self.set_here = true,
        }
    }
}

/// Applies the directives in order: each Plugin they add, and whether it
/// ends up on (here, and with the global ones alone).
fn resolve(all: &[(From, Directive)]) -> Vec<Listed> {
    let mut listed: Vec<Listed> = Vec::new();
    // Whether a selector is about a Plugin whose id isn't known: it isn't when
    // it's another Plugin's id, or one of OpenCode's own.
    let may_be_about_others = |listed: &[Listed], selector: &str| {
        !selector.starts_with("opencode.")
            && !listed.iter().any(|l| l.declared && l.name == selector)
    };
    for (from, directive) in all {
        match directive {
            Directive::Add { spec, folder } => {
                let identity = identify(spec, folder.as_deref());
                let selector = folder.is_none()
                    && (spec == "*"
                        || spec.ends_with(".*")
                        || spec.starts_with("opencode.")
                        || listed.iter().any(|l| l.declared && l.name == *spec));
                // A bare word could also be the id of a Plugin turned off.
                let word = folder.is_none() && !spec.contains(['@', '/', ':']);
                let about_others = word && may_be_about_others(&listed, spec);
                let mut known = false;
                for l in &mut listed {
                    let same = if l.declared {
                        if selector {
                            matches(spec, &l.name)
                        } else {
                            identity.declared && l.name == identity.id
                        }
                    } else {
                        spec == "*" || (!selector && l.spec == *spec)
                    };
                    if same {
                        known = true;
                        l.set(*from, Seen::On);
                    } else if !l.declared && l.here == Seen::Off && about_others {
                        l.set(*from, Seen::Unknown);
                    }
                }
                if selector || known {
                    continue;
                }
                let taken = |key: &str| listed.iter().any(|l| l.key == key);
                let key = (1..)
                    .map(|n| match n {
                        1 => identity.id.clone(),
                        n => format!("{}-{n}", identity.id),
                    })
                    .find(|key| !taken(key))
                    .unwrap_or_default();
                listed.push(Listed {
                    key,
                    name: identity.id,
                    declared: identity.declared,
                    spec: spec.clone(),
                    version: identity.version,
                    folder: folder.clone(),
                    here: Seen::On,
                    everywhere: match from {
                        From::Global => Seen::On,
                        From::Project => Seen::Off,
                    },
                    set_here: *from == From::Project,
                    only_here: *from == From::Project,
                });
            }
            Directive::Remove { pattern } => {
                let about_others = may_be_about_others(&listed, pattern);
                for l in &mut listed {
                    if pattern == "*" || (l.declared && matches(pattern, &l.name)) {
                        l.set(*from, Seen::Off);
                    } else if !l.declared && l.here == Seen::On && about_others {
                        l.set(*from, Seen::Unknown);
                    }
                }
            }
        }
    }
    listed
}

/// The settings file a switch writes: the user's, or the Project's.
fn target(home: &Homes, project: Option<&Path>) -> ShownPath {
    match project {
        Some(project) => opencode::project_settings_file(home, project),
        None => opencode::settings_file(home),
    }
}

/// Takes every `-<id>` out of `doc`'s `plugins`.
fn drop_off(doc: &ConfigDoc, id: &str) -> Result<Vec<KeyEdit>, String> {
    let list = [PLUGINS.to_owned()];
    let off = Value::from(format!("-{id}"));
    let mut edits = Vec::new();
    while let Some(index) = doc.elements(&list).iter().rposition(|e| *e == off) {
        edits.push(doc.remove_element(&list, index)?);
    }
    Ok(edits)
}

/// Whether taking `-<id>` out of the file a switch writes turns it on here.
fn can_turn_on(home: &Homes, project: Option<&Path>, id: &str) -> bool {
    let file = target(home, project).path;
    let Ok(Some(text)) = read::text(&file) else {
        return false;
    };
    let Ok(doc) = ConfigDoc::parse(Format::Jsonc, Some(&text)) else {
        return false;
    };
    if drop_off(&doc, id).is_err() {
        return false;
    }
    let text = doc.text();
    resolve(&directives(
        home,
        project,
        Some((&file, &text)),
        &mut Vec::new(),
    ))
    .iter()
    .any(|l| l.declared && l.name == id && l.here == Seen::On)
}

pub(crate) fn plugins(
    home: &Homes,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let all = directives(home, project, None, problems);
    resolve(&all)
        .into_iter()
        .map(|l| {
            let state = if l.here == Seen::Off {
                State::Off
            } else {
                State::On
            };
            // The same reason, for the Project's switch and the Plugin's.
            let why_not = if !l.declared {
                Some((NoSwitch::OpenCodeIdUnknown, NotPossible::OpenCodeIdUnknown))
            } else if l.here == Seen::Off && !can_turn_on(home, project, &l.name) {
                Some((
                    NoSwitch::OpenCodeOffElsewhere,
                    NotPossible::OpenCodeOffElsewhere,
                ))
            } else {
                None
            };
            let setting = project.map(|_| ProjectSetting {
                everywhere: if l.everywhere == Seen::Off {
                    State::Off
                } else {
                    State::On
                },
                set_here: l.set_here.then_some(Sharing::SharedViaGit),
                switch: match why_not {
                    None => ProjectSwitch::Saves {
                        sharing: Sharing::SharedViaGit,
                        choices: vec![Sharing::SharedViaGit],
                    },
                    Some((_, reason)) => ProjectSwitch::NotPossible { reason },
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
                    id: format!("opencode:{}", l.key),
                    key: l.key,
                    name: l.name,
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
                    state_unknown: l.here == Seen::Unknown,
                    installed,
                    no_switch: why_not.map(|(reason, _)| reason),
                    project: setting,
                },
            }
        })
        .collect()
}

/// A `-<id>` directive in OpenCode's settings (the Project's, in a Project),
/// or, turning on, that file's own `-<id>` taken out. Nothing is ever added to
/// turn one on. Only for a Plugin whose id is certain ([`declared_id`]) and,
/// when it's off, off because of that file.
pub(crate) fn switch(
    iskillo: &Iskillo,
    plugin: &Plugin,
    on: bool,
    project: Option<&Path>,
) -> Result<Edited, PluginTurnError> {
    let sharing = project.map(|_| Sharing::SharedViaGit);
    let mut edited = Edited::open(target(&iskillo.homes(), project), Format::Jsonc, sharing)?;
    let list = vec![PLUGINS.to_owned()];
    if on {
        let edits = drop_off(&edited.doc, &plugin.name)
            .map_err(|reason| cant_edit_for(&edited.file, &reason))?;
        edited.edits.extend(edits);
        if edited.doc.get(&list) == Some(Value::Array(Vec::new())) {
            edited.set(&list, None)?;
        }
    } else {
        let off = Value::from(format!("-{}", plugin.name));
        let edit = edited
            .doc
            .push_element(&list, off)
            .map_err(|reason| cant_edit_for(&edited.file, &reason))?;
        edited.edits.push(edit);
    }
    Ok(edited)
}
