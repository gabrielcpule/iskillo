//! Install a Plugin from the copy a Safety Check checked (#31), for Claude
//! Code, Codex or OpenCode. iskillo copies the files itself, exactly as
//! checked: the Plugin's folder is copied from the checked copy and checked
//! against its git tree hash before and after (ADR 0005, [`crate::folders`]),
//! and nothing in it runs (ADR 0007). No Harness's own installer is run:
//! iskillo never runs Claude Code, Codex or OpenCode.
//!
//! **Claude Code.** `claude plugin install` isn't used: it would mean running
//! Claude Code, and when Claude Code copies a Plugin into its cache it also
//! installs its Node.js packages there ("When Claude Code copies a plugin
//! into the cache, it also installs the plugin's Node.js package
//! dependencies there"; "You can't turn the automatic install off",
//! <https://code.claude.com/docs/en/plugins/loading>), so the installed
//! result would no longer be what was checked. Instead iskillo keeps its own
//! local marketplace, `iskillo`, in `~/.claude/iskillo-marketplace` (its
//! `.claude-plugin/marketplace.json` lists each Plugin by a relative path,
//! `./<name>`, with the checked folder copied beside it), registered in the
//! user's settings as `extraKnownMarketplaces.iskillo` with a `directory`
//! source, and the Plugin turned on or off with `enabledPlugins
//! ."<name>@iskillo"`. Verified against Claude Code's docs (December 2026):
//!
//! - <https://code.claude.com/docs/en/settings-reference#extraknownmarketplaces>:
//!   "`directory`: a local filesystem path, with `path`"; "Claude Code
//!   registers each marketplace it doesn't already know", "Immediately from
//!   user or managed settings".
//! - <https://code.claude.com/docs/en/plugins/marketplace-reference>: `name`,
//!   `owner` (with `name`) and `plugins` are required; an entry needs `name`
//!   and `source`; a relative source "Must start with `./`" and resolves from
//!   the marketplace root, the folder holding `.claude-plugin/`; for a
//!   `directory` marketplace "Claude Code has the marketplace's files".
//! - <https://code.claude.com/docs/en/plugins/loading>: "Relative-path
//!   plugins in a marketplace you added from a local path: the plugin loads
//!   in place from its path inside the marketplace folder", with nothing to
//!   run ("you have nothing to run, because the plugin loads at session
//!   start"), and "Claude Code doesn't install the dependencies into the
//!   source directory". "A marketplace added from a local `file` or
//!   `directory` source has no copy" under `marketplaces/`, and such a
//!   marketplace is never refreshed from the network before an install.
//!   `enabledPlugins` decides whether it loads, as for any marketplace Plugin
//!   (`<name>` is "the entry name in `marketplace.json`").
//!
//! So what Claude Code loads is the folder iskillo copied and hashed: there
//! is no native installer whose result could differ from what was checked,
//! and the "hash after, turn off on a mismatch" path ADR 0005 asks of native
//! installers has nothing to apply to. The copy is hashed before it's put in
//! place, and a folder that doesn't match is never put there.
//!
//! **Codex.** The Plugin's folder goes into Codex's cache,
//! `~/.codex/plugins/cache/iskillo/<name>/<version>/` (`<version>` the
//! manifest's, or `local`), exactly where Codex's own installer puts it
//! (`PluginStore::plugin_root` in `codex-rs/core-plugins/src/store.rs`,
//! `DEFAULT_PLUGIN_VERSION` in `codex-rs/core-plugin-common/src/installed.rs`,
//! openai/codex `aa7be69`); Codex loads a configured Plugin from there
//! without asking any marketplace (`load_plugin` in
//! `codex-rs/core-plugins/src/loader.rs`), and its cache refresh only touches
//! Plugins of marketplaces it discovers, which `iskillo` isn't. The switch is
//! `[plugins."<name>@iskillo"] enabled` in `config.toml` (see
//! [`crate::plugins::codex`]). Codex reads a Claude Code manifest too
//! (`find_plugin_manifest_path`), so a Claude Code Plugin can go to both.
//!
//! **OpenCode.** OpenCode loads every folder it finds in
//! `~/.config/opencode/plugins` (see [`crate::plugins::opencode`]). iskillo
//! installs a checked folder there only when the file OpenCode would run and
//! the id it exports are certain from the text
//! ([`crate::plugins::opencode::folder_entry`]), since "Install, keep it
//! off" is a `-<id>` in OpenCode's settings, and only Everywhere.
//!
//! Lifecycle scripts (`package.json` `preinstall`, `postinstall`, an
//! `install.sh`) are copied as plain files and never run.

use crate::config_doc::Format;
use crate::detect::{description, join};
use crate::folders;
use crate::install::{
    InstallError, InstallOutcome, InstallPlan, InstallTarget, Planned, TargetNote, folder_name,
    high_risk, project_name, resolve_for, summary_of,
};
use crate::inventory::{ItemKind, Scope};
use crate::opencode;
use crate::plan::{Change, FolderWrite, Sharing};
use crate::plugins::claude_code::{ENABLED_PLUGINS, USER_SETTINGS};
use crate::plugins::opencode::{PLUGINS as OPENCODE_PLUGINS, declared_id, folder_entry};
use crate::plugins::read as plugin_read;
use crate::safety::CheckedCopy;
use crate::turn::{Edited, unreadable};
use crate::{Harness, InstallChoices, Iskillo, ShownPath};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// iskillo's own Claude Code marketplace: its name, and its folder from the
/// home.
pub(crate) const MARKETPLACE: &str = "iskillo";
pub(crate) const MARKETPLACE_FOLDER: &str = ".claude/iskillo-marketplace";
/// The marketplace's catalogue, from its folder.
const CATALOGUE: &str = ".claude-plugin/marketplace.json";
/// Codex's Plugin cache, from the home.
const CODEX_CACHE: &str = ".codex/plugins/cache";
/// Where OpenCode finds Plugin folders, from the home.
const OPENCODE_FOLDER: &str = ".config/opencode/plugins";

/// The Plugin to install.
#[derive(Debug, Clone)]
struct Chosen {
    /// Its name, which is its folder's name too.
    name: String,
    /// Its folder in the checked copy, from the copy's folder (`""` for the
    /// copy itself).
    inside: String,
    /// Its manifest's version, when it has one Codex takes as a folder name.
    version: Option<String>,
    /// Which Harnesses can load it.
    claude_code: bool,
    codex: bool,
    /// For an OpenCode Plugin: the id its code exports.
    opencode_id: Option<String>,
}

/// The OpenCode Plugin `copy` itself is, when its folder is one whose
/// entry file and exported id are certain: its id.
pub(crate) fn opencode_candidate(copy: &CheckedCopy) -> Option<String> {
    folder_entry(copy.path()).and_then(|entry| declared_id(&entry))
}

/// The Plugin `asked` names in `copy` (by manifest path or name), or its
/// only one.
fn choose(copy: &CheckedCopy, asked: Option<&str>) -> Result<Chosen, InstallError> {
    let report = copy.report();
    let entries = &report.inventory.plugins;
    if entries.is_empty() {
        let id = opencode_candidate(copy).ok_or(InstallError::NoSkill)?;
        if asked.is_some_and(|asked| asked != id) {
            return Err(InstallError::UnknownSkill(
                asked.unwrap_or_default().to_owned(),
            ));
        }
        let name = folder_name(None, &opencode_folder_name(&id))?;
        return Ok(Chosen {
            name,
            inside: String::new(),
            version: None,
            claude_code: false,
            codex: false,
            opencode_id: Some(id),
        });
    }
    let entry = match asked {
        Some(asked) => {
            let named: Vec<_> = entries
                .iter()
                .filter(|e| e.manifest == asked || e.name == asked)
                .collect();
            match named.as_slice() {
                [] => return Err(InstallError::UnknownSkill(asked.to_owned())),
                [only] => *only,
                several => {
                    return Err(InstallError::ChooseAPlugin {
                        plugins: several.iter().map(|e| e.manifest.clone()).collect(),
                    });
                }
            }
        }
        None => match entries.as_slice() {
            [only] => only,
            several => {
                return Err(InstallError::ChooseAPlugin {
                    plugins: several.iter().map(|e| e.name.clone()).collect(),
                });
            }
        },
    };
    let inside = [".claude-plugin/plugin.json", ".codex-plugin/plugin.json"]
        .iter()
        .find_map(|manifest| {
            if entry.manifest == *manifest {
                Some(String::new())
            } else {
                entry
                    .manifest
                    .strip_suffix(&format!("/{manifest}"))
                    .map(str::to_owned)
            }
        })
        .ok_or(InstallError::NoSkill)?;
    let name = folder_name(Some(&entry.name), "")?;
    if name.contains("..") {
        return Err(InstallError::UnsafeName(name));
    }
    let root = folder_in(copy.path(), &inside);
    let manifest = |rel: &str| {
        plugin_read::json_in(copy.path(), &join(&root, rel))
            .ok()
            .flatten()
    };
    let claude = manifest(".claude-plugin/plugin.json");
    let codex = manifest(".codex-plugin/plugin.json");
    let version = codex
        .as_ref()
        .or(claude.as_ref())
        .and_then(|m| m.get("version").and_then(Value::as_str).map(str::trim))
        .filter(|v| is_version_folder(v))
        .map(str::to_owned);
    Ok(Chosen {
        name,
        inside,
        version,
        claude_code: claude.is_some(),
        codex: claude.is_some() || codex.is_some(),
        opencode_id: None,
    })
}

/// A Codex version folder name (`validate_plugin_version_segment`): letters,
/// digits, `.`, `+`, `_` and `-`, not `.` or `..`.
fn is_version_folder(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && !matches!(version, "." | "..")
        && !version.starts_with('.')
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.' | '+'))
}

/// A folder name for the OpenCode Plugin with id `id`.
fn opencode_folder_name(id: &str) -> String {
    id.trim_start_matches('@')
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.') {
                c
            } else {
                '-'
            }
        })
        .collect()
}

fn folder_in(root: &Path, inside: &str) -> PathBuf {
    inside
        .split('/')
        .filter(|part| !part.is_empty())
        .fold(root.to_path_buf(), |path, part| path.join(part))
}

impl Chosen {
    fn loads_in(&self, harness: Harness, in_project: bool) -> bool {
        match harness {
            Harness::ClaudeCode => self.claude_code,
            Harness::Codex => self.codex,
            Harness::OpenCode => self.opencode_id.is_some() && !in_project,
        }
    }
}

impl Iskillo {
    /// Plans installing a Plugin from `copy` (see the module docs), as
    /// `choices` says.
    pub(crate) fn plan_plugin_install(
        &self,
        copy: &CheckedCopy,
        choices: &InstallChoices,
        at: String,
    ) -> Result<InstallPlan, InstallError> {
        let report = copy.report();
        let chosen = choose(copy, choices.plugin.as_deref())?;
        let from = folder_in(copy.path(), &chosen.inside);
        // What was checked, not what's there now (ADR 0005).
        let hash = copy
            .hash_of(&chosen.inside)
            .ok_or(InstallError::CopyChanged)?
            .to_owned();
        if folders::tree_hash(&from).ok().as_deref() != Some(hash.as_str()) {
            return Err(InstallError::CopyChanged);
        }
        let name = chosen.name.clone();
        let project = match &choices.project {
            None => None,
            Some(folder) if folder.is_dir() => Some(self.project_folder_of(folder)),
            Some(folder) => {
                return Err(InstallError::ProjectNotFound(folder.display().to_string()));
            }
        };
        let in_project = project.is_some();
        let high_risk = high_risk(report);
        let kept_off_for_risk = choices.turn_on && high_risk && !choices.risk_acknowledged;
        let turn_on = choices.turn_on && !kept_off_for_risk;
        let on_machine = self.inventory(Scope::Global).harnesses;
        let picked = resolve_for(
            &on_machine,
            &choices.harnesses,
            |h| chosen.loads_in(h, in_project),
            |h| sharing_choices(h, in_project),
            |h| !in_project || h == Harness::ClaudeCode,
        )?;

        let mut planned = Planned::new(name.clone(), ItemKind::Plugin);
        let mut targets = Vec::new();
        let mut outcome = InstallOutcome {
            project: project.as_ref().map(|p| project_name(&p.path)),
            gets_it: Vec::new(),
            everywhere_in: Vec::new(),
            starts_on: turn_on,
            kept_off_for_risk,
            turned_off_in: Vec::new(),
            shared_settings: 0,
        };
        let mut item_id = None;
        for &harness in &on_machine {
            let choice = picked.iter().find(|c| c.harness == harness).copied();
            let mut notes = Vec::new();
            if !chosen.loads_in(harness, false) {
                notes.push(TargetNote::CantLoad);
            } else if in_project && harness == Harness::OpenCode {
                notes.push(TargetNote::EverywhereOnly);
            } else if in_project && harness == Harness::Codex {
                notes.push(TargetNote::NoJustMe);
            }
            targets.push(InstallTarget {
                harness,
                ticked: choice.is_some(),
                sharing: choice.and_then(|c| c.sharing),
                sharing_choices: sharing_choices(harness, in_project),
                reads_library: false,
                notes,
            });
            let Some(choice) = choice else { continue };
            outcome.gets_it.push(harness);
            let project_folder = project.clone();
            match harness {
                Harness::ClaudeCode => {
                    item_id.get_or_insert(format!("claude:{name}@{MARKETPLACE}"));
                    self.plan_claude_plugin(
                        &mut planned,
                        &chosen,
                        (&from, &hash),
                        turn_on,
                        project_folder.map(|p| (p, choice.sharing.unwrap_or(Sharing::JustMe))),
                    )?;
                }
                Harness::Codex => {
                    item_id.get_or_insert(format!("codex:{name}@{MARKETPLACE}"));
                    self.plan_codex_plugin(
                        &mut planned,
                        &chosen,
                        (&from, &hash),
                        turn_on,
                        project_folder,
                    )?;
                }
                Harness::OpenCode => {
                    let id = chosen.opencode_id.clone().unwrap_or_default();
                    item_id.get_or_insert(format!("opencode:{id}"));
                    self.plan_opencode_plugin(&mut planned, &chosen, (&from, &hash), turn_on)?;
                }
            }
        }
        outcome.shared_settings = planned.shared_files();
        let mut plan = planned.finish()?;
        let conflicts = self.others_changed(&plan.files, project.as_ref().map(|p| &*p.path), &[]);
        if !conflicts.is_empty() {
            return Err(InstallError::WouldChangeOthers {
                skill: name,
                conflicts,
                targets,
            });
        }
        plan.summary = summary_of(&name, &outcome, &[]);
        Ok(InstallPlan {
            kind: ItemKind::Plugin,
            choices: InstallChoices {
                skill: None,
                plugin: Some(
                    chosen
                        .opencode_id
                        .clone()
                        .unwrap_or_else(|| manifest_path(&chosen)),
                ),
                mcp_server: None,
                project: project.as_ref().map(|p| p.path.clone()),
                harnesses: Some(picked),
                turn_on,
                risk_acknowledged: choices.risk_acknowledged,
            },
            skill: name,
            item_id: item_id.unwrap_or_default(),
            targets,
            outcome,
            plan,
            high_risk,
            at,
            needs_setup: Vec::new(),
            version: chosen.version.clone(),
        })
    }

    /// The empty folders `at`'s parents need, outermost first, up to (not
    /// including) the home, or `$CODEX_HOME` or `$XDG_CONFIG_HOME` when it's
    /// in one: each one that isn't there yet, made by the plan so its Undo
    /// takes it away again.
    fn missing_parents(&self, planned: &mut Planned, at: &Path) {
        let homes = self.homes();
        let home = homes.root_of(at);
        let mut missing = Vec::new();
        let mut parent = at.parent();
        while let Some(folder) = parent {
            if folder == home || !folder.starts_with(home) || folders::exists(folder) {
                break;
            }
            missing.push(folder.to_path_buf());
            parent = folder.parent();
        }
        for folder in missing.into_iter().rev() {
            let shown = self.shown(folder);
            if !planned.folders.iter().any(|f| f.at().path == shown.path) {
                planned.folders.push(FolderWrite::MakeFolder { at: shown });
            }
        }
    }

    /// The checked folder copied to `at`, which must not be there yet.
    fn add_plugin_folder(
        &self,
        planned: &mut Planned,
        harness: Harness,
        name: &str,
        at: ShownPath,
        (from, hash): (&Path, &str),
    ) -> Result<(), InstallError> {
        if folders::exists(&at.path) {
            return Err(InstallError::AlreadyInstalled {
                name: name.to_owned(),
                at,
            });
        }
        self.missing_parents(planned, &at.path);
        planned.folders.push(FolderWrite::AddFolder {
            at: at.clone(),
            from: from.to_path_buf(),
            hash: hash.to_owned(),
        });
        planned.step(
            Some(harness),
            Change::AddItem {
                item: name.to_owned(),
            },
            at,
            None,
            None,
        );
        Ok(())
    }

    /// Claude Code: the folder into iskillo's marketplace, the marketplace's
    /// catalogue, its registration in the user's settings, and the switch
    /// (in the user's settings everywhere; in a Project, on in its Just-me
    /// file, and nothing when it stays off).
    fn plan_claude_plugin(
        &self,
        planned: &mut Planned,
        chosen: &Chosen,
        copy: (&Path, &str),
        on: bool,
        project: Option<(ShownPath, Sharing)>,
    ) -> Result<(), InstallError> {
        let harness = Harness::ClaudeCode;
        let name = &chosen.name;
        let marketplace = join(self.home(), MARKETPLACE_FOLDER);
        let at = self.shown(marketplace.join(name));
        self.add_plugin_folder(planned, harness, name, at, copy)?;

        // The catalogue lists it by a relative path.
        let catalogue = self.shown(join(&marketplace, CATALOGUE));
        self.missing_parents(planned, &catalogue.path);
        let mut edited = Edited::open(catalogue, Format::Json, None)?;
        let bad = unreadable(&edited.file);
        let owned_by = edited.doc.get(&["name".to_owned()]);
        if owned_by.as_ref().is_some_and(|n| n != MARKETPLACE) {
            return Err(InstallError::Unreadable {
                file: edited.file.shown.clone(),
                reason: "it isn't iskillo's marketplace".to_owned(),
            });
        }
        let plugins = vec!["plugins".to_owned()];
        if edited
            .doc
            .elements(&plugins)
            .iter()
            .any(|entry| entry.get("name").and_then(Value::as_str) == Some(name))
        {
            return Err(InstallError::AlreadyInstalled {
                name: name.clone(),
                at: edited.file.clone(),
            });
        }
        if owned_by.is_none() {
            for (key, value) in [
                ("name", json!(MARKETPLACE)),
                ("owner", json!({ "name": MARKETPLACE })),
            ] {
                if let Some(edit) = edited
                    .doc
                    .set(&[key.to_owned()], Some(value))
                    .map_err(&bad)?
                {
                    edited.edits.push(edit);
                }
            }
        }
        let entry = json!({ "name": name, "source": format!("./{name}") });
        if edited.doc.get(&plugins).is_none() {
            if let Some(edit) = edited
                .doc
                .set(&plugins, Some(Value::Array(vec![entry])))
                .map_err(&bad)?
            {
                edited.edits.push(edit);
            }
        } else {
            let edit = edited.doc.push_element(&plugins, entry).map_err(&bad)?;
            edited.edits.push(edit);
        }
        let change = Change::AddItem { item: name.clone() };
        planned.edited_as(self, Some(harness), change.clone(), None, edited)?;

        // The marketplace, registered where Claude Code reads it at once.
        let user = self.shown(join(self.home(), USER_SETTINGS));
        let mut settings = Edited::open(user, Format::Json, None)?;
        let bad = unreadable(&settings.file);
        let registered = vec!["extraKnownMarketplaces".to_owned(), MARKETPLACE.to_owned()];
        let source =
            json!({ "source": { "source": "directory", "path": path_text(&marketplace) } });
        match settings.doc.get(&registered) {
            Some(existing) if existing.get("source") == source.get("source") => {}
            Some(_) => {
                return Err(InstallError::Unreadable {
                    file: settings.file.shown.clone(),
                    reason: "it registers another marketplace called iskillo".to_owned(),
                });
            }
            None => {
                if let Some(edit) = settings.doc.set(&registered, Some(source)).map_err(&bad)? {
                    settings.edits.push(edit);
                }
            }
        }
        let key = vec![ENABLED_PLUGINS.to_owned(), format!("{name}@{MARKETPLACE}")];
        if project.is_none()
            && let Some(edit) = settings
                .doc
                .set(&key, Some(Value::Bool(on)))
                .map_err(&bad)?
        {
            settings.edits.push(edit);
        }
        planned.edited_as(self, Some(harness), change, None, settings)?;

        // In a Project: on there, in the file for its sharing.
        if let (Some((project, sharing)), true) = (project, on) {
            let file = match sharing {
                Sharing::JustMe => self.claude_local_file(&project.path),
                Sharing::SharedViaGit => self.claude_shared_file(&project.path),
            };
            let mut edited = Edited::open(file, Format::Json, Some(sharing))?;
            let bad = unreadable(&edited.file);
            if let Some(edit) = edited
                .doc
                .set(&key, Some(Value::Bool(true)))
                .map_err(&bad)?
            {
                edited.edits.push(edit);
            }
            planned.edited_as(
                self,
                Some(harness),
                Change::TurnOn { item: name.clone() },
                Some(project),
                edited,
            )?;
        }
        Ok(())
    }

    /// Codex: the folder into its cache, and `[plugins."<name>@iskillo"]
    /// enabled` in the user's `config.toml` (in a Project, on in the
    /// Project's, Shared via git, and nothing when it stays off).
    fn plan_codex_plugin(
        &self,
        planned: &mut Planned,
        chosen: &Chosen,
        copy: (&Path, &str),
        on: bool,
        project: Option<ShownPath>,
    ) -> Result<(), InstallError> {
        let harness = Harness::Codex;
        let name = &chosen.name;
        let base = self.homes().join(CODEX_CACHE).join(MARKETPLACE).join(name);
        // An empty folder (an Undo stopped before tidying it away) holds no
        // Plugin.
        let empty = std::fs::read_dir(&base).is_ok_and(|mut entries| entries.next().is_none());
        if folders::exists(&base) && !empty {
            return Err(InstallError::AlreadyInstalled {
                name: name.clone(),
                at: self.shown(base),
            });
        }
        let version = chosen.version.as_deref().unwrap_or("local");
        let at = self.shown(base.join(version));
        self.add_plugin_folder(planned, harness, name, at, copy)?;
        let (file, sharing) = match &project {
            None => (
                self.shown(self.homes().join(description(harness).skill_switches)),
                None,
            ),
            Some(project) => (
                self.shown(crate::detect::in_folder(
                    &project.path,
                    ".codex/config.toml",
                )),
                Some(Sharing::SharedViaGit),
            ),
        };
        if project.is_some() && !on {
            return Ok(());
        }
        let mut edited = Edited::open(file, Format::Toml, sharing)?;
        let bad = unreadable(&edited.file);
        let key = vec![
            "plugins".to_owned(),
            format!("{name}@{MARKETPLACE}"),
            "enabled".to_owned(),
        ];
        if let Some(edit) = edited.doc.set(&key, Some(Value::Bool(on))).map_err(&bad)? {
            edited.edits.push(edit);
        }
        let change = if on {
            Change::TurnOn { item: name.clone() }
        } else {
            Change::TurnOff { item: name.clone() }
        };
        planned.edited_as(self, Some(harness), change, project, edited)
    }

    /// OpenCode: the folder into its `plugins` folder, and, kept off, a
    /// `-<id>` in its settings (its own off switch).
    fn plan_opencode_plugin(
        &self,
        planned: &mut Planned,
        chosen: &Chosen,
        copy: (&Path, &str),
        on: bool,
    ) -> Result<(), InstallError> {
        let harness = Harness::OpenCode;
        let name = &chosen.name;
        let id = chosen.opencode_id.clone().unwrap_or_default();
        let at = self.shown(self.homes().join(OPENCODE_FOLDER).join(name));
        // Off first, so it never loads on its own while installing.
        if !on {
            let mut edited =
                Edited::open(opencode::settings_file(&self.homes()), Format::Jsonc, None)?;
            let bad = unreadable(&edited.file);
            let edit = edited
                .doc
                .push_element(
                    &[OPENCODE_PLUGINS.to_owned()],
                    Value::from(format!("-{id}")),
                )
                .map_err(&bad)?;
            edited.edits.push(edit);
            planned.edited_as(
                self,
                Some(harness),
                Change::TurnOff { item: name.clone() },
                None,
                edited,
            )?;
        }
        self.add_plugin_folder(planned, harness, name, at, copy)
    }
}

/// How a Harness can save a Plugin's switch in a Project: Claude Code Just
/// me only (shared via git, teammates would get the switch without
/// iskillo's marketplace, which only this computer has), Codex Shared via
/// git (the user's file has no per-Project Plugin key), OpenCode not at all
/// here.
fn sharing_choices(harness: Harness, in_project: bool) -> Vec<Sharing> {
    match (harness, in_project) {
        (_, false) | (Harness::OpenCode, true) => Vec::new(),
        (Harness::ClaudeCode, true) => vec![Sharing::JustMe],
        (Harness::Codex, true) => vec![Sharing::SharedViaGit],
    }
}

/// The Plugin's manifest path in the checked copy, as the install's choice.
fn manifest_path(chosen: &Chosen) -> String {
    let manifest = if chosen.claude_code {
        ".claude-plugin/plugin.json"
    } else {
        ".codex-plugin/plugin.json"
    };
    match chosen.inside.as_str() {
        "" => manifest.to_owned(),
        inside => format!("{inside}/{manifest}"),
    }
}

/// A folder as text for a settings file: with `/` on every platform, as
/// Claude Code's docs write paths.
fn path_text(path: &Path) -> String {
    path.display().to_string().replace('\\', "/")
}
