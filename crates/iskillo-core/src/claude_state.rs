//! What iskillo reads in Claude Code's `~/.claude.json`.
//!
//! Claude Code keeps its own state in that file too (history, counters,
//! caches, tips) and rewrites it about once a minute while a session is open,
//! even when nothing iskillo shows changed (#98). Every reader in the
//! inventory goes through [`read`], which hands back only the part iskillo
//! reads ([`slice`]):
//!
//! - `mcpServers`: the user's MCP Servers ([`crate::mcp`]'s Claude Code
//!   adapter);
//! - `claudeAiMcpEverConnected`: claude.ai connectors (the same);
//! - `projects`: the folders Claude Code knows as Projects
//!   ([`crate::projects`]), and in each only `mcpServers` and
//!   `disabledMcpServers` (local servers and their off switches) and
//!   `lastStartTime` (when it was last used, for the Projects list's order).
//!
//! So [`digest`] tells a write that changes what iskillo shows from one that
//! doesn't, and the file watcher ([`crate::Iskillo::watched_digest`]) skips
//! the second kind. A reader can't come to depend on a key the digest leaves
//! out: that key isn't there for it. Writers (an MCP switch, an install) read
//! the whole file to edit it, through the safe-write pipeline; that's not
//! reading for the inventory. `tests/claude_state.rs` fails when another
//! module starts naming the file.

use crate::detect::join;
use serde_json::{Map, Value};
use std::hash::{DefaultHasher, Hash, Hasher};
use std::path::Path;

/// Claude Code's state file, from the home folder.
pub(crate) const FILE: &str = ".claude.json";

/// The user's MCP Servers, and a Project's local ones.
pub(crate) const SERVERS: &str = "mcpServers";
/// A Project's off switches for every server but `.mcp.json` ones.
pub(crate) const DISABLED: &str = "disabledMcpServers";
/// claude.ai connectors that were ever connected.
pub(crate) const CONNECTORS: &str = "claudeAiMcpEverConnected";
/// The Projects Claude Code knows, by folder.
pub(crate) const PROJECTS: &str = "projects";
/// When a Project was last started in.
pub(crate) const LAST_START: &str = "lastStartTime";

/// The top-level keys iskillo reads.
const TOP: [&str; 3] = [SERVERS, CONNECTORS, PROJECTS];
/// The keys iskillo reads in each `projects.<folder>`.
const PER_PROJECT: [&str; 3] = [SERVERS, DISABLED, LAST_START];

/// The part of `~/.claude.json` iskillo reads ([`slice`]); `None` when there's
/// no such file. An empty file counts as `{}`. The error says why it couldn't
/// be read or isn't JSON, by line and column only (see [`crate::parse`]).
pub(crate) fn read(home: &Path) -> Result<Option<Value>, String> {
    let text = match crate::read::settings(&join(home, FILE)) {
        Ok(text) => text,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(e) => return Err(e.to_string()),
    };
    if text.trim().is_empty() {
        return Ok(Some(Value::Object(Map::new())));
    }
    crate::parse::json::<Value>(&text)
        .map(|state| Some(slice(state)))
        .map_err(|e| e.to_string())
}

/// Only the keys iskillo reads (see the module docs). Something that isn't an
/// object reads as nothing, so it's left out (a `projects` entry that isn't
/// one stays, as the folder name is read, with nothing in it).
pub(crate) fn slice(state: Value) -> Value {
    let Value::Object(mut state) = state else {
        return Value::Object(Map::new());
    };
    let mut kept = Map::new();
    for key in TOP {
        let Some(value) = state.remove(key) else {
            continue;
        };
        if key != PROJECTS {
            kept.insert(key.to_owned(), value);
            continue;
        }
        let Value::Object(projects) = value else {
            continue;
        };
        let projects = projects
            .into_iter()
            .map(|(folder, project)| {
                let mut own = Map::new();
                if let Value::Object(mut project) = project {
                    for key in PER_PROJECT {
                        if let Some(value) = project.remove(key) {
                            own.insert(key.to_owned(), value);
                        }
                    }
                }
                (folder, Value::Object(own))
            })
            .collect();
        kept.insert(key.to_owned(), Value::Object(projects));
    }
    Value::Object(kept)
}

/// A digest of what iskillo reads in `~/.claude.json` now: the same while
/// that stays the same, whatever else Claude Code writes there. A missing
/// file and one that can't be read (with why) each have their own.
pub(crate) fn digest(home: &Path) -> u64 {
    let mut hasher = DefaultHasher::new();
    match read(home) {
        Ok(None) => 0u8.hash(&mut hasher),
        Ok(Some(state)) => {
            1u8.hash(&mut hasher);
            hash_value(&state, &mut hasher);
        }
        Err(reason) => {
            2u8.hash(&mut hasher);
            reason.hash(&mut hasher);
        }
    }
    hasher.finish()
}

/// Hashes `value` with each object's keys in order, so a file written again
/// with its keys in another order hashes the same.
fn hash_value(value: &Value, hasher: &mut DefaultHasher) {
    match value {
        Value::Null => 0u8.hash(hasher),
        Value::Bool(b) => (1u8, b).hash(hasher),
        Value::Number(n) => (2u8, n.to_string()).hash(hasher),
        Value::String(s) => (3u8, s).hash(hasher),
        Value::Array(items) => {
            (4u8, items.len()).hash(hasher);
            for item in items {
                hash_value(item, hasher);
            }
        }
        Value::Object(map) => {
            (5u8, map.len()).hash(hasher);
            let mut keys: Vec<&String> = map.keys().collect();
            keys.sort();
            for key in keys {
                key.hash(hasher);
                hash_value(&map[key], hasher);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn the_slice_keeps_what_iskillo_reads_and_nothing_else() {
        let state = json!({
            "numStartups": 12,
            "tipsHistory": { "a": 1 },
            "mcpServers": { "fetch": { "command": "npx" } },
            "claudeAiMcpEverConnected": ["claude.ai Gmail"],
            "projects": {
                "/code/a": {
                    "history": [{ "display": "hi" }],
                    "lastCost": 0.5,
                    "lastStartTime": 7,
                    "mcpServers": {},
                    "disabledMcpServers": ["x"]
                },
                "/code/b": 3
            }
        });
        assert_eq!(
            slice(state),
            json!({
                "mcpServers": { "fetch": { "command": "npx" } },
                "claudeAiMcpEverConnected": ["claude.ai Gmail"],
                "projects": {
                    "/code/a": { "mcpServers": {}, "disabledMcpServers": ["x"], "lastStartTime": 7 },
                    "/code/b": {}
                }
            })
        );
    }
}
