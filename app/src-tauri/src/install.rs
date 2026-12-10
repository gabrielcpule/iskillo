//! Install from a Safety Check: the app's side of `Iskillo::plan_install`
//! and `Iskillo::install`, working from a kept check's copy so what gets
//! installed is exactly what was checked (ADR 0005). The plan shown stays in
//! the app ([`ShownPlans`]); the webview gets it without any file's text and
//! sends back only its number (#79).

use crate::checks::Checks;
use crate::shown::{Kept, Shown, ShownPlans};
use iskillo_core::inventory::Listing;
use iskillo_core::{
    ActivityEntry, Harness, InstallChoices, InstallConflict, InstallError, InstallPlan,
    InstallTarget, Iskillo, McpUnsupported, Sharing, WriteError,
};
use serde::Serialize;

/// Why an install wasn't planned or made, as kinds the UI words itself.
/// Nothing was written in any case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum InstallFailure {
    /// The check isn't kept any more (or never was): check the link again.
    UnknownCheck,
    /// A file it changes (or a folder it adds) changed outside iskillo after
    /// it was planned: look again and retry.
    ChangedOutside {
        harness: Option<Harness>,
        file: String,
    },
    /// The app no longer has the plan that was shown (or it was for another
    /// check): look again.
    ChangedSinceShown,
    /// A Skill with that name is already in the Library.
    AlreadyInstalled { name: String, folder: String },
    /// That AI tool already has something with that name in its own folder.
    AlreadyInHarness {
        name: String,
        harness: Harness,
        at: String,
    },
    /// A Plugin by that name is already installed where this one would go.
    PluginAlreadyInstalled { name: String, at: String },
    /// What was checked has several Plugins; pick one.
    ChooseAPlugin { plugins: Vec<String> },
    /// The MCP Server's package doesn't name one exact version.
    McpNotPinned {
        server: String,
        version: Option<String>,
    },
    /// The MCP Server runs in a way iskillo can't write exactly yet.
    McpNotSupported {
        server: String,
        reason: McpUnsupported,
    },
    /// That AI tool can't keep this off everywhere (Claude Code's MCP
    /// Servers): turn it on, or leave the AI tool out.
    NoOffSwitch { harness: Harness },
    /// That AI tool can't load what was checked.
    CantLoad { harness: Harness },
    /// What was checked has no Skill.
    NoSkill,
    /// What was checked has several Skills; pick one.
    ChooseASkill { skills: Vec<String> },
    /// Its folder holds other Skills, which Codex would load by themselves.
    NestedSkills { skill: String, nested: Vec<String> },
    /// The checked files changed since the check: check the link again.
    CopyChanged,
    /// The Project's settings file is the one used everywhere.
    SameFileEverywhere { harness: Harness, file: String },
    /// At least one AI tool has to be picked.
    NothingPicked,
    /// That AI tool can't save a project setting that way.
    SharingNotPossible { harness: Harness, sharing: Sharing },
    /// A Just-me install, but the Project's Just-me file (`file`) is tracked
    /// by git, so it reaches the team. The dialog says so and offers Shared
    /// via git instead.
    SharedThroughGit { file: String },
    /// It would change the state of Skills it doesn't install, which an AI
    /// tool knows by the same name. `targets` are the AI tools, so the dialog
    /// can still offer to leave one out.
    WouldChangeOthers {
        skill: String,
        conflicts: Vec<InstallConflict>,
        targets: Vec<InstallTarget>,
    },
    /// Claude Code's settings already list a Skill under the new folder's
    /// name a way iskillo never overwrites (`file`); it's left to `/skills`.
    ClaudeCodeListsTheName {
        name: String,
        listing: Listing,
        file: String,
    },
    /// Anything else, in the core's words.
    Other { message: String },
}

impl InstallFailure {
    fn of(error: InstallError, plan: Option<&InstallPlan>) -> InstallFailure {
        let harness_of = |file: &str| plan.and_then(|p| p.plan.harness_of(file));
        match error {
            InstallError::ChangedSincePlanned { file }
            | InstallError::Write(WriteError::ChangedSincePlanned { file }) => {
                InstallFailure::ChangedOutside {
                    harness: harness_of(&file),
                    file,
                }
            }
            InstallError::AlreadyInLibrary { name, folder } => InstallFailure::AlreadyInstalled {
                name,
                folder: folder.shown,
            },
            InstallError::AlreadyInHarness { name, harness, at } => {
                InstallFailure::AlreadyInHarness {
                    name,
                    harness,
                    at: at.shown,
                }
            }
            InstallError::AlreadyInstalled { name, at } => {
                InstallFailure::PluginAlreadyInstalled { name, at: at.shown }
            }
            InstallError::ChooseAPlugin { plugins } => InstallFailure::ChooseAPlugin { plugins },
            InstallError::McpNotPinned { server, version } => {
                InstallFailure::McpNotPinned { server, version }
            }
            InstallError::McpNotSupported { server, reason } => {
                InstallFailure::McpNotSupported { server, reason }
            }
            InstallError::NoOffSwitch { harness } => InstallFailure::NoOffSwitch { harness },
            InstallError::CantLoad { harness } => InstallFailure::CantLoad { harness },
            InstallError::NoSkill => InstallFailure::NoSkill,
            InstallError::ChooseASkill { skills } => InstallFailure::ChooseASkill { skills },
            InstallError::NothingPicked => InstallFailure::NothingPicked,
            InstallError::NestedSkills { skill, nested } => {
                InstallFailure::NestedSkills { skill, nested }
            }
            InstallError::CopyChanged => InstallFailure::CopyChanged,
            InstallError::SameFileEverywhere { harness, file } => {
                InstallFailure::SameFileEverywhere { harness, file }
            }
            InstallError::SharingNotPossible { harness, sharing } => {
                InstallFailure::SharingNotPossible { harness, sharing }
            }
            InstallError::WouldChangeOthers {
                skill,
                conflicts,
                targets,
            } => InstallFailure::WouldChangeOthers {
                skill,
                conflicts,
                targets,
            },
            InstallError::SharedThroughGit { file }
            | InstallError::Write(WriteError::SharedThroughGit { file }) => {
                InstallFailure::SharedThroughGit { file }
            }
            InstallError::ClaudeCodeListsTheName {
                name,
                listing,
                file,
            } => InstallFailure::ClaudeCodeListsTheName {
                name,
                listing,
                file,
            },
            other => InstallFailure::Other {
                message: other.to_string(),
            },
        }
    }

    pub(crate) fn other(error: impl ToString) -> InstallFailure {
        InstallFailure::Other {
            message: error.to_string(),
        }
    }
}

/// Plans installing from the copy of check `id`, and keeps the plan in
/// `shown` under the number it's sent with. Reads only.
pub fn plan_install(
    iskillo: &Iskillo,
    checks: &Checks,
    shown: &ShownPlans,
    id: &str,
    choices: &InstallChoices,
) -> Result<Shown<InstallPlan>, InstallFailure> {
    let copy = checks.copy(id).ok_or(InstallFailure::UnknownCheck)?;
    let plan = iskillo
        .plan_install(&copy, choices)
        .map_err(|e| InstallFailure::of(e, None))?;
    let number = shown.keep(Kept::Install {
        check: id.to_owned(),
        plan: Box::new(plan.clone()),
    });
    Ok(Shown {
        shown: number,
        plan,
    })
}

/// Installs exactly the plan the Install dialog showed as `number`, from the
/// copy of check `id`: the core plans again and installs only if that's the
/// same change. Returns the Activity entry, for the toast's Undo.
pub fn install(
    iskillo: &Iskillo,
    checks: &Checks,
    shown: &ShownPlans,
    id: &str,
    number: u64,
) -> Result<ActivityEntry, InstallFailure> {
    let copy = checks.copy(id).ok_or(InstallFailure::UnknownCheck)?;
    let plan = match shown.get(number) {
        Some(Kept::Install { check, plan }) if check == id => plan,
        _ => return Err(InstallFailure::ChangedSinceShown),
    };
    let entry = iskillo
        .install(&copy, &plan)
        .map_err(|e| InstallFailure::of(e, Some(&plan)))?;
    shown.forget(number);
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_shared_through_git_since_planning_reaches_the_ui_as_shared_through_git() {
        let file = "~/code/team-app/.claude/settings.local.json".to_owned();
        let error = WriteError::SharedThroughGit { file: file.clone() };

        let failure = InstallFailure::of(InstallError::Write(error), None);

        assert_eq!(failure, InstallFailure::SharedThroughGit { file });
    }

    #[test]
    fn plugin_and_mcp_refusals_reach_the_ui_as_their_own_kinds() {
        let words =
            |error: InstallError| serde_json::to_value(InstallFailure::of(error, None)).unwrap();

        assert_eq!(
            words(InstallError::McpNotPinned {
                server: "io.github.acme/forecast".into(),
                version: Some("latest".into()),
            }),
            serde_json::json!({ "kind": "mcp-not-pinned", "server": "io.github.acme/forecast", "version": "latest" })
        );
        assert_eq!(
            words(InstallError::McpNotSupported {
                server: "s".into(),
                reason: McpUnsupported::Arguments,
            }),
            serde_json::json!({ "kind": "mcp-not-supported", "server": "s", "reason": { "kind": "arguments" } })
        );
        assert_eq!(
            words(InstallError::McpNotSupported {
                server: "s".into(),
                reason: McpUnsupported::NotTheCheckedPackage,
            })["reason"],
            serde_json::json!({ "kind": "notTheCheckedPackage" })
        );
        assert_eq!(
            words(InstallError::NoOffSwitch {
                harness: Harness::ClaudeCode
            }),
            serde_json::json!({ "kind": "no-off-switch", "harness": "claude" })
        );
        assert_eq!(
            words(InstallError::CantLoad {
                harness: Harness::Codex
            }),
            serde_json::json!({ "kind": "cant-load", "harness": "codex" })
        );
        assert_eq!(
            words(InstallError::ChooseAPlugin {
                plugins: vec!["a".into(), "b".into()]
            }),
            serde_json::json!({ "kind": "choose-a-plugin", "plugins": ["a", "b"] })
        );
    }
}
