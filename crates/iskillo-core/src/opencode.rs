//! OpenCode's own settings: where they live, how its permission rules turn a
//! Skill off, and the edit that turns one off or back on (ADR 0002).
//!
//! Verified for OpenCode 2.4 (2026-11) against its docs and the 2.4.1 binary:
//!
//! - Settings: `~/.config/opencode/opencode.json` and `opencode.jsonc` (in
//!   `$XDG_CONFIG_HOME/opencode` when that's set, as every file here: see
//!   [`crate::environment::xdg_config_home_from`]), both
//!   JSONC (comments and trailing commas allowed). OpenCode writes its own
//!   changes to the last of those two that exists, or creates
//!   `opencode.jsonc` (https://opencode.ai/docs/config/; `Config.update` in
//!   the binary). iskillo writes to the same file.
//! - Rules: an ordered list, `"permissions": [{ "action", "resource",
//!   "effect" }]`, effect `allow`, `ask` or `deny`; `*` and `?` are
//!   wildcards; the last matching rule wins
//!   (https://opencode.ai/docs/permissions/). For Skills the action is
//!   `skill` and the resource is the Skill's id, its folder name, not its
//!   `SKILL.md` name; `deny` "hides matching skills from the model and
//!   rejects loading" (https://opencode.ai/docs/skills/).
//! - The older `permission` object (`"permission": { "skill": { "<id>":
//!   "deny" } }`) is still read but marked deprecated in the schema
//!   (https://opencode.ai/config.json). OpenCode turns it, and the older
//!   `tools` switches, into rules placed before `permissions`, so a rule in
//!   `permissions` overrides them. iskillo reads both and writes only
//!   `permissions`.
//! - Rules under `agents.<id>.permissions` apply to one agent only; iskillo
//!   reads and writes the top-level rules that apply to every agent.
//! - Takes effect when OpenCode reloads its settings (`opencode reload`, or
//!   Reload configuration in OpenCode): its background service rebuilds and
//!   running sessions pick the change up at their next step.
//!
//! Whether OpenCode reads Claude Code's Skills folder, verified in OpenCode's
//! source (sst/opencode `dev` at 14e11a0, 2.4.4) and its docs:
//!
//! - No setting in `opencode.json(c)` turns it off. Only the environment
//!   variables `OPENCODE_DISABLE_CLAUDE_CODE_SKILLS` and
//!   `OPENCODE_DISABLE_CLAUDE_CODE` do (`1` or `true`, any case), read by the
//!   server when it starts (`packages/cli/src/server-process.ts`: "Config
//!   reads .claude only for skills"). The second also skips every
//!   `CLAUDE.md` (https://opencode.ai/docs/instructions/).
//! - It hides Skills only, but every `.claude/skills`: `~/.claude` and each
//!   Project's (`packages/core/src/config/discovery.ts`, `claude: []` when
//!   off; `config.ts`: "false skips ~/.claude and project .claude dirs").
//! - The background service doesn't inherit the shell. Its variables are
//!   saved in `~/.config/opencode/service.json` under `env`, set with
//!   `opencode service set env <name> <value>` and in effect after
//!   `opencode service restart` (`packages/cli/src/services/service-config.ts`;
//!   https://opencode.ai/docs/instructions/). That file also holds the
//!   service's password, and OpenCode asks that it be changed only through
//!   its commands (https://opencode.ai/docs/troubleshooting/), so iskillo
//!   only reads whether those two variables are set, and never writes it.
//!   With `"disabled": true` there, OpenCode runs its own server without the
//!   service's variables (`packages/cli/src/services/server-connection.ts`).
//! - Precedence, for the same id (the folder name): Claude Code's folder,
//!   then the Library, then OpenCode's own folder, the last one read winning
//!   (https://opencode.ai/docs/skills/, "Precedence"; `config/plugin/skill.ts`).

use crate::ShownPath;
use crate::config_doc::{ConfigDoc, KeyEdit};
use crate::detect::{Homes, in_folder, shown_from_home};
use crate::inventory::State;
use serde_json::{Value, json};
use std::path::{Path, PathBuf};

/// OpenCode's settings folder, relative to the home; `$XDG_CONFIG_HOME`
/// moves it (found through [`Homes::join`]).
pub(crate) const FOLDER: &str = crate::detect::OPENCODE_FOLDER;

/// Its settings files, in the order OpenCode reads them. Not `config.json`:
/// in OpenCode 2.4.1's binary only the command line's update check reads it
/// (for `autoupdate`); the settings use `["opencode.json", "opencode.jsonc"]`.
const FILES: [&str; 2] = ["opencode.json", "opencode.jsonc"];

/// The file created when there's none.
const NEW_FILE: &str = "opencode.jsonc";

/// Claude Code's Skills folder, as OpenCode reads it (relative to the home or
/// to a Project).
pub(crate) const CLAUDE_SKILLS: &str = ".claude/skills";

/// OpenCode's own Skills folder, relative to the home.
pub(crate) const OWN_SKILLS: &str = ".config/opencode/skills";

/// The background service's private settings, relative to the home (the
/// file OpenCode's release channels `latest`, `dev`, `beta` and `next` use).
pub(crate) const SERVICE_FILE: &str = ".config/opencode/service.json";

/// The variables that stop OpenCode reading `.claude/skills`.
const SKIP_CLAUDE_SKILLS: [&str; 2] = [
    "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS",
    "OPENCODE_DISABLE_CLAUDE_CODE",
];

/// Whether the service settings `text` stop OpenCode reading `.claude/skills`.
/// Reads nothing else in it: it holds the service's password.
pub(crate) fn service_skips_claude_skills(text: &str) -> Result<bool, String> {
    let settings: Value = crate::parse::json(text).map_err(|e| e.to_string())?;
    // With the service disabled, OpenCode starts its own server without the
    // service's variables (`server-connection.ts`: `disabled === true`).
    if settings.get("disabled") == Some(&Value::Bool(true)) {
        return Ok(false);
    }
    let env = settings.get("env").and_then(Value::as_object);
    Ok(SKIP_CLAUDE_SKILLS.iter().any(|name| {
        env.and_then(|env| env.get(*name))
            .and_then(Value::as_str)
            .is_some_and(|value| value == "1" || value.eq_ignore_ascii_case("true"))
    }))
}

const PERMISSIONS: &str = "permissions";
const SKILL: &str = "skill";

/// One permission rule.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Rule {
    action: String,
    resource: String,
    effect: String,
}

/// Both places OpenCode reads settings from, whether or not they exist.
pub(crate) fn every_settings_file(home: &Homes) -> Vec<PathBuf> {
    FILES
        .iter()
        .map(|name| home.join(FOLDER).join(name))
        .collect()
}

/// The settings files that exist, in the order OpenCode reads them.
pub(crate) fn settings_files(home: &Homes) -> Vec<PathBuf> {
    every_settings_file(home)
        .into_iter()
        .filter(|path| crate::read::exists(path))
        .collect()
}

/// The file OpenCode (and so iskillo) writes its settings to: the last
/// settings file that exists, or a new `opencode.jsonc`.
pub(crate) fn settings_file(home: &Homes) -> ShownPath {
    let path = settings_files(home)
        .pop()
        .unwrap_or_else(|| home.join(FOLDER).join(NEW_FILE));
    ShownPath {
        shown: shown_from_home(home, &path),
        path,
    }
}

/// A Project's settings files, relative to the Project, in the order OpenCode
/// merges them: the files in the folder itself, then those in its
/// `.opencode` folder, which override them (https://opencode.ai/docs/config/).
const PROJECT_FILES: [&str; 4] = [
    "opencode.json",
    "opencode.jsonc",
    ".opencode/opencode.json",
    ".opencode/opencode.jsonc",
];

/// The file created in a Project that has none, as OpenCode's docs show it.
const NEW_PROJECT_FILE: &str = "opencode.json";

/// The Project settings files that exist in `project`, in the order OpenCode
/// merges them. Their `permissions` rules come after the global ones: OpenCode
/// gathers every file's rules in that order, lowest first, and the last
/// matching rule wins (`config/plugin/agent.ts` in OpenCode's source:
/// `loaded.documents.flatMap((document) => document.info.permissions ?? [])`).
/// They're committed with the Project, so they're Shared via git; OpenCode
/// has no per-user Project file.
pub(crate) fn project_settings_files(project: &Path) -> Vec<PathBuf> {
    every_project_settings_file(project)
        .into_iter()
        .filter(|path| crate::read::exists(path))
        .collect()
}

/// Every file OpenCode could read Project settings from, whether it exists
/// or not.
pub(crate) fn every_project_settings_file(project: &Path) -> Vec<PathBuf> {
    PROJECT_FILES
        .iter()
        .map(|rel| in_folder(project, rel))
        .collect()
}

/// The Project file iskillo writes OpenCode's Project settings to: the last
/// one that exists (it overrides the others), or a new `opencode.json`.
pub(crate) fn project_settings_file(home: &Path, project: &Path) -> ShownPath {
    let path = project_settings_files(project)
        .pop()
        .unwrap_or_else(|| project.join(NEW_PROJECT_FILE));
    ShownPath {
        shown: shown_from_home(home, &path),
        path,
    }
}

/// Whether any of `rules` is about Skill `id`.
pub(crate) fn any_rule_for(rules: &[Rule], id: &str) -> bool {
    rules
        .iter()
        .any(|rule| matches(&rule.action, SKILL) && matches(&rule.resource, id))
}

/// Edits `doc` so it has no rule of its own for exactly Skill `id` (in
/// `permissions`, or the older `permission.skill`). Wider rules stay: they
/// may cover other Skills.
pub(crate) fn drop_skill_rules(doc: &ConfigDoc, id: &str) -> Result<Vec<KeyEdit>, String> {
    let permissions = [PERMISSIONS.to_owned()];
    let mut edits = Vec::new();
    let own = |rule: &Value| {
        rule.get("action").and_then(Value::as_str) == Some(SKILL)
            && rule.get("resource").and_then(Value::as_str) == Some(id)
    };
    while let Some(index) = doc.elements(&permissions).iter().rposition(own) {
        edits.push(doc.remove_element(&permissions, index)?);
    }
    let legacy = ["permission".to_owned(), SKILL.to_owned(), id.to_owned()];
    if doc.get(&legacy).is_some() {
        edits.extend(doc.set(&legacy, None)?);
    }
    Ok(edits)
}

/// Parses an OpenCode settings file (JSONC).
pub(crate) fn parse(text: &str) -> Result<Value, String> {
    if text.trim().is_empty() {
        return Ok(Value::Object(Default::default()));
    }
    match crate::parse::jsonc::<Value>(text) {
        Ok(value @ Value::Object(_)) => Ok(value),
        Ok(_) => Err("its top level isn't an object".to_owned()),
        Err(e) => Err(e.to_string()),
    }
}

/// Every rule in one settings file, in the order OpenCode applies them: the
/// older `tools` switches, then the older `permission` object, then
/// `permissions`.
pub(crate) fn rules_in(settings: &Value) -> Vec<Rule> {
    let rule = |action: &str, resource: &str, effect: &str| Rule {
        action: action.to_owned(),
        resource: resource.to_owned(),
        effect: effect.to_owned(),
    };
    let mut rules = Vec::new();
    if let Some(tools) = settings.get("tools").and_then(Value::as_object) {
        for (tool, on) in tools {
            if let Some(on) = on.as_bool() {
                rules.push(rule(tool, "*", if on { "allow" } else { "deny" }));
            }
        }
    }
    match settings.get("permission") {
        Some(Value::String(effect)) => rules.push(rule("*", "*", effect)),
        Some(Value::Object(actions)) => {
            for (action, value) in actions {
                match value {
                    Value::String(effect) => rules.push(rule(action, "*", effect)),
                    Value::Object(patterns) => {
                        for (pattern, effect) in patterns {
                            if let Some(effect) = effect.as_str() {
                                rules.push(rule(action, pattern, effect));
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
        _ => {}
    }
    for item in settings
        .get(PERMISSIONS)
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let field = |key: &str| item.get(key).and_then(Value::as_str);
        if let (Some(action), Some(resource), Some(effect)) =
            (field("action"), field("resource"), field("effect"))
        {
            rules.push(rule(action, resource, effect));
        }
    }
    rules
}

/// Off when the last rule matching Skill `id` denies it; on otherwise
/// (`ask` still lists the Skill, and OpenCode's own defaults allow Skills).
pub(crate) fn skill_state(rules: &[Rule], id: &str) -> State {
    let last = rules
        .iter()
        .rev()
        .find(|rule| matches(&rule.action, SKILL) && matches(&rule.resource, id));
    match last {
        Some(rule) if rule.effect == "deny" => State::Off,
        _ => State::On,
    }
}

/// Whether OpenCode's wildcard `pattern` matches all of `text`: `*` is any
/// run of characters (even `/`), `?` exactly one, anything else itself.
fn matches(pattern: &str, text: &str) -> bool {
    let pattern: Vec<char> = pattern.chars().collect();
    let text: Vec<char> = text.chars().collect();
    let (mut p, mut t) = (0, 0);
    let mut star: Option<(usize, usize)> = None;
    while t < text.len() {
        if p < pattern.len() && (pattern[p] == '?' || pattern[p] == text[t]) {
            p += 1;
            t += 1;
        } else if p < pattern.len() && pattern[p] == '*' {
            star = Some((p, t));
            p += 1;
        } else if let Some((sp, st)) = star {
            p = sp + 1;
            t = st + 1;
            star = Some((sp, st + 1));
        } else {
            return false;
        }
    }
    pattern[p..].iter().all(|&c| c == '*')
}

/// The rule iskillo writes to turn Skill `id` off or (over a wider deny) on.
fn rule_value(id: &str, effect: &str) -> Value {
    json!({ "action": SKILL, "resource": id, "effect": effect })
}

/// Edits `doc` (the file [`settings_file`] names) so that Skill `id` is on
/// or off, with `others` the rules from OpenCode's other settings files.
///
/// Either way, this file's own rules for exactly `id` that pull the other
/// way (`deny` when turning on, `allow` when turning off, in `permissions`
/// and in the older `permission.skill`) are removed first; then, only if the
/// Skill still isn't in the state asked for (because of a wider rule, or one
/// in a file read before this one), a rule for exactly `id` is appended. So
/// turning a Skill off and on again leaves the file as it was, and so does
/// turning it on and off again over a wider deny.
pub(crate) fn turn_skill(
    doc: &ConfigDoc,
    others: &[Rule],
    id: &str,
    on: bool,
) -> Result<Vec<KeyEdit>, String> {
    let permissions = [PERMISSIONS.to_owned()];
    let (wanted, opposite) = if on {
        ("allow", "deny")
    } else {
        ("deny", "allow")
    };
    let mut edits = Vec::new();
    let pulling_away = rule_value(id, opposite);
    while let Some(index) = doc
        .elements(&permissions)
        .iter()
        .rposition(|rule| *rule == pulling_away)
    {
        edits.push(doc.remove_element(&permissions, index)?);
    }
    let legacy = ["permission".to_owned(), SKILL.to_owned(), id.to_owned()];
    if doc.get(&legacy) == Some(Value::from(opposite)) {
        edits.extend(doc.set(&legacy, None)?);
    }
    let mut rules = others.to_vec();
    rules.extend(rules_in(&parse(&doc.text())?));
    let now = skill_state(&rules, id);
    if (now == State::On) != on {
        edits.push(doc.push_element(&permissions, rule_value(id, wanted))?);
    }
    Ok(edits)
}

#[cfg(test)]
mod tests {
    use super::matches;

    #[test]
    fn wildcards_match_the_whole_id() {
        assert!(matches("*", "anything/at-all"));
        assert!(matches("internal-*", "internal-docs"));
        assert!(!matches("internal-*", "my-internal-docs"));
        assert!(matches("a?c", "abc"));
        assert!(!matches("a?c", "abbc"));
        assert!(matches("legacy-deploy", "legacy-deploy"));
        assert!(!matches("legacy", "legacy-deploy"));
        assert!(matches("*-deploy*", "legacy-deploy"));
    }
}
