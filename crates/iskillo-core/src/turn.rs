//! Turn on / Turn off: planning a change to a Harness's own switch for one
//! Item (ADR 0002). Links and files are never touched; only the switch.
//!
//! So far, Skills at Global scope:
//!
//! - Claude Code: `skillOverrides` in `~/.claude/settings.json`. Claude Code
//!   keys it by the Skill's name; an absent key means on (its docs: "A skill
//!   that is absent from `skillOverrides` is treated as `"on"`"). So turning
//!   off writes `"off"` and turning on removes the key rather than writing
//!   `"on"`, which leaves the file as it was before the Skill was ever
//!   turned off.
//! - OpenCode: a `deny` permission rule in `opencode.jsonc` (see
//!   [`crate::opencode`]), keyed by the Skill's folder name.

use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::{description, join, shown_from_home};
use crate::inventory::{HarnessEntry, Item, Placement, Scope, State};
use crate::opencode;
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

/// The edits to one settings file, worked out but not written.
struct Edited {
    file: ShownPath,
    before: Option<String>,
    doc: ConfigDoc,
    edits: Vec<KeyEdit>,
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
        if harness == Harness::Codex {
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

        let edited = match harness {
            Harness::ClaudeCode => self.claude_code_switch(item, on)?,
            Harness::OpenCode => self.opencode_switch(entry, on)?,
            Harness::Codex => return Err(TurnError::NotSupportedYet(harness)),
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
                file: edited.file.clone(),
                sharing: None,
            }],
            files: vec![FileWrite {
                format: edited.doc.format(),
                after: Some(edited.doc.text()),
                before: edited.before,
                edits: edited.edits,
                file: edited.file,
            }],
            undoes: None,
        })
    }

    /// `skillOverrides` in Claude Code's settings.
    fn claude_code_switch(&self, item: &Item, on: bool) -> Result<Edited, TurnError> {
        let home = self.home();
        let path = join(home, description(Harness::ClaudeCode).skill_switches);
        let file = ShownPath {
            shown: shown_from_home(home, &path),
            path,
        };
        let unreadable = unreadable(&file);
        let before = read_optional(&file.path).map_err(|e| unreadable(e.to_string()))?;
        let doc = ConfigDoc::parse(Format::Json, before.as_deref()).map_err(&unreadable)?;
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
                    edits.extend(doc.set(&key(name), None).map_err(&unreadable)?);
                }
            }
        } else {
            edits.extend(
                doc.set(&key(&item.name), Some(Value::from(OFF)))
                    .map_err(&unreadable)?,
            );
        }
        Ok(Edited {
            file,
            before,
            doc,
            edits,
        })
    }

    /// A permission rule in OpenCode's settings, for the Skill's id: the
    /// folder name OpenCode loads it from (its first path).
    fn opencode_switch(&self, entry: &HarnessEntry, on: bool) -> Result<Edited, TurnError> {
        let home = self.home();
        let file = opencode::settings_file(home);
        let unreadable = unreadable(&file);
        let id = entry
            .seen_at
            .first()
            .and_then(|seen| seen.path.file_name())
            .map(|name| name.to_string_lossy().into_owned())
            .unwrap_or_default();
        // Rules in the other settings file count too: OpenCode reads both.
        let mut others = Vec::new();
        for other in opencode::settings_files(home) {
            if other == file.path {
                continue;
            }
            let text = read_optional(&other)
                .map_err(|e| unreadable(e.to_string()))?
                .unwrap_or_default();
            others.extend(opencode::rules_in(
                &opencode::parse(&text).map_err(&unreadable)?,
            ));
        }
        let before = read_optional(&file.path).map_err(|e| unreadable(e.to_string()))?;
        let doc = opencode::open(before.as_deref()).map_err(&unreadable)?;
        let edits = opencode::turn_skill(&doc, &others, &id, on).map_err(&unreadable)?;
        Ok(Edited {
            file,
            before,
            doc,
            edits,
        })
    }
}

fn unreadable(file: &ShownPath) -> impl Fn(String) -> TurnError + use<> {
    let shown = file.shown.clone();
    move |reason| TurnError::SettingsUnreadable {
        file: shown.clone(),
        reason,
    }
}
