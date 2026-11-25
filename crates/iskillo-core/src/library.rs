//! The Library (ADR 0001): `~/.agents/skills`, owned by `npx skills`, and its
//! lock file, which records where each Skill in it came from.
//!
//! The lock is read exactly as `npx skills` wrote it. Fields iskillo doesn't
//! understand are kept, in order, so a later write can put them back.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::path::{Path, PathBuf};

/// The Library folder, relative to the home.
pub(crate) const FOLDER: &str = ".agents/skills";

/// The oldest lock version iskillo (like `npx skills`) understands. An older
/// lock is treated as empty.
const LOCK_VERSION: u64 = 3;

/// Where `npx skills` keeps its global lock file:
/// `$XDG_STATE_HOME/skills/.skill-lock.json` when that is set, otherwise
/// `~/.agents/.skill-lock.json`.
pub(crate) fn lock_path(home: &Path, xdg_state_home: Option<&Path>) -> PathBuf {
    match xdg_state_home {
        Some(state) => state.join("skills").join(".skill-lock.json"),
        None => home.join(".agents").join(".skill-lock.json"),
    }
}

/// The global `npx skills` lock file (version 3).
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
pub(crate) struct SkillLock {
    pub(crate) version: u64,
    /// Each Skill in the Library by its folder name, as written.
    #[serde(default)]
    pub(crate) skills: Map<String, Value>,
    /// Every other top-level field (`dismissed`, `lastSelectedAgents`, …).
    #[serde(flatten)]
    pub(crate) other: Map<String, Value>,
}

/// One Skill's record in the lock.
#[derive(Debug, Clone, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "camelCase")]
pub(crate) struct LockEntry {
    /// Usually `owner/repo` for GitHub.
    pub(crate) source: String,
    #[serde(default)]
    pub(crate) source_type: Option<String>,
    #[serde(default)]
    pub(crate) source_url: Option<String>,
    /// Every other field (`skillPath`, `skillFolderHash`, dates, …).
    #[serde(flatten)]
    pub(crate) other: Map<String, Value>,
}

impl SkillLock {
    /// Parses a lock file's text. A lock older than version 3 reads as empty,
    /// as it does for `npx skills`.
    pub(crate) fn parse(text: &str) -> Result<SkillLock, serde_json::Error> {
        let lock: SkillLock = serde_json::from_str(text)?;
        if lock.version < LOCK_VERSION {
            return Ok(SkillLock {
                skills: Map::new(),
                ..lock
            });
        }
        Ok(lock)
    }

    /// The record for the Library Skill in folder `name`, if the lock has a
    /// readable one.
    pub(crate) fn entry(&self, name: &str) -> Option<LockEntry> {
        self.skills
            .get(name)
            .and_then(|value| serde_json::from_value(value.clone()).ok())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const WITH_UNKNOWN_FIELDS: &str = r#"{
  "version": 3,
  "skills": {
    "zeta": {
      "source": "acme/zeta",
      "sourceType": "github",
      "skillFolderHash": "abc",
      "pluginName": "zeta-pack",
      "futureField": { "nested": [1, 2] }
    },
    "alpha": { "source": "acme/alpha", "updatedAt": "2026-11-01T13:59:51.174568+00:00" }
  },
  "dismissed": { "findSkillsPrompt": true },
  "somethingNew": 7
}"#;

    #[test]
    fn unknown_fields_survive_a_round_trip_in_their_order() {
        let lock = SkillLock::parse(WITH_UNKNOWN_FIELDS).expect("parses");

        let written = serde_json::to_string_pretty(&lock).expect("writes");

        let before: Value = serde_json::from_str(WITH_UNKNOWN_FIELDS).unwrap();
        let after: Value = serde_json::from_str(&written).unwrap();
        assert_eq!(before, after);
        let keys: Vec<&String> = lock.skills.keys().collect();
        assert_eq!(keys, ["zeta", "alpha"]);
    }

    #[test]
    fn an_entry_keeps_the_fields_it_does_not_name() {
        let lock = SkillLock::parse(WITH_UNKNOWN_FIELDS).expect("parses");

        let zeta = lock.entry("zeta").expect("an entry");

        assert_eq!(zeta.source, "acme/zeta");
        assert_eq!(zeta.source_type.as_deref(), Some("github"));
        assert_eq!(zeta.other["pluginName"], "zeta-pack");
        assert_eq!(zeta.other["futureField"]["nested"][1], 2);
    }

    #[test]
    fn a_lock_older_than_version_3_reads_as_empty() {
        let lock = SkillLock::parse(r#"{ "version": 2, "skills": { "x": { "source": "a/b" } } }"#)
            .expect("parses");

        assert!(lock.entry("x").is_none());
    }

    #[test]
    fn the_lock_lives_under_xdg_state_home_when_that_is_set() {
        let home = Path::new("/home/sam");

        assert_eq!(
            lock_path(home, None),
            Path::new("/home/sam/.agents/.skill-lock.json")
        );
        assert_eq!(
            lock_path(home, Some(Path::new("/home/sam/.local/state"))),
            Path::new("/home/sam/.local/state/skills/.skill-lock.json")
        );
    }
}
