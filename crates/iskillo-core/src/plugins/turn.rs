//! Turning a Plugin on or off with its Harness's own switch (ADR 0002). A
//! Plugin is never uninstalled or moved; only the switch changes.
//!
//! - Claude Code: `enabledPlugins` (see [`super::claude_code`]). Everywhere,
//!   the user's `~/.claude/settings.json` gets `true` or `false`, as Claude
//!   Code's own `/plugin` menu writes it, so off and on again leaves the file
//!   as it was. In a Project, Just me by default (ADR 0006):
//!   `.claude/settings.local.json`; or the shared `.claude/settings.json`
//!   when asked for (then the Just-me files' own values, which would win, are
//!   dropped too). The shared file always gets `true` or `false`: no entry
//!   means off for a teammate, whatever this user's own settings say. The
//!   Just-me file's key is removed when the files under it say the same.
//! - Codex: `[plugins."<id>"] enabled` (see [`super::codex`]).
//!   Always written, never removed: the table may be the team's.
//! - OpenCode: a `-<id>` directive in `plugins` (see [`super::opencode`]).
//!   Turning on only takes it out again.
//!
//! Claude Code picks the change up with `/reload-plugins` or in a new
//! session (<https://code.claude.com/docs/en/plugins/loading>).

use super::claude_code::{self, ENABLED_PLUGINS, Layers, USER_SETTINGS};
use super::{NoSwitch, Plugin, codex, opencode, read};
use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::{join, shown_from_home};
use crate::git_ignore::KeepOut;
use crate::inventory::project::{claude_local_settings, claude_shared_settings};
use crate::inventory::{ItemKind, ProjectSwitch, Scope, State};
use crate::plan::{Change, FileWrite, Plan, Sharing, Step};
use crate::{Harness, Iskillo, ShownPath};
use serde_json::Value;
use std::path::Path;

/// Why a Plugin's Turn on / Turn off couldn't be planned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum PluginTurnError {
    #[error("there's no plugin {0}")]
    NotFound(String),
    #[error("{plugin} is already {} in {harness}", if *.on { "on" } else { "off" })]
    AlreadyThere {
        plugin: String,
        harness: Harness,
        on: bool,
    },
    #[error("{harness} has no switch for {plugin}: {}", no_switch_words(*.reason))]
    NoSwitch {
        plugin: String,
        harness: Harness,
        reason: NoSwitch,
    },
    #[error("{harness} can't turn {plugin} on or off for one project")]
    NotForOneProject { plugin: String, harness: Harness },
    #[error("{harness} can't save a project setting for a plugin {}", sharing_words(*.sharing))]
    SharingNotPossible { harness: Harness, sharing: Sharing },
    #[error("couldn't read {file}: {reason}")]
    SettingsUnreadable { file: String, reason: String },
    /// The setting the switch would change takes its value from `{env:…}`,
    /// which only OpenCode fills in. The file was read fine.
    #[error(
        "{file} takes this setting from {{env:…}}, which only OpenCode fills in, so iskillo left it alone. Nothing was written. Change it in the file yourself."
    )]
    ValueFromEnv { file: String },
    /// The plan would leave every file as it is (see
    /// [`crate::TurnError::NothingToChange`]).
    #[error(
        "turning {plugin} {} in {harness} would change no file iskillo writes, so nothing was written",
        if *.on { "on" } else { "off" }
    )]
    NothingToChange {
        plugin: String,
        harness: Harness,
        on: bool,
    },
    /// The change would be saved in `file`, shared with the team through
    /// git, and the user didn't choose Shared via git.
    #[error(
        "{harness} saves this project setting in {file}, which is shared through git, so teammates would get it too. Nothing was written."
    )]
    SharedNotChosen { harness: Harness, file: String },
    /// The Project's Just-me file is tracked by git, so whatever it holds
    /// reaches the team; save Shared via git instead.
    #[error(
        "This project's settings.local.json is shared through git, so it can't hold a Just-me setting"
    )]
    SharedThroughGit { file: String },
    /// The setting is written in a form the editor doesn't handle, such as an
    /// inline table.
    #[error("{file} has this setting in a form iskillo can't edit; change it there")]
    CantEdit { file: String },
}

fn no_switch_words(reason: NoSwitch) -> &'static str {
    match reason {
        NoSwitch::CodexRemotePlugin => {
            "it was installed from your ChatGPT account, which turns it on and off"
        }
        NoSwitch::OpenCodeIdUnknown => {
            "its code sets the id the switch needs, and iskillo can't read it"
        }
        NoSwitch::OpenCodeOffElsewhere => {
            "another setting turns it off, and adding its name could install a package of that name"
        }
        NoSwitch::CodexPluginsOff => "`[features] plugins = false` turns every plugin off",
        NoSwitch::Organization => "your organization's settings decide",
    }
}

fn sharing_words(sharing: Sharing) -> &'static str {
    match sharing {
        Sharing::JustMe => "just for you",
        Sharing::SharedViaGit => "shared via git",
    }
}

/// The edits to one settings file, worked out but not written.
pub(crate) struct Edited {
    pub(crate) file: ShownPath,
    pub(crate) before: Option<String>,
    pub(crate) doc: ConfigDoc,
    pub(crate) edits: Vec<KeyEdit>,
    pub(crate) sharing: Option<Sharing>,
    /// A supporting write the plan's steps don't show (git's exclude list).
    pub(crate) quiet: bool,
}

impl Edited {
    pub(crate) fn open(
        file: ShownPath,
        format: Format,
        sharing: Option<Sharing>,
    ) -> Result<Edited, PluginTurnError> {
        let unreadable = unreadable(&file);
        let before = read::text(&file.path).map_err(&unreadable)?;
        let doc = ConfigDoc::parse(format, before.as_deref()).map_err(&unreadable)?;
        Ok(Edited {
            file,
            before,
            doc,
            edits: Vec::new(),
            sharing,
            quiet: false,
        })
    }

    /// Sets (or with `None` removes) the key at `path`. Removing the last
    /// key of its object removes the object too, so a setting iskillo added
    /// and took away again leaves no trace.
    pub(crate) fn set(
        &mut self,
        path: &[String],
        value: Option<Value>,
    ) -> Result<(), PluginTurnError> {
        let removing = value.is_none();
        let edit = self
            .doc
            .set(path, value)
            .map_err(|reason| cant_edit_for(&self.file, &reason))?;
        self.edits.extend(edit);
        if removing
            && let Some((_, parent)) = path.split_last()
            && !parent.is_empty()
            && self.doc.get(parent) == Some(Value::Object(serde_json::Map::new()))
        {
            let edit = self
                .doc
                .set(parent, None)
                .map_err(|reason| cant_edit_for(&self.file, &reason))?;
            self.edits.extend(edit);
        }
        Ok(())
    }
}

pub(crate) fn cant_edit(file: &ShownPath) -> PluginTurnError {
    PluginTurnError::CantEdit {
        file: file.shown.clone(),
    }
}

/// Why an edit to `file` was refused: a value OpenCode fills in from
/// `{env:…}`, or a form the editor doesn't handle.
pub(crate) fn cant_edit_for(file: &ShownPath, reason: &str) -> PluginTurnError {
    if reason == crate::parse::ENV_VALUE {
        PluginTurnError::ValueFromEnv {
            file: file.shown.clone(),
        }
    } else {
        cant_edit(file)
    }
}

pub(crate) fn unreadable(file: &ShownPath) -> impl Fn(String) -> PluginTurnError + use<> {
    let shown = file.shown.clone();
    move |reason| {
        if reason == crate::parse::ENV_VALUE {
            PluginTurnError::ValueFromEnv {
                file: shown.clone(),
            }
        } else {
            PluginTurnError::SettingsUnreadable {
                file: shown.clone(),
                reason,
            }
        }
    }
}

impl Iskillo {
    /// Plans turning the Plugin `plugin` (its id, its `<name>@<marketplace>`
    /// key or its name) on or off for `harness` in `scope`, with that
    /// Harness's own switch. In a Project it saves the way that Harness saves
    /// by default: Just me where it can. Reads only; apply the plan with
    /// [`Iskillo::apply`].
    pub fn plan_turn_plugin(
        &self,
        plugin: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
    ) -> Result<Plan, PluginTurnError> {
        self.plan_turn_plugin_with(plugin, harness, scope, on, None)
            .and_then(|plan| self.plugin_inside_projects(plan))
    }

    /// Like [`Iskillo::plan_turn_plugin`] in a Project, saving as `sharing`.
    /// Refused when the Harness can't save that way there. Everywhere,
    /// `sharing` doesn't apply and is ignored.
    pub fn plan_turn_plugin_as(
        &self,
        plugin: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
        sharing: Sharing,
    ) -> Result<Plan, PluginTurnError> {
        self.plan_turn_plugin_with(plugin, harness, scope, on, Some(sharing))
            .and_then(|plan| self.plugin_inside_projects(plan))
    }

    /// `plan`, unless one of its files is a Project's file that leads
    /// outside the Project (see [`crate::read::Fence`]).
    fn plugin_inside_projects(&self, plan: Plan) -> Result<Plan, PluginTurnError> {
        match crate::writes::outside_project(self.home(), &plan) {
            Some((file, reason)) => Err(PluginTurnError::SettingsUnreadable { file, reason }),
            None => Ok(plan),
        }
    }

    fn plan_turn_plugin_with(
        &self,
        wanted: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
        chosen: Option<Sharing>,
    ) -> Result<Plan, PluginTurnError> {
        let plugins = self.plugins(scope.clone());
        let found = |test: &dyn Fn(&Plugin) -> bool| {
            plugins
                .all()
                .find(|p| p.harness == harness && test(p))
                .cloned()
        };
        let plugin = found(&|p| p.id == wanted || p.key == wanted)
            .or_else(|| found(&|p| p.name == wanted))
            .ok_or_else(|| PluginTurnError::NotFound(wanted.to_owned()))?;
        if let Some(reason) = plugin.no_switch {
            return Err(PluginTurnError::NoSwitch {
                plugin: plugin.name.clone(),
                harness,
                reason,
            });
        }
        if (plugin.state == State::On) == on {
            return Err(PluginTurnError::AlreadyThere {
                plugin: plugin.name.clone(),
                harness,
                on,
            });
        }
        let change = if on {
            Change::TurnOn {
                item: plugin.name.clone(),
            }
        } else {
            Change::TurnOff {
                item: plugin.name.clone(),
            }
        };
        let turn = if on { "on" } else { "off" };

        let Scope::Project(folder) = &scope else {
            let edited = match harness {
                Harness::ClaudeCode => vec![self.claude_plugin_switch(&plugin, on)?],
                Harness::Codex => vec![codex::switch(self, &plugin, on, None)?],
                Harness::OpenCode => vec![opencode::switch(self, &plugin, on, None)?],
            };
            let plan = plan(
                format!("Turn {turn} {} in {harness} everywhere.", plugin.name),
                harness,
                change,
                None,
                edited,
            );
            return changes_something(plan, &plugin.name, harness, on);
        };

        let project =
            self.shown_path(dunce::canonicalize(folder).unwrap_or_else(|_| folder.clone()));
        let setting = plugin
            .project
            .as_ref()
            .expect("every Plugin has a project setting in a project");
        let sharing = match &setting.switch {
            ProjectSwitch::NotPossible { .. } => {
                return Err(PluginTurnError::NotForOneProject {
                    plugin: plugin.name.clone(),
                    harness,
                });
            }
            ProjectSwitch::Saves {
                sharing: default,
                choices,
            } => {
                let sharing = chosen.unwrap_or(*default);
                if !choices.contains(&sharing) {
                    return Err(PluginTurnError::SharingNotPossible { harness, sharing });
                }
                sharing
            }
        };
        let edited = match harness {
            Harness::ClaudeCode => {
                self.claude_plugin_project_switch(&plugin, &project.path, on, sharing)?
            }
            Harness::Codex => vec![codex::switch(self, &plugin, on, Some(&project.path))?],
            Harness::OpenCode => vec![opencode::switch(self, &plugin, on, Some(&project.path))?],
        };
        let project_name = project
            .path
            .file_name()
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_else(|| project.shown.clone());
        let folder = project.path.clone();
        let plan = plan(
            format!(
                "Turn {turn} {} in {harness} in {project_name}, {}.",
                plugin.name,
                match sharing {
                    Sharing::JustMe => "just for you",
                    Sharing::SharedViaGit => "shared via git",
                }
            ),
            harness,
            change,
            Some(project),
            edited,
        );
        let mut plan = changes_something(plan, &plugin.name, harness, on)?;
        if chosen.is_none()
            && let Some(file) = plan.first_shared_file()
        {
            return Err(PluginTurnError::SharedNotChosen {
                harness,
                file: file.shown.clone(),
            });
        }
        if harness == Harness::ClaudeCode {
            self.note_repository(&mut plan, &folder);
        }
        Ok(plan)
    }

    pub(crate) fn shown_path(&self, path: std::path::PathBuf) -> ShownPath {
        ShownPath {
            shown: shown_from_home(self.home(), &path),
            path,
        }
    }

    /// `enabledPlugins` in the user's Claude Code settings.
    fn claude_plugin_switch(&self, plugin: &Plugin, on: bool) -> Result<Edited, PluginTurnError> {
        let file = self.shown_path(join(self.home(), USER_SETTINGS));
        let mut edited = Edited::open(file, Format::Json, None)?;
        edited.set(&key_path(&plugin.key), Some(Value::from(on)))?;
        Ok(edited)
    }

    /// `enabledPlugins` in a Project's Claude Code settings: the Just-me file,
    /// or the shared one (then the Just-me files' own values are dropped too).
    fn claude_plugin_project_switch(
        &self,
        plugin: &Plugin,
        project: &Path,
        on: bool,
        sharing: Sharing,
    ) -> Result<Vec<Edited>, PluginTurnError> {
        let home = crate::inventory::folder::canonical(self.home())
            .unwrap_or_else(|_| self.home().to_path_buf());
        let path = key_path(&plugin.key);
        let open_local =
            |file| Edited::open(self.shown_path(file), Format::Json, Some(Sharing::JustMe));
        let mut local = open_local(claude_local_settings(self.home(), project, self.platform()))?;
        match sharing {
            Sharing::JustMe => {
                let layers = Layers::read(
                    &claude_code::Where {
                        home: &home,
                        system: &self.environment.claude_code_system,
                        project: Some(project),
                        platform: self.platform(),
                    },
                    &mut Vec::new(),
                );
                let same_below = layers.below_just_me(&plugin.key) == Some(on);
                local.set(&path, (!same_below).then(|| Value::from(on)))?;
                let exclude = self.plugin_keep_out_of_git(&local)?;
                Ok(exclude.into_iter().chain([local]).collect())
            }
            Sharing::SharedViaGit => {
                let shared_file = self.shown_path(claude_shared_settings(project));
                let mut edited = vec![Edited::open(
                    shared_file,
                    Format::Json,
                    Some(Sharing::SharedViaGit),
                )?];
                edited[0].set(&path, Some(Value::from(on)))?;
                let mut just_me = vec![local];
                if let Some(older) =
                    claude_code::older_local_settings(self.home(), project, self.platform())
                {
                    just_me.push(open_local(older)?);
                }
                for mut file in just_me {
                    if file.doc.get(&path).is_some() {
                        file.set(&path, None)?;
                        edited.push(file);
                    }
                }
                edited.retain(|e| !e.edits.is_empty());
                Ok(edited)
            }
        }
    }

    /// Before a Just-me write to the Project's `settings.local.json`
    /// (`local`): the quiet `info/exclude` edit that keeps it out of git, or
    /// a refusal when git tracks it. See [`crate::git_ignore`].
    fn plugin_keep_out_of_git(&self, local: &Edited) -> Result<Option<Edited>, PluginTurnError> {
        if local.edits.is_empty() {
            return Ok(None);
        }
        let keep_out = self
            .just_me_in_git(&local.file.path)
            .map_err(|(file, reason)| unreadable(&file)(reason))?;
        match keep_out {
            KeepOut::Nothing => Ok(None),
            KeepOut::SharedThroughGit => Err(PluginTurnError::SharedThroughGit {
                file: local.file.shown.clone(),
            }),
            KeepOut::Exclude {
                file,
                before,
                doc,
                edit,
            } => Ok(Some(Edited {
                file,
                before,
                doc: *doc,
                edits: vec![edit],
                sharing: None,
                quiet: true,
            })),
        }
    }
}

/// `plan`, unless it would leave every file as it was (see
/// [`Plan::changes_nothing`]).
fn changes_something(
    plan: Plan,
    plugin: &str,
    harness: Harness,
    on: bool,
) -> Result<Plan, PluginTurnError> {
    if plan.changes_nothing() {
        return Err(PluginTurnError::NothingToChange {
            plugin: plugin.to_owned(),
            harness,
            on,
        });
    }
    Ok(plan)
}

fn key_path(key: &str) -> Vec<String> {
    vec![ENABLED_PLUGINS.to_owned(), key.to_owned()]
}

fn plan(
    summary: String,
    harness: Harness,
    change: Change,
    project: Option<ShownPath>,
    mut edited: Vec<Edited>,
) -> Plan {
    // A file the change leaves as it is isn't written.
    edited.retain(|edited| !edited.edits.is_empty());
    let steps = edited
        .iter()
        .filter(|edited| !edited.quiet)
        .map(|edited| Step {
            harness: Some(harness),
            change: change.clone(),
            file: edited.file.clone(),
            sharing: edited.sharing,
            project: project.clone(),
            kind: ItemKind::Plugin,
        })
        .collect();
    let files = edited
        .into_iter()
        .map(|edited| FileWrite {
            format: edited.doc.format(),
            after: Some(edited.doc.text()),
            before: edited.before,
            edits: edited.edits,
            file: edited.file,
        })
        .collect();
    Plan {
        summary,
        steps,
        files,
        ..Plan::default()
    }
}
