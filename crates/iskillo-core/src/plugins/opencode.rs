//! OpenCode's Plugins.

use super::Found;
use crate::detect::join;
use crate::inventory::Problem;
use std::path::Path;

/// Whether OpenCode is on the machine: its settings folder exists.
pub(crate) fn on_machine(home: &Path) -> bool {
    join(home, crate::opencode::FOLDER).is_dir()
}

pub(crate) fn plugins(
    _home: &Path,
    _project: Option<&Path>,
    _problems: &mut Vec<Problem>,
) -> Vec<Found> {
    Vec::new()
}
