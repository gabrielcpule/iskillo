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
