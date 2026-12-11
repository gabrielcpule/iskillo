//! Turning an MCP Server on or off with each Harness's own off switch
//! (ADR 0002): a definition is never removed, only its switch written.
//!
//! - Codex: `enabled = false` in the server's `[mcp_servers.<name>]` table of
//!   `~/.codex/config.toml` (Everywhere) or, in a trusted Project, of the
//!   Project's `.codex/config.toml` (Shared via git; Codex has no Just-me
//!   Project setting). Turning on removes the key again (on is the default),
//!   or in a Project writes `enabled = true` when the user's table says off.
//! - OpenCode: `"disabled": true` in the server's own entry (`"enabled":
//!   false` in the older shape), in the file that defines it: the global
//!   settings Everywhere, the Project's file for its own servers (Shared via
//!   git). Turning on removes `disabled` (or writes `"enabled": true`).
//! - Claude Code, in a Project only: the server's name in that Project's
//!   `disabledMcpServers` in `~/.claude.json` (Just me), and for a server
//!   from `.mcp.json`, in `disabledMcpjsonServers` of the Project's
//!   `.claude/settings.local.json` (Just me, the default) or
//!   `.claude/settings.json` (Shared via git). Turning on takes the name
//!   out again, and drops a list it leaves empty, as Claude Code does.
//!
//! Every change takes effect when the Harness next starts or reloads its
//! settings; the UI says so per Harness.

use super::claude_code::{self, DISABLED, DISABLED_MCPJSON, PROJECT_MCP_FILE};
use super::opencode::{self as oc, Shape};
use super::{ManagedBy, McpEntry, McpNotPossible, McpProjectSwitch, McpServer};
use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::{join, shown_from_home};
use crate::git_ignore::KeepOut;
use crate::inventory::project::{claude_local_settings, claude_shared_settings};
use crate::inventory::{Scope, State};
use crate::plan::{Change, FileWrite, Plan, Sharing, Step};
use crate::writes::read_optional;
use crate::{Harness, Inventory, Iskillo, ShownPath};
use serde_json::Value;
use std::path::{Path, PathBuf};

/// Why turning an MCP Server on or off couldn't be planned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum McpTurnError {
    #[error("there's no MCP server {0}")]
    NotFound(String),
    #[error("{harness} doesn't have the MCP server {server}")]
    NotSeenBy { server: String, harness: Harness },
    #[error("{server} is managed elsewhere ({}), so it can't be turned on or off here", managed_words(.by))]
    ManagedElsewhere { server: String, by: ManagedBy },
    #[error("{server} is already {} in {harness}", if *.on { "on" } else { "off" })]
    AlreadyThere {
        server: String,
        harness: Harness,
        on: bool,
    },
    #[error("{harness} can't turn {server} on or off here: {}", reason_words(*.reason))]
    NotPossible {
        server: String,
        harness: Harness,
        reason: McpNotPossible,
    },
    #[error("{harness} can't save a project setting for {server} {}", sharing_words(*.sharing))]
    SharingNotPossible {
        server: String,
        harness: Harness,
        sharing: Sharing,
    },
    #[error(
        "{server} is turned off in the project's shared settings; turn it on shared via git instead"
    )]
    OffInSharedSettings { server: String },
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
        "turning {server} {} in {harness} would change no file iskillo writes, so nothing was written",
        if *.on { "on" } else { "off" }
    )]
    NothingToChange {
        server: String,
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
}

fn managed_words(by: &ManagedBy) -> String {
    match by {
        ManagedBy::Plugin { plugin } => format!("it comes with the plugin {plugin}"),
        ManagedBy::ClaudeAiAccount => "it's a connector of your claude.ai account".to_owned(),
        ManagedBy::Organization => "your organization provides it".to_owned(),
    }
}

fn reason_words(reason: McpNotPossible) -> &'static str {
    match reason {
        McpNotPossible::ClaudeCodeTurnsOffPerProject => {
            "Claude Code turns MCP servers off one project at a time"
        }
        McpNotPossible::ClaudeCodeOffInYourSettings => {
            "it's turned off for every project in your Claude Code settings"
        }
        McpNotPossible::OpenCodeWouldCopyTheServer => {
            "OpenCode would need the whole server, keys included, copied into the project's shared file"
        }
        McpNotPossible::CodexProjectNotTrusted => {
            "Codex ignores this project's settings until you trust the project"
        }
    }
}

fn sharing_words(sharing: Sharing) -> &'static str {
    match sharing {
        Sharing::JustMe => "just for you",
        Sharing::SharedViaGit => "shared via git",
    }
}

/// The edits to one settings file, worked out but not written.
struct Edited {
    file: ShownPath,
    before: Option<String>,
    doc: ConfigDoc,
    edits: Vec<KeyEdit>,
    sharing: Option<Sharing>,
    /// A supporting write the plan's steps don't show (git's exclude list).
    quiet: bool,
}

impl Edited {
    fn open(
        file: ShownPath,
        format: Format,
        sharing: Option<Sharing>,
    ) -> Result<Edited, McpTurnError> {
        let unreadable = unreadable(&file);
        let before = read_optional(&file.path).map_err(|e| unreadable(e.to_string()))?;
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

    /// Sets (or with `None` removes) the key at `path`.
    fn set(&mut self, path: &[String], value: Option<Value>) -> Result<(), McpTurnError> {
        let edit = self.doc.set(path, value).map_err(unreadable(&self.file))?;
        self.edits.extend(edit);
        Ok(())
    }

    /// Adds `name` to the list at `path` unless it's there.
    fn add_name(&mut self, path: &[String], name: &str) -> Result<(), McpTurnError> {
        if self
            .doc
            .elements(path)
            .iter()
            .any(|e| e.as_str() == Some(name))
        {
            return Ok(());
        }
        let edit = self
            .doc
            .push_element(path, Value::from(name))
            .map_err(unreadable(&self.file))?;
        self.edits.push(edit);
        Ok(())
    }

    /// Takes `name` out of the list at `path`, and the list too when that
    /// leaves it empty.
    fn remove_name(&mut self, path: &[String], name: &str) -> Result<(), McpTurnError> {
        let at: Vec<usize> = self
            .doc
            .elements(path)
            .iter()
            .enumerate()
            .filter(|(_, e)| e.as_str() == Some(name))
            .map(|(at, _)| at)
            .collect();
        if at.is_empty() {
            return Ok(());
        }
        for index in at.into_iter().rev() {
            let edit = self
                .doc
                .remove_element(path, index)
                .map_err(unreadable(&self.file))?;
            self.edits.push(edit);
        }
        if self.doc.elements(path).is_empty() {
            self.set(path, None)?;
        }
        Ok(())
    }
}

impl Iskillo {
    /// Plans turning the MCP Server `server` (its inventory id or its name)
    /// on or off for `harness` in `scope`, with that Harness's own off
    /// switch. In a Project it saves the way that Harness saves by default
    /// there: Just me where it can. Reads only; apply the plan with
    /// [`Iskillo::apply`].
    pub fn plan_mcp_turn(
        &self,
        server: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
    ) -> Result<Plan, McpTurnError> {
        self.plan_mcp(server, harness, scope, on, None)
            .and_then(|plan| self.mcp_inside_projects(plan))
    }

    /// Like [`Iskillo::plan_mcp_turn`] in a Project, saving as `sharing`.
    /// Refused when the Harness can't save that way there. Everywhere,
    /// `sharing` doesn't apply and is ignored.
    pub fn plan_mcp_turn_as(
        &self,
        server: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
        sharing: Sharing,
    ) -> Result<Plan, McpTurnError> {
        self.plan_mcp(server, harness, scope, on, Some(sharing))
            .and_then(|plan| self.mcp_inside_projects(plan))
    }

    /// `plan`, unless one of its files is a Project's file that leads
    /// outside the Project (see [`crate::read::Fence`]).
    fn mcp_inside_projects(&self, plan: Plan) -> Result<Plan, McpTurnError> {
        match crate::writes::outside_project(self.home(), &plan) {
            Some((file, reason)) => Err(McpTurnError::SettingsUnreadable { file, reason }),
            None => Ok(plan),
        }
    }

    fn plan_mcp(
        &self,
        server: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
        chosen: Option<Sharing>,
    ) -> Result<Plan, McpTurnError> {
        let inventory = self.inventory(scope.clone());
        let (found, entry) = find(&inventory, server, harness)?;
        let name = found.name.clone();
        if let Some(by) = &entry.managed_by {
            return Err(McpTurnError::ManagedElsewhere {
                server: name,
                by: by.clone(),
            });
        }
        if let Some(reason) = entry.not_possible {
            return Err(McpTurnError::NotPossible {
                server: name,
                harness,
                reason,
            });
        }
        if (entry.state == State::On) == on {
            return Err(McpTurnError::AlreadyThere {
                server: name,
                harness,
                on,
            });
        }
        let defined_in = entry
            .defined_in
            .clone()
            .ok_or_else(|| McpTurnError::NotFound(name.clone()))?;
        let change = if on {
            Change::TurnOn { item: name.clone() }
        } else {
            Change::TurnOff { item: name.clone() }
        };
        let turn = if on { "on" } else { "off" };

        let Scope::Project(folder) = &scope else {
            let edited = match harness {
                Harness::Codex => self.codex_edit(defined_in, &name, on, None, None)?,
                Harness::OpenCode => opencode_edit(defined_in, &name, on, None)?,
                // Refused above: Claude Code has no switch everywhere.
                Harness::ClaudeCode => {
                    return Err(McpTurnError::NotPossible {
                        server: name,
                        harness,
                        reason: McpNotPossible::ClaudeCodeTurnsOffPerProject,
                    });
                }
            };
            let plan = plan(
                format!("Turn {turn} the MCP server {name} in {harness} everywhere."),
                harness,
                change,
                None,
                vec![edited],
            );
            return changes_something(plan, &name, harness, on);
        };

        let project = dunce::canonicalize(folder).unwrap_or_else(|_| folder.clone());
        let sharing = match entry.project.as_ref().map(|s| &s.switch) {
            Some(McpProjectSwitch::Saves {
                sharing: default,
                choices,
            }) => {
                let sharing = chosen.unwrap_or(*default);
                if !choices.contains(&sharing) {
                    return Err(McpTurnError::SharingNotPossible {
                        server: name,
                        harness,
                        sharing,
                    });
                }
                sharing
            }
            Some(McpProjectSwitch::NotPossible { reason }) => {
                return Err(McpTurnError::NotPossible {
                    server: name,
                    harness,
                    reason: *reason,
                });
            }
            None => return Err(McpTurnError::NotFound(name)),
        };
        let edited = match harness {
            Harness::ClaudeCode => {
                if defined_in.path == join(&project, PROJECT_MCP_FILE) {
                    self.claude_mcpjson_edits(&project, &name, on, sharing)?
                } else {
                    vec![self.claude_disabled_edit(&project, &name, on)?]
                }
            }
            Harness::Codex => {
                let everywhere = entry.project.as_ref().map(|s| s.everywhere);
                let file = self.mcp_shown(crate::detect::in_folder(
                    &project,
                    super::codex::PROJECT_CONFIG,
                ));
                // The user's own server switched here, or the Project's own.
                let user_server = defined_in.path != file.path;
                vec![self.codex_edit(
                    file,
                    &name,
                    on,
                    Some(Sharing::SharedViaGit),
                    user_server.then_some(everywhere).flatten(),
                )?]
            }
            Harness::OpenCode => vec![opencode_edit(
                defined_in,
                &name,
                on,
                Some(Sharing::SharedViaGit),
            )?],
        };
        let how = sharing_words(sharing);
        let project_shown = self.mcp_shown(project.clone());
        let mut plan = changes_something(
            plan(
                format!(
                    "Turn {turn} the MCP server {name} in {harness} in {}, {how}.",
                    project
                        .file_name()
                        .map(|n| n.to_string_lossy().into_owned())
                        .unwrap_or_else(|| project.display().to_string())
                ),
                harness,
                change,
                Some(project_shown),
                edited,
            ),
            &name,
            harness,
            on,
        )?;
        if chosen.is_none()
            && let Some(file) = plan.first_shared_file()
        {
            return Err(McpTurnError::SharedNotChosen {
                harness,
                file: file.shown.clone(),
            });
        }
        if harness == Harness::ClaudeCode {
            self.note_repository(&mut plan, &project);
        }
        Ok(plan)
    }

    /// Before a Just-me write to the Project's `settings.local.json`
    /// (`local`): the quiet `info/exclude` edit that keeps it out of git, or
    /// a refusal when git tracks it. See [`crate::git_ignore`].
    fn mcp_keep_out_of_git(
        &self,
        local: &Edited,
        sharing: Sharing,
    ) -> Result<Option<Edited>, McpTurnError> {
        if sharing != Sharing::JustMe || local.edits.is_empty() {
            return Ok(None);
        }
        let keep_out = self
            .just_me_in_git(&local.file.path)
            .map_err(|(file, reason)| unreadable(&file)(reason))?;
        match keep_out {
            KeepOut::Nothing => Ok(None),
            KeepOut::SharedThroughGit => Err(McpTurnError::SharedThroughGit {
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

    fn mcp_shown(&self, path: PathBuf) -> ShownPath {
        ShownPath {
            shown: shown_from_home(self.home(), &path),
            path,
        }
    }

    /// `enabled` in a server's `[mcp_servers.<name>]` table. With
    /// `everywhere` (a user server switched in a Project's file), the key is
    /// written only when it differs from what the user's table gives, and
    /// removed otherwise.
    fn codex_edit(
        &self,
        file: ShownPath,
        name: &str,
        on: bool,
        sharing: Option<Sharing>,
        everywhere: Option<State>,
    ) -> Result<Edited, McpTurnError> {
        let mut edited = Edited::open(file, Format::Toml, sharing)?;
        let key = vec![
            super::codex::SERVERS.to_owned(),
            name.to_owned(),
            super::codex::ENABLED.to_owned(),
        ];
        let wanted = if on { State::On } else { State::Off };
        let value = match everywhere {
            Some(below) if below == wanted => None,
            Some(_) => Some(Value::from(on)),
            None if on => None,
            None => Some(Value::from(false)),
        };
        let removing = value.is_none();
        edited.set(&key, value)?;
        // A table left with nothing in it (a Project's switch for a user
        // server) goes too, so the file reads as it did before.
        let table = &key[..2];
        if removing && edited.doc.get(table) == Some(Value::Object(Default::default())) {
            edited.set(table, None)?;
        }
        Ok(edited)
    }

    /// The server's name in `projects.<folder>.disabledMcpServers` of
    /// `~/.claude.json`.
    fn claude_disabled_edit(
        &self,
        project: &Path,
        name: &str,
        on: bool,
    ) -> Result<Edited, McpTurnError> {
        let file = self.mcp_shown(join(self.home(), claude_code::STATE_FILE));
        let mut edited = Edited::open(file, Format::Json, Some(Sharing::JustMe))?;
        let path = vec![
            "projects".to_owned(),
            self.claude_project_key(&edited, project),
            DISABLED.to_owned(),
        ];
        if on {
            edited.remove_name(&path, name)?;
        } else {
            edited.add_name(&path, name)?;
        }
        Ok(edited)
    }

    /// The key Claude Code files `project` under in `~/.claude.json`: the
    /// one it already has, or the folder as Claude Code writes it.
    fn claude_project_key(&self, edited: &Edited, project: &Path) -> String {
        let text = edited.doc.text();
        let state: Value = crate::parse::json(&text).unwrap_or(Value::Null);
        if let Some(key) = claude_code::project_key(&state, project) {
            return key.to_owned();
        }
        let key = project.display().to_string();
        // Claude Code keys Windows folders with forward slashes.
        if self.platform() == crate::Platform::Windows {
            key.replace('\\', "/")
        } else {
            key
        }
    }

    /// `disabledMcpjsonServers` for a server from the Project's `.mcp.json`:
    /// turning off adds it in the file for `sharing`; turning on takes it out
    /// of the Just-me file (and the `/mcp` panel's list), and with Shared via
    /// git out of the shared file too.
    fn claude_mcpjson_edits(
        &self,
        project: &Path,
        name: &str,
        on: bool,
        sharing: Sharing,
    ) -> Result<Vec<Edited>, McpTurnError> {
        let key = vec![DISABLED_MCPJSON.to_owned()];
        let local_file =
            self.mcp_shown(claude_local_settings(self.home(), project, self.platform()));
        let shared_file = self.mcp_shown(claude_shared_settings(project));
        let mut local = Edited::open(local_file, Format::Json, Some(Sharing::JustMe))?;
        let mut shared = Edited::open(shared_file, Format::Json, Some(Sharing::SharedViaGit))?;
        if !on {
            match sharing {
                Sharing::JustMe => local.add_name(&key, name)?,
                Sharing::SharedViaGit => shared.add_name(&key, name)?,
            }
            let exclude = self.mcp_keep_out_of_git(&local, sharing)?;
            return Ok(exclude
                .into_iter()
                .chain([shared, local])
                .filter(|e| !e.edits.is_empty())
                .collect());
        }
        local.remove_name(&key, name)?;
        let mut state = self.claude_disabled_edit(project, name, true)?;
        state.sharing = Some(Sharing::JustMe);
        let shared_says_off = shared
            .doc
            .elements(&key)
            .iter()
            .any(|e| e.as_str() == Some(name));
        if shared_says_off {
            if sharing == Sharing::JustMe {
                return Err(McpTurnError::OffInSharedSettings {
                    server: name.to_owned(),
                });
            }
            shared.remove_name(&key, name)?;
        }
        let exclude = self.mcp_keep_out_of_git(&local, sharing)?;
        Ok(exclude
            .into_iter()
            .chain([shared, local, state])
            .filter(|e| !e.edits.is_empty())
            .collect())
    }
}

/// `disabled` (or `enabled`, in the older shape) in the server's own entry,
/// in the file that defines it.
fn opencode_edit(
    file: ShownPath,
    name: &str,
    on: bool,
    sharing: Option<Sharing>,
) -> Result<Edited, McpTurnError> {
    let mut edited = Edited::open(file, Format::Jsonc, sharing)?;
    let unreadable = unreadable(&edited.file);
    let settings = crate::opencode::parse(&edited.doc.text()).map_err(&unreadable)?;
    let (defs, _) = oc::definitions(&settings);
    let shape = defs
        .iter()
        .rev()
        .find(|d| d.name == name)
        .map(|d| d.shape)
        .ok_or_else(|| unreadable(format!("it no longer defines {name}")))?;
    let mut key = shape.path(name);
    match shape {
        Shape::Current => {
            key.push(oc::DISABLED.to_owned());
            edited.set(&key, (!on).then_some(Value::from(true)))?;
        }
        Shape::Older => {
            key.push(oc::ENABLED.to_owned());
            edited.set(&key, Some(Value::from(on)))?;
        }
    }
    Ok(edited)
}

/// The server `server` (its inventory id or its name) and its entry for
/// `harness`.
fn find<'a>(
    inventory: &'a Inventory,
    server: &str,
    harness: Harness,
) -> Result<(&'a McpServer, &'a McpEntry), McpTurnError> {
    let by_name = |s: &&McpServer| s.name == server;
    let found = inventory
        .all_mcp_servers()
        .find(|s| s.id == server)
        // By name, preferring one `harness` can switch, then one it has.
        .or_else(|| {
            inventory.all_mcp_servers().filter(by_name).find(|s| {
                s.entry(harness)
                    .is_some_and(|e| e.managed_by.is_none() && e.not_possible.is_none())
            })
        })
        .or_else(|| {
            inventory
                .all_mcp_servers()
                .filter(by_name)
                .find(|s| s.entry(harness).is_some())
        })
        .or_else(|| inventory.all_mcp_servers().find(by_name))
        .ok_or_else(|| McpTurnError::NotFound(server.to_owned()))?;
    let entry = found
        .entry(harness)
        .ok_or_else(|| McpTurnError::NotSeenBy {
            server: found.name.clone(),
            harness,
        })?;
    Ok((found, entry))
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
            kind: crate::inventory::ItemKind::McpServer,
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

/// `plan`, unless it would leave every file as it was (see
/// [`Plan::changes_nothing`]).
fn changes_something(
    plan: Plan,
    server: &str,
    harness: Harness,
    on: bool,
) -> Result<Plan, McpTurnError> {
    if plan.changes_nothing() {
        return Err(McpTurnError::NothingToChange {
            server: server.to_owned(),
            harness,
            on,
        });
    }
    Ok(plan)
}

fn unreadable(file: &ShownPath) -> impl Fn(String) -> McpTurnError + use<> {
    let shown = file.shown.clone();
    move |reason| {
        if reason == crate::parse::ENV_VALUE {
            McpTurnError::ValueFromEnv {
                file: shown.clone(),
            }
        } else {
            McpTurnError::SettingsUnreadable {
                file: shown.clone(),
                reason,
            }
        }
    }
}
