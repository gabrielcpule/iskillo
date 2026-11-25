//! iskillo's own settings, kept as `settings.json` in its data folder
//! (ADR 0004: an extra, never anything a Harness needs to run). Reading them
//! never fails: a missing file means the defaults, and a file that can't be
//! read means the defaults plus a problem to show.

use crate::{EXPLAIN_HARNESSES, Harness, Iskillo};
use serde::{Deserialize, Serialize};
use std::io::Write;
use std::path::PathBuf;

/// The settings file's name inside iskillo's data folder.
pub const SETTINGS_FILE: &str = "settings.json";

/// What the user chose on the Settings page.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct Settings {
    /// The AI tool that runs Explain this. `None` means the first found of
    /// [`EXPLAIN_HARNESSES`] (Claude Code, then Codex).
    pub explain_harness: Option<Harness>,
    /// Whether iskillo asks GitHub Releases for a newer version when it
    /// opens. Only version information is fetched.
    pub check_for_updates: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Settings {
            explain_harness: None,
            check_for_updates: true,
        }
    }
}

/// The settings in force, and why the saved ones couldn't all be used.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct LoadedSettings {
    pub settings: Settings,
    /// Why the settings file was set aside (the defaults apply instead).
    pub problem: Option<SettingsProblem>,
}

/// Why the settings file couldn't be used as it is.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SettingsProblem {
    /// The settings file.
    pub file: PathBuf,
    /// What was wrong, for secondary text.
    pub reason: String,
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum SettingsError {
    /// That AI tool can't run Explain this (OpenCode can't run without tools).
    #[error("{harness} can't run without tools, so Explain this doesn't use it")]
    NotOffered { harness: Harness },
    #[error("couldn't save settings to {file}: {reason}")]
    Write { file: PathBuf, reason: String },
}

impl Iskillo {
    /// iskillo's own data folder (see [`Environment::data_folder`](crate::Environment::data_folder)).
    pub fn data_folder(&self) -> &std::path::Path {
        &self.environment.data_folder
    }

    /// The saved settings, or the defaults where there are none. A file that
    /// can't be read, or holds a choice that can't be used, falls back to the
    /// defaults and says why in `problem`. Reads only; creates nothing.
    pub fn settings(&self) -> LoadedSettings {
        let file = self.settings_file();
        let problem = |reason: String| {
            Some(SettingsProblem {
                file: file.clone(),
                reason,
            })
        };
        let text = match std::fs::read_to_string(&file) {
            Ok(text) => text,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                return LoadedSettings {
                    settings: Settings::default(),
                    problem: None,
                };
            }
            Err(e) => {
                return LoadedSettings {
                    settings: Settings::default(),
                    problem: problem(e.to_string()),
                };
            }
        };
        match serde_json::from_str::<Settings>(&text) {
            Ok(settings) => match settings.explain_harness {
                Some(harness) if !EXPLAIN_HARNESSES.contains(&harness) => LoadedSettings {
                    settings: Settings {
                        explain_harness: None,
                        ..settings
                    },
                    problem: problem(SettingsError::NotOffered { harness }.to_string()),
                },
                _ => LoadedSettings {
                    settings,
                    problem: None,
                },
            },
            Err(e) => LoadedSettings {
                settings: Settings::default(),
                problem: problem(e.to_string()),
            },
        }
    }

    /// Saves `settings` to iskillo's data folder, creating it if needed. The
    /// file is replaced whole, so a crash never leaves half of it. Refuses an
    /// Explain this choice that can't be used.
    pub fn save_settings(&self, settings: &Settings) -> Result<(), SettingsError> {
        if let Some(harness) = settings.explain_harness
            && !EXPLAIN_HARNESSES.contains(&harness)
        {
            return Err(SettingsError::NotOffered { harness });
        }
        let file = self.settings_file();
        let failed = |e: std::io::Error| SettingsError::Write {
            file: file.clone(),
            reason: e.to_string(),
        };
        let folder = &self.environment.data_folder;
        std::fs::create_dir_all(folder).map_err(failed)?;
        let mut text = serde_json::to_string_pretty(settings).expect("settings serialize");
        text.push('\n');
        let mut temp = tempfile::NamedTempFile::new_in(folder).map_err(failed)?;
        temp.write_all(text.as_bytes()).map_err(failed)?;
        temp.persist(&file).map_err(|e| failed(e.error))?;
        Ok(())
    }

    fn settings_file(&self) -> PathBuf {
        self.environment.data_folder.join(SETTINGS_FILE)
    }
}
