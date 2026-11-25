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
//! - Codex: `[[skills.config]]` entries in `~/.codex/config.toml`, keyed by
//!   the real path of the Skill's `SKILL.md` (see [`Iskillo::codex_switch`]).
//!   Codex's docs say "Restart Codex after changing the configuration"; the
//!   UI says so after the change.

use crate::config_doc::{ConfigDoc, Format, KeyEdit};
use crate::detect::{description, join, shown_from_home};
use crate::inventory::codex;
use crate::inventory::{HarnessEntry, Item, Placement, Scope, State};
use crate::opencode;
use crate::plan::{Change, FileWrite, Plan, Step};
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

        let edited = match harness {
            Harness::ClaudeCode => self.claude_code_switch(item, on)?,
            Harness::OpenCode => self.opencode_switch(entry, on)?,
            Harness::Codex => self.codex_switch(item, on)?,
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

impl Iskillo {
    /// `[[skills.config]]` in Codex's `config.toml`.
    ///
    /// Like Codex's own editor (`set_skill_config` in
    /// `codex-rs/core/src/config/edit.rs`), rules are keyed by the real path
    /// of the Skill's `SKILL.md`: turning off drops any path rule for it and
    /// appends `enabled = false`; turning on drops its `enabled = false` path
    /// rules, and appends `enabled = true` only if a `name` rule would still
    /// turn it off (the last matching rule wins; a name rule may also cover
    /// other Skills, so it stays).
    fn codex_switch(&self, item: &Item, on: bool) -> Result<Edited, TurnError> {
        let home = self.home();
        let path = join(home, description(Harness::Codex).skill_switches);
        let file = ShownPath {
            shown: shown_from_home(home, &path),
            path,
        };
        let unreadable = unreadable(&file);
        let before = read_optional(&file.path).map_err(|e| unreadable(e.to_string()))?;
        let doc = ConfigDoc::parse(Format::Toml, before.as_deref()).map_err(&unreadable)?;
        let toml = doc.toml().expect("a TOML document");
        let config = vec!["skills".to_owned(), "config".to_owned()];
        let skill_md = codex::resolved(&item.folder.path.join("SKILL.md"));
        let mut edits = Vec::new();

        // This Skill's own path rules, last first so indexes stay valid.
        let own: Vec<usize> = toml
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
            edits.push(toml.remove_entry(&config, index).map_err(&unreadable)?);
        }

        let still_off = codex::SkillRules::parse(&toml.text())
            .map_err(&unreadable)?
            .state(&item.name, &item.folder.path)
            == State::Off;
        if !on || still_off {
            let mut entry = Map::new();
            entry.insert(
                "path".to_owned(),
                Value::from(skill_md.to_string_lossy().into_owned()),
            );
            entry.insert("enabled".to_owned(), Value::from(on));
            edits.push(toml.push_entry(&config, entry).map_err(&unreadable)?);
        }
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
