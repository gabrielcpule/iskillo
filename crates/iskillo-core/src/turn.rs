//! Turn on / Turn off: planning a change to a Harness's own switch for one
//! Item (ADR 0002). Links and files are never touched; only the switch.
//!
//! So far: Claude Code Skills at Global scope, through `skillOverrides` in
//! `~/.claude/settings.json`. Claude Code keys it by the Skill's name; an
//! absent key means on (its docs: "A skill that is absent from
//! `skillOverrides` is treated as `"on"`"). So turning off writes `"off"` and
//! turning on removes the key rather than writing `"on"`, which leaves the
//! file as it was before the Skill was ever turned off.

use crate::config_doc::{ConfigDoc, Format};
use crate::detect::{description, join, shown_from_home};
use crate::inventory::{Placement, Scope, State};
use crate::plan::{Change, FileWrite, Plan, Step};
use crate::writes::read_optional;
use crate::{Harness, Iskillo, ShownPath};
use serde_json::Value;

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
        if harness != Harness::ClaudeCode {
            return Err(TurnError::NotSupportedYet(harness));
        }
        let inventory = self.inventory(scope);
        let item = inventory
            .all_skills()
            .find(|item| item.id == skill)
            .or_else(|| inventory.all_skills().find(|item| item.name == skill))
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
        let doc = ConfigDoc::parse(Format::Json, before.as_deref()).map_err(unreadable)?;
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
                    edits.extend(doc.set(&key(name), None).map_err(unreadable)?);
                }
            }
        } else {
            edits.extend(
                doc.set(&key(&item.name), Some(Value::from(OFF)))
                    .map_err(unreadable)?,
            );
        }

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
                format: doc.format(),
                after: Some(doc.text()),
                before,
                edits,
                file,
            }],
            undoes: None,
        })
    }
}
