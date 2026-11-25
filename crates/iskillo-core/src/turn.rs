//! Turn on / Turn off: planning a change to a Harness's own switch for one
//! Item (ADR 0002). Links and files are never touched; only the switch.
//!
//! So far: Claude Code Skills at Global scope, through `skillOverrides` in
//! `~/.claude/settings.json`. Claude Code keys it by the Skill's name; an
//! absent key means on (its docs: "A skill that is absent from
//! `skillOverrides` is treated as `"on"`"). So turning off writes `"off"` and
//! turning on removes the key rather than writing `"on"`, which leaves the
//! file as it was before the Skill was ever turned off.
//!
//! Codex Skills at Global scope, through `[[skills.config]]` entries in
//! `~/.codex/config.toml` (see [`codex_switch`]). Codex's docs say "Restart
//! Codex after changing the configuration"; the UI says so after the change.

use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::{description, join, shown_from_home};
use crate::inventory::codex;
use crate::inventory::{Item, Placement, Scope, State};
use crate::plan::{Change, FileWrite, Plan, Step};
use crate::toml_doc::TomlDoc;
use crate::writes::read_optional;
use crate::{Harness, Iskillo, ShownPath};
use serde_json::{Map, Value};
use std::path::Path;

/// The key in Claude Code's settings that turns Skills off.
const SKILL_OVERRIDES: &str = "skillOverrides";
const OFF: &str = "off";

/// Why a Turn on / Turn off couldn't be planned.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TurnError {
    #[error("there's no skill {0}")]
    NotFound(String),
    #[error("{harness} doesn't load {item}")]
    NotSeenBy { item: String, harness: Harness },
    #[error("{item} is managed elsewhere (it comes with a plugin, which turns it on and off)")]
    ManagedElsewhere { item: String },
    #[error("{item} is already {} in {harness}", if *.on { "on" } else { "off" })]
    AlreadyThere {
        item: String,
        harness: Harness,
        on: bool,
    },
    #[error("turning skills on and off in {0} isn't supported yet")]
    NotSupportedYet(Harness),
    #[error("couldn't read {file}: {reason}")]
    SettingsUnreadable { file: String, reason: String },
}

impl Iskillo {
    /// Plans turning the Skill `skill` (its inventory id or its name) on or
    /// off for `harness` in `scope`. Reads only; apply the plan with
    /// [`Iskillo::apply`].
    pub fn plan_turn(
        &self,
        skill: &str,
        harness: Harness,
        scope: Scope,
        on: bool,
    ) -> Result<Plan, TurnError> {
        let Scope::Global = scope;
        if !matches!(harness, Harness::ClaudeCode | Harness::Codex) {
            return Err(TurnError::NotSupportedYet(harness));
        }
        let inventory = self.inventory(scope);
        let by_name = |item: &&Item| item.name == skill;
        let item = inventory
            .all_skills()
            .find(|item| item.id == skill)
            // By name, preferring a Skill `harness` sees.
            .or_else(|| {
                inventory
                    .all_skills()
                    .filter(by_name)
                    .find(|item| item.entry(harness).is_some())
            })
            .or_else(|| inventory.all_skills().find(by_name))
            .ok_or_else(|| TurnError::NotFound(skill.to_owned()))?;
        let entry = item.entry(harness).ok_or_else(|| TurnError::NotSeenBy {
            item: item.name.clone(),
            harness,
        })?;
        if entry.placement == Placement::ManagedElsewhere {
            return Err(TurnError::ManagedElsewhere {
                item: item.name.clone(),
            });
        }
        if (entry.state == State::On) == on {
            return Err(TurnError::AlreadyThere {
                item: item.name.clone(),
                harness,
                on,
            });
        }

        let home = self.home();
        let path = join(home, description(harness).skill_switches);
        let file = ShownPath {
            shown: shown_from_home(home, &path),
            path,
        };
        let unreadable = |reason: String| TurnError::SettingsUnreadable {
            file: file.shown.clone(),
            reason,
        };
        let before = read_optional(&file.path).map_err(|e| unreadable(e.to_string()))?;
        let (format, after, edits) = match harness {
            Harness::Codex => codex_switch(item, on, before.as_deref()).map_err(unreadable)?,
            _ => claude_code_switch(item, on, before.as_deref()).map_err(unreadable)?,
        };

        let change = if on {
            Change::TurnOn {
                item: item.name.clone(),
            }
        } else {
            Change::TurnOff {
                item: item.name.clone(),
            }
        };
        Ok(Plan {
            summary: format!(
                "Turn {} {} in {harness} everywhere.",
                if on { "on" } else { "off" },
                item.name
            ),
            steps: vec![Step {
                harness,
                change,
                file: file.clone(),
                sharing: None,
            }],
            files: vec![FileWrite {
                format,
                after: Some(after),
                before,
                edits,
                file,
            }],
            undoes: None,
        })
    }
}

/// The new text of Claude Code's `settings.json` (`text`, `None` when it
/// doesn't exist) with `item` turned on or off, and the keys changed.
fn claude_code_switch(
    item: &Item,
    on: bool,
    text: Option<&str>,
) -> Result<(Format, String, Vec<KeyEdit>), String> {
    let doc = ConfigDoc::parse(Format::Json, text)?;
    let key = |name: &str| vec![SKILL_OVERRIDES.to_owned(), name.to_owned()];
    let mut edits = Vec::new();
    if on {
        // The inventory also honours a key under the folder's name.
        let folder = item
            .id
            .rsplit_once('/')
            .map_or(item.id.as_str(), |(_, f)| f);
        for name in [item.name.as_str(), folder] {
            if doc.get(&key(name)) == Some(Value::from(OFF)) {
                edits.extend(doc.set(&key(name), None)?);
            }
        }
    } else {
        edits.extend(doc.set(&key(&item.name), Some(Value::from(OFF)))?);
    }
    Ok((doc.format(), doc.text(), edits))
}

/// The new text of Codex's `config.toml` (`text`, `None` when it doesn't
/// exist) with `item` turned on or off, and the entries changed.
///
/// Like Codex's own editor (`set_skill_config` in `codex-rs/core/src/config/
/// edit.rs`), rules are keyed by the real path of the Skill's `SKILL.md`:
/// turning off drops any path rule for it and appends `enabled = false`;
/// turning on drops its `enabled = false` path rules, and appends `enabled =
/// true` only if a `name` rule would still turn it off (the last matching
/// rule wins; a name rule may also cover other Skills, so it stays).
fn codex_switch(
    item: &Item,
    on: bool,
    text: Option<&str>,
) -> Result<(Format, String, Vec<KeyEdit>), String> {
    let doc = TomlDoc::parse(text)?;
    let config = vec!["skills".to_owned(), "config".to_owned()];
    let skill_md = codex::resolved(&item.folder.path.join("SKILL.md"));
    let skill_md_text = skill_md.to_string_lossy().into_owned();
    let mut edits = Vec::new();

    // This Skill's own path rules, last first so indexes stay valid.
    let own: Vec<usize> = doc
        .entries(&config)
        .iter()
        .enumerate()
        .filter(|(_, entry)| {
            entry.get("name").is_none()
                && entry
                    .get("path")
                    .and_then(Value::as_str)
                    .is_some_and(|path| codex::resolved(Path::new(path)) == skill_md)
                && (!on || entry.get("enabled") == Some(&Value::from(false)))
        })
        .map(|(index, _)| index)
        .collect();
    for index in own.into_iter().rev() {
        edits.push(doc.remove_entry(&config, index)?);
    }

    let still_off = || {
        codex::SkillRules::parse(&doc.text())
            .map(|rules| rules.state(&item.name, &item.folder.path) == State::Off)
    };
    if !on || still_off()? {
        let mut entry = Map::new();
        entry.insert("path".to_owned(), Value::from(skill_md_text));
        entry.insert("enabled".to_owned(), Value::from(on));
        edits.push(doc.push_entry(&config, entry)?);
    }
    Ok((Format::Toml, doc.text(), edits))
}
