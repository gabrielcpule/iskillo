//! The Library (ADR 0001): `~/.agents/skills`, owned by `npx skills`, and its
//! lock file, which records where each Skill in it came from.
//!
//! The lock is read exactly as `npx skills` wrote it. Fields iskillo doesn't
//! understand are kept, in order, so a later write can put them back.

use crate::ShownPath;
use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::parse::{self, ParseFailure};
use crate::plan::FileWrite;
use crate::writes::read_optional;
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
    pub(crate) fn parse(text: &str) -> Result<SkillLock, ParseFailure> {
        let lock: SkillLock = parse::json(text)?;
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
            .and_then(|value| parse::json_value(value.clone()).ok())
    }
}

/// A write to the lock file, started from the lock as it is on disk right
/// now.
///
/// iskillo is never the lock's only writer (ADR 0001): `npx skills` and
/// people change it too. So every change that touches the lock begins with
/// [`LockWrite::read`], never from a lock read earlier (for the inventory,
/// say), and edits it in place: only the records it sets change, and every
/// other byte (unknown fields, their order, the indentation, escapes, dates
/// in any style, a missing final newline) stays exactly as it was. The
/// resulting [`FileWrite`] carries the text just read as its `before`, so
/// [`Iskillo::apply`](crate::Iskillo::apply) refuses it if the lock changes
/// again before it's written.
///
/// Install (and later Uninstall) plan their lock changes through this.
pub(crate) struct LockWrite {
    file: ShownPath,
    before: Option<String>,
    doc: ConfigDoc,
    edits: Vec<KeyEdit>,
}

impl LockWrite {
    /// Reads the lock at `file` afresh. A lock that doesn't exist yet reads
    /// as empty. Fails when it isn't valid JSON or is older than version 3
    /// (which `npx skills` would read as empty, so writing to it would lose
    /// its records).
    pub(crate) fn read(file: ShownPath) -> Result<LockWrite, String> {
        let before = read_optional(&file.path).map_err(|e| e.to_string())?;
        if let Some(text) = &before {
            let lock: SkillLock = parse::json(text)?;
            if lock.version < LOCK_VERSION {
                return Err(format!(
                    "the lock is version {}, older than {LOCK_VERSION}",
                    lock.version
                ));
            }
        }
        let doc = ConfigDoc::parse(Format::Json, before.as_deref())?;
        Ok(LockWrite {
            file,
            before,
            doc,
            edits: Vec::new(),
        })
    }

    /// Sets the record for the Library Skill in folder `name`, or removes it
    /// when `record` is `None`. A new lock gets `"version": 3` first.
    ///
    /// Only the record itself is kept as an edit to undo. Without its version
    /// (or its `skills`), `npx skills` would read a lock as empty, so undoing
    /// one of several changes must leave both.
    pub(crate) fn set_skill(&mut self, name: &str, record: Option<Value>) -> Result<(), String> {
        if self.doc.get(&["version".to_owned()]).is_none() && record.is_some() {
            let version = Some(Value::from(LOCK_VERSION));
            self.doc.set(&["version".to_owned()], version)?;
        }
        let path = ["skills".to_owned(), name.to_owned()];
        if let Some(edit) = self.doc.set(&path, record)? {
            self.edits.push(KeyEdit {
                created_parents: 0,
                ..edit
            });
        }
        Ok(())
    }

    /// The file write that makes these changes.
    pub(crate) fn into_file_write(self) -> FileWrite {
        FileWrite {
            after: Some(self.doc.text()),
            file: self.file,
            format: Format::Json,
            before: self.before,
            edits: self.edits,
        }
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

    // --- Writing the lock (ADR 0001: iskillo is never its only writer) -----

    /// A lock as `npx skills` writes it (`JSON.stringify(lock, null, 2)`, no
    /// newline at the end), after another tool stamped some dates in Python's
    /// style, with fields iskillo doesn't know at the top and in a record.
    const IN_THE_WILD: &str = r#"{
  "version": 3,
  "skills": {
    "release-notes": {
      "source": "acme-labs/agent-skills",
      "sourceType": "github",
      "sourceUrl": "https://github.com/acme-labs/agent-skills.git",
      "skillPath": "skills/release-notes/SKILL.md",
      "skillFolderHash": "1f0c9a3be2d4c5e6f708192a3b4c5d6e7f809112",
      "pluginName": "acme-pack",
      "installedAt": "2026-05-28T01:40:31.853Z",
      "updatedAt": "2026-11-01T13:59:51.174568+00:00"
    },
    "café-notes": {
      "source": "jordan-example/notes",
      "sourceType": "github",
      "sourceUrl": "https://github.com/jordan-example/notes.git",
      "skillPath": "SKILL.md",
      "skillFolderHash": "2a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b",
      "installedAt": "2026-05-31T19:54:18.446Z",
      "updatedAt": "2026-11-01T13:59:52.066640+00:00",
      "ratio": 1.50,
      "note": "uses é and \/ escapes"
    }
  },
  "dismissed": {
    "findSkillsPrompt": true
  },
  "lastSelectedAgents": [
    "claude-code",
    "codex"
  ]
}"#;

    fn lock_file(text: Option<&str>) -> (tempfile::TempDir, ShownPath) {
        let dir = tempfile::tempdir().expect("a temp folder");
        let path = dir.path().join(".skill-lock.json");
        if let Some(text) = text {
            std::fs::write(&path, text).expect("writes the lock");
        }
        let file = ShownPath {
            shown: "~/.agents/.skill-lock.json".to_owned(),
            path,
        };
        (dir, file)
    }

    fn sql_formatter() -> Value {
        serde_json::json!({
            "source": "acme-labs/agent-skills",
            "sourceType": "github",
            "sourceUrl": "https://github.com/acme-labs/agent-skills.git",
            "skillPath": "skills/sql-formatter/SKILL.md",
            "skillFolderHash": "3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d",
            "installedAt": "2026-11-25T00:00:00.000Z",
            "updatedAt": "2026-11-25T00:00:00.000Z"
        })
    }

    #[test]
    fn adding_a_record_keeps_every_other_byte_of_an_npx_skills_lock() {
        let (_dir, file) = lock_file(Some(IN_THE_WILD));
        let mut write = LockWrite::read(file).expect("reads");

        write
            .set_skill("sql-formatter", Some(sql_formatter()))
            .expect("adds");
        let write = write.into_file_write();

        assert_eq!(write.before.as_deref(), Some(IN_THE_WILD));
        let added = r#",
    "sql-formatter": {
      "source": "acme-labs/agent-skills",
      "sourceType": "github",
      "sourceUrl": "https://github.com/acme-labs/agent-skills.git",
      "skillPath": "skills/sql-formatter/SKILL.md",
      "skillFolderHash": "3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d",
      "installedAt": "2026-11-25T00:00:00.000Z",
      "updatedAt": "2026-11-25T00:00:00.000Z"
    }"#;
        let at = IN_THE_WILD
            .find("\n  },\n  \"dismissed\"")
            .expect("end of skills");
        let expected = format!("{}{added}{}", &IN_THE_WILD[..at], &IN_THE_WILD[at..]);
        assert_eq!(write.after.as_deref(), Some(expected.as_str()));
        assert_eq!(write.format, Format::Json);
        assert_eq!(write.edits.len(), 1);
        assert_eq!(write.edits[0].path, ["skills", "sql-formatter"]);
    }

    #[test]
    fn removing_a_record_keeps_every_other_byte() {
        let (_dir, file) = lock_file(Some(IN_THE_WILD));
        let mut write = LockWrite::read(file).expect("reads");

        write.set_skill("release-notes", None).expect("removes");
        let after = write.into_file_write().after.expect("text");

        let start = IN_THE_WILD.find("\n    \"release-notes\"").unwrap();
        let end = IN_THE_WILD.find("\n    \"café-notes\"").unwrap();
        let expected = format!("{}{}", &IN_THE_WILD[..start], &IN_THE_WILD[end..]);
        assert_eq!(after, expected);
    }

    #[test]
    fn each_write_reads_the_lock_again_and_sees_what_another_tool_wrote() {
        let (_dir, file) = lock_file(Some(IN_THE_WILD));
        let mut first = LockWrite::read(file.clone()).expect("reads");
        first
            .set_skill("sql-formatter", Some(sql_formatter()))
            .expect("adds");
        let first = first.into_file_write();
        // npx skills writes the lock before iskillo does.
        let by_npx = IN_THE_WILD.replace("\"codex\"", "\"opencode\"");
        std::fs::write(&file.path, &by_npx).unwrap();

        let data = tempfile::tempdir().unwrap();
        let refused =
            crate::writes::apply(data.path(), data.path(), "now".to_owned(), &plan_of(first));
        let again = LockWrite::read(file.clone()).expect("reads again");

        assert!(
            matches!(refused, Err(crate::WriteError::ChangedSincePlanned { .. })),
            "{refused:?}"
        );
        assert_eq!(std::fs::read_to_string(&file.path).unwrap(), by_npx);
        assert_eq!(
            again.into_file_write().before.as_deref(),
            Some(by_npx.as_str())
        );
    }

    #[test]
    fn a_write_planned_from_a_fresh_read_applies_and_reads_back() {
        let (_dir, file) = lock_file(Some(IN_THE_WILD));
        let mut write = LockWrite::read(file.clone()).expect("reads");
        write
            .set_skill("sql-formatter", Some(sql_formatter()))
            .expect("adds");
        let write = write.into_file_write();

        let data = tempfile::tempdir().unwrap();
        crate::writes::apply(
            data.path(),
            data.path(),
            "now".to_owned(),
            &plan_of(write.clone()),
        )
        .expect("applies");

        let text = std::fs::read_to_string(&file.path).unwrap();
        assert_eq!(Some(text.as_str()), write.after.as_deref());
        let lock = SkillLock::parse(&text).expect("still a lock");
        assert_eq!(
            lock.entry("sql-formatter").unwrap().source,
            "acme-labs/agent-skills"
        );
        assert_eq!(lock.other["lastSelectedAgents"][1], "codex");
    }

    #[test]
    fn a_new_lock_is_version_3() {
        let (_dir, file) = lock_file(None);
        let mut write = LockWrite::read(file).expect("reads nothing");

        write
            .set_skill("sql-formatter", Some(sql_formatter()))
            .expect("adds");
        let write = write.into_file_write();

        assert_eq!(write.before, None);
        let lock = SkillLock::parse(write.after.as_deref().unwrap()).expect("a lock");
        assert_eq!(lock.version, 3);
        assert!(lock.entry("sql-formatter").is_some());
    }

    #[test]
    fn a_lock_older_than_version_3_is_not_written() {
        let (_dir, file) = lock_file(Some(r#"{ "version": 2, "skills": {} }"#));

        assert!(LockWrite::read(file).is_err());
    }

    fn plan_of(write: FileWrite) -> crate::Plan {
        crate::Plan {
            summary: "Add sql-formatter to the lock.".to_owned(),
            steps: Vec::new(),
            files: vec![write],
            ..crate::Plan::default()
        }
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
