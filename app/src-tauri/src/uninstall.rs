//! Uninstall with impact preview: the app's side of `Iskillo::plan_uninstall`
//! and `Iskillo::uninstall`. The preview the dialog shows is the plan that's
//! applied: `uninstall` plans again and refuses if anything changed since.
//! The plan stays in the app ([`ShownPlans`]); the webview gets it without
//! any file's text and sends back only its number (#79).

use crate::shown::{Kept, Shown, ShownPlans};
use iskillo_core::{
    ActivityEntry, Installer, Iskillo, ShownPath, UninstallError, UninstallPlan, WriteError,
};
use serde::Serialize;

/// Why an uninstall wasn't planned or made, as kinds the UI words itself.
/// Nothing was changed in any case.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(tag = "kind", rename_all = "kebab-case")]
pub enum UninstallFailure {
    /// There's no such Skill (any more).
    NotFound,
    /// Another installer put it there: uninstall it with that installer.
    InstalledBy { item: String, installer: Installer },
    /// It comes with a Plugin: uninstall the Plugin instead.
    ComesWithPlugin { item: String, plugin: String },
    /// It isn't in the Library (a plain folder, or a Project's own Skill).
    NotInLibrary { item: String, folder: ShownPath },
    /// Its place in the Library is a link, not its folder.
    NotAFolder { item: String },
    /// Its folder holds other Skills, which would go too.
    NestedSkills { item: String, nested: Vec<String> },
    /// A file or the folder changed outside iskillo after the preview: look
    /// again and retry.
    ChangedOutside { file: String },
    /// The app no longer has the preview that was shown: look again.
    ChangedSinceShown,
    /// Anything else, in the core's words.
    Other { message: String },
}

impl From<UninstallError> for UninstallFailure {
    fn from(error: UninstallError) -> UninstallFailure {
        match error {
            UninstallError::NotFound(_) => UninstallFailure::NotFound,
            UninstallError::InstalledBy { item, installer } => {
                UninstallFailure::InstalledBy { item, installer }
            }
            UninstallError::ComesWithPlugin { item, plugin } => {
                UninstallFailure::ComesWithPlugin { item, plugin }
            }
            UninstallError::NotInLibrary { item, folder } => {
                UninstallFailure::NotInLibrary { item, folder }
            }
            UninstallError::NotAFolder { item, .. } => UninstallFailure::NotAFolder { item },
            UninstallError::NestedSkills { item, nested } => {
                UninstallFailure::NestedSkills { item, nested }
            }
            UninstallError::ChangedSincePlanned { file }
            | UninstallError::Write(WriteError::ChangedSincePlanned { file })
            | UninstallError::Write(WriteError::ChangedSince { file }) => {
                UninstallFailure::ChangedOutside { file }
            }
            other => UninstallFailure::other(other),
        }
    }
}

impl UninstallFailure {
    pub(crate) fn other(error: impl ToString) -> UninstallFailure {
        UninstallFailure::Other {
            message: error.to_string(),
        }
    }
}

/// The preview of uninstalling the Skill `item_id`, kept in `shown` under
/// the number it's sent with. Reads only.
pub fn plan_uninstall(
    iskillo: &Iskillo,
    shown: &ShownPlans,
    item_id: &str,
) -> Result<Shown<UninstallPlan>, UninstallFailure> {
    let plan = iskillo.plan_uninstall(item_id)?;
    let number = shown.keep(Kept::Uninstall(Box::new(plan.clone())));
    Ok(Shown {
        shown: number,
        plan,
    })
}

/// Uninstalls exactly what the preview shown as `number` says: the core
/// plans again and uninstalls only if that's the same change. Returns the
/// Activity entry, for the toast's Undo.
pub fn uninstall(
    iskillo: &Iskillo,
    shown: &ShownPlans,
    number: u64,
) -> Result<ActivityEntry, UninstallFailure> {
    let Some(Kept::Uninstall(plan)) = shown.get(number) else {
        return Err(UninstallFailure::ChangedSinceShown);
    };
    let entry = iskillo.uninstall(&plan)?;
    shown.forget(number);
    Ok(entry)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_skill_orchestra_installed_reaches_the_ui_naming_orchestra() {
        let failure = UninstallFailure::from(UninstallError::InstalledBy {
            item: "chart-maker".to_owned(),
            installer: Installer::Orchestra,
        });

        let json = serde_json::to_value(&failure).unwrap();

        assert_eq!(json["kind"], "installed-by");
        assert_eq!(json["installer"], "orchestra");
    }

    #[test]
    fn a_folder_holding_other_skills_reaches_the_ui_naming_them() {
        let failure = UninstallFailure::from(UninstallError::NestedSkills {
            item: "toolbox".to_owned(),
            nested: vec!["lint".to_owned()],
        });

        let json = serde_json::to_value(&failure).unwrap();

        assert_eq!(json["kind"], "nested-skills");
        assert_eq!(json["nested"], serde_json::json!(["lint"]));
    }
}
