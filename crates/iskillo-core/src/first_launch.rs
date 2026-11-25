//! First launch (story 8): whether iskillo has been opened before, kept as
//! one small file in iskillo's own data folder, written when the first-launch
//! walkthrough is closed. No AI tool's file is read or written for it.

use crate::Iskillo;
use std::io::Write;
use std::path::PathBuf;

/// The file in iskillo's data folder that says the walkthrough was closed.
pub const WALKTHROUGH_FILE: &str = "walkthrough.json";

impl Iskillo {
    /// Whether this is the first launch: the walkthrough was never closed.
    /// Reads only.
    pub fn first_launch(&self) -> bool {
        !self.walkthrough_file().exists()
    }

    /// Remembers that the first-launch walkthrough was closed (finished,
    /// skipped or dismissed), so it doesn't open again. Creates iskillo's
    /// data folder if needed; touches nothing else.
    pub fn close_walkthrough(&self) -> std::io::Result<()> {
        let folder = &self.environment.data_dir;
        std::fs::create_dir_all(folder)?;
        let now = crate::clock::timestamp(self.environment.clock.now());
        let text = format!("{{\n  \"closedAt\": \"{now}\"\n}}\n");
        let mut temp = tempfile::NamedTempFile::new_in(folder)?;
        temp.write_all(text.as_bytes())?;
        temp.persist(self.walkthrough_file()).map_err(|e| e.error)?;
        Ok(())
    }

    fn walkthrough_file(&self) -> PathBuf {
        self.environment.data_dir.join(WALKTHROUGH_FILE)
    }
}
