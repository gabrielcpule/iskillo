//! Codex's Plugins.

use super::Found;
use crate::Harness;
use crate::detect::{description, join};
use crate::inventory::Problem;
use std::path::Path;

/// Whether Codex is on the machine: its settings folder exists.
pub(crate) fn on_machine(home: &Path) -> bool {
    join(home, description(Harness::Codex).folder).is_dir()
}

pub(crate) fn plugins(
    _home: &Path,
    _project: Option<&Path>,
    _problems: &mut Vec<Problem>,
) -> Vec<Found> {
    Vec::new()
}

/// The switch for `plugin`, everywhere or in `project`.
pub(crate) fn switch(
    _iskillo: &crate::Iskillo,
    plugin: &super::Plugin,
    _on: bool,
    _project: Option<&Path>,
) -> Result<super::turn::Edited, super::PluginTurnError> {
    Err(super::PluginTurnError::NotFound(plugin.key.clone()))
}
