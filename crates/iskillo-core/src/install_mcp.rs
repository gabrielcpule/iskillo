//! Install an MCP Server from the copy a Safety Check checked (#31).
//!
//! What can be installed is what the checked folder's own `server.json` (the
//! official MCP Registry's format,
//! <https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json>)
//! says: one package (`npm`, run as `npx -y <package>@<version>`, or `pypi`,
//! run as `uvx <package>==<version>`), or else one remote endpoint
//! (`streamable-http` or `sse`). A package is written with the exact version
//! the checked `server.json` names, never `@latest` or a range (ADR 0005); the
//! schema itself says "Must be a specific version. Version ranges are
//! rejected", and iskillo refuses anything that isn't one plain version.
//!
//! Its environment variables and headers: a value the file fixes (and that
//! isn't secret) is written as it is; a required or secret one is written as
//! a reference to an environment variable of the same name, in each
//! Harness's own syntax, never as a value (the server then "Needs setup":
//! the user sets the variable). Optional ones without a value are left out,
//! so the server uses its own default.
//!
//! Each Harness's syntax, from its primary source:
//!
//! - **Claude Code** (<https://code.claude.com/docs/en/mcp>, "Environment
//!   variable expansion"): `${VAR}` in a server's `command`, `args`, `env`,
//!   `url` or `headers`, in `.mcp.json` and in user and local servers in
//!   `~/.claude.json` ("referencing it via `${VAR}` expansion in the
//!   `command` or `args` of a project-scoped `.mcp.json` entry or a local- or
//!   user-scoped server entry in `~/.claude.json`"). Everywhere is
//!   `mcpServers` in `~/.claude.json`; in a Project, Just me, it's the
//!   Project's local servers there (`projects.<folder>.mcpServers`). Claude
//!   Code has no off switch for a server used everywhere (see
//!   [`crate::mcp`]), so it only gets one that starts on; in a Project, a
//!   server kept off is listed in that Project's `disabledMcpServers`.
//! - **Codex** (`RawMcpServerConfig` in `codex-rs/config/src/mcp_types.rs`,
//!   openai/codex `aa7be69`): `[mcp_servers.<name>]` with `command`, `args`,
//!   `env` (fixed values) and `env_vars` (names of variables passed through
//!   from Codex's own environment), or `url` with `http_headers` (fixed),
//!   `env_http_headers` (header → variable) and `bearer_token_env_var`;
//!   `enabled = false` keeps it off. Codex has no `sse` transport.
//! - **OpenCode** (`packages/schema/src/mcp.ts` and
//!   `packages/core/src/config/variable.ts`, anomalyco/opencode `a29add5`):
//!   `mcp.servers.<name>` with `type` `local` (`command` array,
//!   `environment`) or `remote` (`url`, `headers`), `"disabled": true` to
//!   keep it off; `{env:VAR}` anywhere in the settings text is replaced by
//!   the variable's value.
//!
//! Nothing is run: the server's command only runs once a Harness starts it.

use crate::config_doc::Format;
use crate::detect::{description, join};
use crate::install::{
    InstallError, InstallOutcome, InstallPlan, InstallTarget, NeedsSetup, Planned, TargetNote,
    high_risk, project_name,
};
use crate::inventory::{ItemKind, Scope};
use crate::mcp::claude_code_project_key;
use crate::opencode;
use crate::plan::{Change, Sharing};
use crate::plugins::read as plugin_read;
use crate::safety::CheckedCopy;
use crate::turn::Edited;
use crate::{Harness, InstallChoices, Iskillo};
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value, json};
use std::path::Path;

/// The file in the checked folder that says how to install its server.
pub(crate) const SERVER_JSON: &str = "server.json";

/// Why an MCP Server in what was checked can't be installed. The UI words
/// each.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "camelCase")]
pub enum McpUnsupported {
    /// It has neither a package iskillo can run nor a remote endpoint.
    NoWayToRun,
    /// Its package comes from a registry iskillo doesn't install from yet
    /// (only `npm` and `pypi`).
    #[serde(rename_all = "camelCase")]
    Registry { registry: String },
    /// Its package needs command-line arguments, which iskillo doesn't write
    /// yet.
    Arguments,
    /// A value or address is filled in from parts (`{…}`) iskillo doesn't
    /// fill in yet.
    Template,
    /// A name in it (the server's, a package's, a variable's or a header's)
    /// isn't one iskillo can write safely.
    UnsafeName,
    /// Its remote endpoint isn't an `https://` address.
    NotHttps,
    /// The package it names (or that version of it) isn't the one in what
    /// was checked: the checked repository's own `package.json` (npm) or
    /// `pyproject.toml` (PyPI) doesn't name it at that version.
    NotTheCheckedPackage,
}

impl McpUnsupported {
    /// Plain words for the command line and errors.
    pub fn words(&self) -> String {
        match self {
            McpUnsupported::NoWayToRun => {
                "it has no package iskillo can run and no remote address".to_owned()
            }
            McpUnsupported::Registry { registry } => {
                format!(
                    "its package comes from {registry}, and iskillo only installs npm and PyPI packages"
                )
            }
            McpUnsupported::Arguments => "its package needs command-line arguments".to_owned(),
            McpUnsupported::Template => "a value in it is put together from parts".to_owned(),
            McpUnsupported::UnsafeName => "a name in it can't be written safely".to_owned(),
            McpUnsupported::NotHttps => "its address isn't an https:// address".to_owned(),
            McpUnsupported::NotTheCheckedPackage => {
                "the package its server.json names isn't the one in what was checked".to_owned()
            }
        }
    }
}

/// The server to install, as worked out from `server.json`.
#[derive(Debug, Clone)]
pub(crate) struct McpCandidate {
    /// The name every Harness knows it by: the part of the Registry name
    /// after the `/`.
    pub(crate) name: String,
    pub(crate) runs: Runs,
    /// Its environment variables (packages only).
    pub(crate) env: Vec<(String, InputValue)>,
}

/// How the server runs.
#[derive(Debug, Clone)]
pub(crate) enum Runs {
    Package {
        program: &'static str,
        args: Vec<String>,
        version: String,
        /// `npm` or `pypi`, and the package's name there.
        registry: &'static str,
        identifier: String,
    },
    Remote {
        sse: bool,
        url: String,
        headers: Vec<(String, InputValue)>,
    },
}

/// A variable's or header's value: fixed by `server.json`, or read from an
/// environment variable, after a fixed beginning (`Bearer `).
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum InputValue {
    Fixed(String),
    FromEnv { prefix: String, variable: String },
}

impl McpCandidate {
    /// The environment variables the server needs set, each once.
    fn variables(&self) -> Vec<String> {
        let mut names: Vec<String> = Vec::new();
        let values = match &self.runs {
            Runs::Remote { headers, .. } => headers,
            Runs::Package { .. } => &self.env,
        };
        for (_, value) in values {
            if let InputValue::FromEnv { variable, .. } = value
                && !names.contains(variable)
            {
                names.push(variable.clone());
            }
        }
        names
    }

    fn version(&self) -> Option<String> {
        match &self.runs {
            Runs::Package { version, .. } => Some(version.clone()),
            Runs::Remote { .. } => None,
        }
    }

    /// Whether `harness` can run it.
    fn loads_in(&self, harness: Harness) -> bool {
        match (&self.runs, harness) {
            (Runs::Remote { sse: true, .. }, Harness::Codex) => false,
            (Runs::Remote { headers, .. }, Harness::Codex) => headers
                .iter()
                .all(|(name, value)| codex_header(name, value).is_some()),
            // `env_vars` passes a variable through under its own name only.
            (Runs::Package { .. }, Harness::Codex) => {
                self.env.iter().all(|(name, value)| match value {
                    InputValue::Fixed(_) => true,
                    InputValue::FromEnv { prefix, variable } => {
                        prefix.is_empty() && variable == name
                    }
                })
            }
            _ => true,
        }
    }
}

/// The server `copy`'s own `server.json` describes, if it has one: `None`
/// when there's no such file. Read through the bounded reader, inside the
/// copy only.
pub(crate) fn candidate(copy: &CheckedCopy) -> Result<Option<McpCandidate>, InstallError> {
    let root = copy.path();
    let file = root.join(SERVER_JSON);
    let json = plugin_read::json_in(root, &file).map_err(|reason| InstallError::Unreadable {
        file: SERVER_JSON.to_owned(),
        reason,
    })?;
    let Some(json) = json else {
        return Ok(None);
    };
    let candidate = read_candidate(&json)?;
    if let Runs::Package {
        registry,
        identifier,
        version,
        ..
    } = &candidate.runs
        && !is_the_checked_package(root, registry, identifier, version)
    {
        return Err(InstallError::McpNotSupported {
            server: text(&json, "name").unwrap_or_default(),
            reason: McpUnsupported::NotTheCheckedPackage,
        });
    }
    Ok(Some(candidate))
}

/// Whether the checked repository in `root` is the package `server.json`
/// names, at that version: its own `package.json` (npm) or
/// `pyproject.toml` `[project]` (PyPI, names compared as PEP 503
/// normalizes them) says so. Only then is what runs the code the Safety
/// Check read, as far as iskillo can tell: the registry's copy and its
/// dependencies were not checked.
fn is_the_checked_package(root: &Path, registry: &str, identifier: &str, version: &str) -> bool {
    match registry {
        "npm" => {
            let Ok(Some(package)) = plugin_read::json_in(root, &root.join("package.json")) else {
                return false;
            };
            text(&package, "name").as_deref() == Some(identifier)
                && text(&package, "version").as_deref() == Some(version)
        }
        "pypi" => {
            let file = root.join("pyproject.toml");
            if !crate::plugins::inside(root, &file) {
                return false;
            }
            let Ok(Some(text)) = plugin_read::shipped(&file) else {
                return false;
            };
            let Ok(table) = crate::parse::toml_table(&text) else {
                return false;
            };
            let project = table.get("project").and_then(|p| p.as_table());
            let field = |key: &str| {
                project
                    .and_then(|p| p.get(key))
                    .and_then(|v| v.as_str())
                    .map(str::to_owned)
            };
            let normalized = |name: &str| {
                let mut out = String::new();
                for c in name.chars() {
                    if matches!(c, '-' | '_' | '.') {
                        if !out.ends_with('-') {
                            out.push('-');
                        }
                    } else {
                        out.push(c.to_ascii_lowercase());
                    }
                }
                out
            };
            field("name").is_some_and(|name| normalized(&name) == normalized(identifier))
                && field("version").as_deref() == Some(version)
        }
        _ => false,
    }
}

fn read_candidate(json: &Value) -> Result<McpCandidate, InstallError> {
    let registry_name = text(json, "name").unwrap_or_default();
    let shown = registry_name.clone();
    let unsupported = |reason: McpUnsupported| InstallError::McpNotSupported {
        server: shown.clone(),
        reason,
    };
    let name = registry_name
        .rsplit('/')
        .next()
        .filter(|name| is_server_name(name))
        .ok_or_else(|| unsupported(McpUnsupported::UnsafeName))?
        .to_owned();
    let list = |value: &Value, key: &str| -> Vec<Value> {
        value
            .get(key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default()
    };
    // The first package iskillo can run, npm before pypi; a package it can't
    // run is the reason, if nothing else can be installed.
    let mut why_not: Option<InstallError> = None;
    let packages = list(json, "packages");
    let mut ordered: Vec<&Value> = packages
        .iter()
        .filter(|p| text(p, "registryType").as_deref() == Some("npm"))
        .collect();
    ordered.extend(
        packages
            .iter()
            .filter(|p| text(p, "registryType").as_deref() != Some("npm")),
    );
    for package in ordered {
        match read_package(&name, package) {
            Ok(candidate) => return Ok(candidate),
            Err(reason) => {
                why_not.get_or_insert(reason_error(&shown, reason));
            }
        }
    }
    for remote in list(json, "remotes") {
        match read_remote(&name, &remote) {
            Ok(candidate) => return Ok(candidate),
            Err(reason) => {
                why_not.get_or_insert(reason_error(&shown, reason));
            }
        }
    }
    Err(why_not.unwrap_or_else(|| unsupported(McpUnsupported::NoWayToRun)))
}

/// Why a package or remote can't be used.
enum NotUsable {
    Unsupported(McpUnsupported),
    NotPinned(Option<String>),
}

fn reason_error(server: &str, reason: NotUsable) -> InstallError {
    match reason {
        NotUsable::Unsupported(reason) => InstallError::McpNotSupported {
            server: server.to_owned(),
            reason,
        },
        NotUsable::NotPinned(version) => InstallError::McpNotPinned {
            server: server.to_owned(),
            version,
        },
    }
}

/// A package's arguments, from its identifier and exact version.
type PinnedArgs = fn(&str, &str) -> Vec<String>;

fn read_package(name: &str, package: &Value) -> Result<McpCandidate, NotUsable> {
    use NotUsable::{NotPinned, Unsupported};
    let registry = text(package, "registryType").unwrap_or_default();
    let identifier = text(package, "identifier").unwrap_or_default();
    let (program, pinned): (&'static str, PinnedArgs) = match registry.as_str() {
        "npm" => ("npx", |id, v| vec!["-y".to_owned(), format!("{id}@{v}")]),
        "pypi" => ("uvx", |id, v| vec![format!("{id}=={v}")]),
        other => {
            return Err(Unsupported(McpUnsupported::Registry {
                registry: shown_word(other),
            }));
        }
    };
    let transport = package
        .get("transport")
        .and_then(|t| text(t, "type"))
        .unwrap_or_else(|| "stdio".to_owned());
    if transport != "stdio" {
        return Err(Unsupported(McpUnsupported::NoWayToRun));
    }
    let safe_id = match registry.as_str() {
        "npm" => is_npm_name(&identifier),
        _ => is_pypi_name(&identifier),
    };
    if !safe_id {
        return Err(Unsupported(McpUnsupported::UnsafeName));
    }
    let version = text(package, "version");
    let version = match version {
        Some(v) if is_exact_version(&registry, &v) => v,
        other => return Err(NotPinned(other.map(|v| shown_word(&v)))),
    };
    for key in ["packageArguments", "runtimeArguments"] {
        if package
            .get(key)
            .and_then(Value::as_array)
            .is_some_and(|a| !a.is_empty())
        {
            return Err(Unsupported(McpUnsupported::Arguments));
        }
    }
    let mut env = Vec::new();
    for variable in package
        .get("environmentVariables")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let var = text(variable, "name").unwrap_or_default();
        if !is_variable_name(&var) {
            return Err(Unsupported(McpUnsupported::UnsafeName));
        }
        if let Some(value) = input_value(variable, &var)? {
            env.push((var, value));
        }
    }
    Ok(McpCandidate {
        name: name.to_owned(),
        runs: Runs::Package {
            program,
            args: pinned(&identifier, &version),
            version,
            registry: if program == "npx" { "npm" } else { "pypi" },
            identifier,
        },
        env,
    })
}

fn read_remote(name: &str, remote: &Value) -> Result<McpCandidate, NotUsable> {
    use NotUsable::Unsupported;
    let sse = match text(remote, "type").as_deref() {
        Some("streamable-http") => false,
        Some("sse") => true,
        _ => return Err(Unsupported(McpUnsupported::NoWayToRun)),
    };
    let url = text(remote, "url").unwrap_or_default();
    if url.contains('{') || url.contains('}') {
        return Err(Unsupported(McpUnsupported::Template));
    }
    if !url.starts_with("https://") || url.chars().any(char::is_whitespace) {
        return Err(Unsupported(McpUnsupported::NotHttps));
    }
    let mut headers = Vec::new();
    for header in remote
        .get("headers")
        .and_then(Value::as_array)
        .into_iter()
        .flatten()
    {
        let header_name = text(header, "name").unwrap_or_default();
        if !is_header_name(&header_name) {
            return Err(Unsupported(McpUnsupported::UnsafeName));
        }
        if let Some(value) = input_value(header, &variable_for(&header_name))? {
            headers.push((header_name, value));
        }
    }
    Ok(McpCandidate {
        name: name.to_owned(),
        runs: Runs::Remote { sse, url, headers },
        env: Vec::new(),
    })
}

/// How an input (an environment variable or a header) is written: its fixed
/// value; or, when it's secret or required without one, read from the
/// environment variable `default_variable` (a `{name}` in its value names
/// another). `None`: optional without a value, so it's left out.
fn input_value(input: &Value, default_variable: &str) -> Result<Option<InputValue>, NotUsable> {
    let flag = |key: &str| input.get(key).and_then(Value::as_bool).unwrap_or(false);
    let (secret, required) = (flag("isSecret"), flag("isRequired"));
    let from_env = |prefix: &str, variable: &str| -> Result<Option<InputValue>, NotUsable> {
        if !is_variable_name(variable) {
            return Err(NotUsable::Unsupported(McpUnsupported::UnsafeName));
        }
        Ok(Some(InputValue::FromEnv {
            prefix: prefix.to_owned(),
            variable: variable.to_owned(),
        }))
    };
    match text(input, "value") {
        Some(value) if value.contains('{') || value.contains('}') => {
            // Only one variable, at the end: `{token}` or `Bearer {token}`.
            let Some((prefix, rest)) = value.split_once('{') else {
                return Err(NotUsable::Unsupported(McpUnsupported::Template));
            };
            let Some(placeholder) = rest.strip_suffix('}') else {
                return Err(NotUsable::Unsupported(McpUnsupported::Template));
            };
            if placeholder.contains(['{', '}'])
                || prefix.contains('}')
                || !(prefix.is_empty() || prefix == "Bearer ")
            {
                return Err(NotUsable::Unsupported(McpUnsupported::Template));
            }
            from_env(prefix, &variable_for(placeholder))
        }
        // A secret is never written, even one the file gives.
        Some(_) | None if secret => from_env("", default_variable),
        Some(value) if value.chars().all(|c| !c.is_control()) => Ok(Some(InputValue::Fixed(value))),
        Some(_) => Err(NotUsable::Unsupported(McpUnsupported::Template)),
        None if required => from_env("", default_variable),
        None => Ok(None),
    }
}

/// The environment variable a header or placeholder is read from: its name
/// in capitals, with `_` for anything but letters and digits.
fn variable_for(name: &str) -> String {
    name.chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

fn text(value: &Value, key: &str) -> Option<String> {
    value.get(key).and_then(Value::as_str).map(str::to_owned)
}

/// A word from the file, cut short and with nothing but plain characters, so
/// an error can name it.
fn shown_word(word: &str) -> String {
    word.chars()
        .filter(|c| c.is_ascii_graphic())
        .take(40)
        .collect()
}

/// A server name every Harness takes as a key (Codex: letters, digits, `_`
/// and `-`).
fn is_server_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 64
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

fn is_npm_name(name: &str) -> bool {
    let part = |p: &str| {
        !p.is_empty()
            && p.starts_with(|c: char| c.is_ascii_lowercase() || c.is_ascii_digit())
            && p.chars().all(|c| {
                c.is_ascii_lowercase() || c.is_ascii_digit() || matches!(c, '-' | '_' | '.')
            })
    };
    name.len() <= 214
        && match name.strip_prefix('@') {
            Some(scoped) => scoped
                .split_once('/')
                .is_some_and(|(scope, rest)| part(scope) && part(rest)),
            None => part(name),
        }
}

fn is_pypi_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 214
        && name.starts_with(|c: char| c.is_ascii_alphanumeric())
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.'))
}

fn is_variable_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name.starts_with(|c: char| c.is_ascii_alphabetic() || c == '_')
        && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn is_header_name(name: &str) -> bool {
    !name.is_empty()
        && name.len() <= 128
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
}

/// One exact version of a package from `registry`. For npm, a full semantic
/// version, `MAJOR.MINOR.PATCH` with an optional `-prerelease` and
/// `+build`: npm reads `10` or `1.2` as a range (`>=1.2.0 <1.3.0-0`,
/// <https://docs.npmjs.com/cli/v11/configuring-npm/package-json#dependencies>,
/// node-semver's "X-Ranges"). For PyPI, `==1.2` is that one version
/// (PEP 440), so any plain version counts.
pub(crate) fn is_exact_version(registry: &str, version: &str) -> bool {
    if registry == "npm" {
        let (core, rest) = match version.find(['-', '+']) {
            Some(at) => (&version[..at], &version[at..]),
            None => (version, ""),
        };
        let parts: Vec<&str> = core.split('.').collect();
        let number = |p: &&str| {
            !p.is_empty()
                && p.chars().all(|c| c.is_ascii_digit())
                && (p.len() == 1 || !p.starts_with('0'))
        };
        let tail_ok = rest.is_empty()
            || (rest.len() > 1
                && rest[1..].split(['.', '-', '+']).all(|part| {
                    !part.is_empty() && part.chars().all(|c| c.is_ascii_alphanumeric())
                }));
        return parts.len() == 3
            && parts.iter().all(number)
            && tail_ok
            && is_plain_version(version);
    }
    is_plain_version(version)
}

/// Digits first, then only letters, digits, `.`, `-` and `+`, and no part
/// that stands for many (`x`, `*`) or "latest".
fn is_plain_version(version: &str) -> bool {
    !version.is_empty()
        && version.len() <= 64
        && version.starts_with(|c: char| c.is_ascii_digit())
        && !version.ends_with(['.', '-', '+'])
        && version
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '.' | '-' | '+'))
        && !version
            .split(['.', '-', '+'])
            .any(|part| part.is_empty() || part.eq_ignore_ascii_case("x"))
}

/// How Codex writes a header, when it can: fixed in `http_headers`, read
/// whole from a variable in `env_http_headers`, or an `Authorization:
/// Bearer` token in `bearer_token_env_var`.
fn codex_header(name: &str, value: &InputValue) -> Option<(&'static str, Value)> {
    match value {
        InputValue::Fixed(fixed) => Some(("http_headers", Value::from(fixed.clone()))),
        InputValue::FromEnv { prefix, variable } if prefix.is_empty() => {
            Some(("env_http_headers", Value::from(variable.clone())))
        }
        InputValue::FromEnv { prefix, variable }
            if prefix == "Bearer " && name.eq_ignore_ascii_case("authorization") =>
        {
            Some(("bearer_token_env_var", Value::from(variable.clone())))
        }
        InputValue::FromEnv { .. } => None,
    }
}

/// The definition `harness` gets, with `on` written in where the Harness
/// keeps it in the definition.
fn definition(candidate: &McpCandidate, harness: Harness, on: bool) -> Value {
    let reference = |prefix: &str, variable: &str| match harness {
        Harness::ClaudeCode => format!("{prefix}${{{variable}}}"),
        Harness::OpenCode => format!("{prefix}{{env:{variable}}}"),
        Harness::Codex => variable.to_owned(),
    };
    let value_of = |value: &InputValue| match value {
        InputValue::Fixed(fixed) => fixed.clone(),
        InputValue::FromEnv { prefix, variable } => reference(prefix, variable),
    };
    let object = |pairs: &[(String, InputValue)]| -> Map<String, Value> {
        pairs
            .iter()
            .map(|(name, value)| (name.clone(), Value::from(value_of(value))))
            .collect()
    };
    match (&candidate.runs, harness) {
        (
            Runs::Package {
                program, args: a, ..
            },
            Harness::ClaudeCode,
        ) => {
            let mut def = json!({ "type": "stdio", "command": program, "args": a });
            if !candidate.env.is_empty() {
                def["env"] = Value::Object(object(&candidate.env));
            }
            def
        }
        (
            Runs::Package {
                program, args: a, ..
            },
            Harness::Codex,
        ) => {
            let mut def = json!({ "command": program, "args": a });
            let fixed: Map<String, Value> = candidate
                .env
                .iter()
                .filter_map(|(name, value)| match value {
                    InputValue::Fixed(fixed) => Some((name.clone(), Value::from(fixed.clone()))),
                    InputValue::FromEnv { .. } => None,
                })
                .collect();
            if !fixed.is_empty() {
                def["env"] = Value::Object(fixed);
            }
            let passed: Vec<Value> = candidate.variables().into_iter().map(Value::from).collect();
            if !passed.is_empty() {
                def["env_vars"] = Value::Array(passed);
            }
            def["enabled"] = Value::Bool(on);
            def
        }
        (
            Runs::Package {
                program, args: a, ..
            },
            Harness::OpenCode,
        ) => {
            let mut command = vec![Value::from(*program)];
            command.extend(a.iter().cloned().map(Value::from));
            let mut def = json!({ "type": "local", "command": command });
            if !candidate.env.is_empty() {
                def["environment"] = Value::Object(object(&candidate.env));
            }
            if !on {
                def["disabled"] = Value::Bool(true);
            }
            def
        }
        (Runs::Remote { sse, url, headers }, Harness::ClaudeCode) => {
            let mut def = json!({ "type": if *sse { "sse" } else { "http" }, "url": url });
            if !headers.is_empty() {
                def["headers"] = Value::Object(object(headers));
            }
            def
        }
        (Runs::Remote { url, headers, .. }, Harness::Codex) => {
            let mut def = json!({ "url": url });
            for (name, value) in headers {
                match codex_header(name, value) {
                    Some(("bearer_token_env_var", variable)) => {
                        def["bearer_token_env_var"] = variable;
                    }
                    Some((table, value)) => {
                        if def.get(table).is_none() {
                            def[table] = json!({});
                        }
                        def[table][name] = value;
                    }
                    None => {}
                }
            }
            def["enabled"] = Value::Bool(on);
            def
        }
        (Runs::Remote { url, headers, .. }, Harness::OpenCode) => {
            let mut def = json!({ "type": "remote", "url": url });
            if !headers.is_empty() {
                def["headers"] = Value::Object(object(headers));
            }
            if !on {
                def["disabled"] = Value::Bool(true);
            }
            def
        }
    }
}

impl Iskillo {
    /// Plans installing the MCP Server `copy`'s `server.json` describes (see
    /// the module docs), as `choices` says.
    pub(crate) fn plan_mcp_install(
        &self,
        copy: &CheckedCopy,
        choices: &InstallChoices,
        at: String,
    ) -> Result<InstallPlan, InstallError> {
        let report = copy.report();
        // What was checked, not what's there now (ADR 0005).
        let checked = copy.hash_of("").ok_or(InstallError::CopyChanged)?;
        if crate::folders::tree_hash(copy.path()).ok().as_deref() != Some(checked) {
            return Err(InstallError::CopyChanged);
        }
        let candidate = candidate(copy)?.ok_or(InstallError::NoSkill)?;
        if let Some(asked) = &choices.mcp_server
            && *asked != candidate.name
        {
            return Err(InstallError::UnknownSkill(asked.clone()));
        }
        let name = candidate.name.clone();
        let project = match &choices.project {
            None => None,
            Some(folder) if folder.is_dir() => Some(self.project_folder_of(folder)),
            Some(folder) => {
                return Err(InstallError::ProjectNotFound(folder.display().to_string()));
            }
        };
        let high_risk = high_risk(report);
        let kept_off_for_risk = choices.turn_on && high_risk && !choices.risk_acknowledged;
        let turn_on = choices.turn_on && !kept_off_for_risk;
        let on_machine = self.inventory(Scope::Global).harnesses;
        let in_project = project.is_some();
        let loads = |h: Harness| candidate.loads_in(h);
        let picked = crate::install::resolve_for(
            &on_machine,
            &choices.harnesses,
            loads,
            |h| sharing_choices(h, in_project),
            |h| default_picked(h, in_project, turn_on),
        )?;
        // Claude Code has no off switch for a server used everywhere.
        if !turn_on && !in_project && picked.iter().any(|c| c.harness == Harness::ClaudeCode) {
            return Err(InstallError::NoOffSwitch {
                harness: Harness::ClaudeCode,
            });
        }

        // A server by that name the Harness already has here, wherever it's
        // defined (the user's, a Project's, a Plugin's, the organization's,
        // OpenCode's older shape): a new one would replace it or share its
        // off switch, changing an Item this install isn't about.
        let scope = match &project {
            Some(project) => Scope::Project(project.path.clone()),
            None => Scope::Global,
        };
        let here = self.inventory(scope);
        for choice in &picked {
            let existing = here
                .mcp_servers
                .iter()
                .flat_map(|group| &group.items)
                .filter(|server| server.name == name)
                .find_map(|server| server.entry(choice.harness));
            if let Some(entry) = existing {
                return Err(InstallError::AlreadyInHarness {
                    name,
                    harness: choice.harness,
                    at: entry.defined_in.clone().unwrap_or_else(|| {
                        self.shown(join(self.home(), crate::mcp::CLAUDE_STATE_FILE))
                    }),
                });
            }
        }

        let mut planned = Planned::new(name.clone(), ItemKind::McpServer);
        let mut targets = Vec::new();
        let mut outcome = InstallOutcome {
            project: project.as_ref().map(|p| project_name(&p.path)),
            gets_it: Vec::new(),
            everywhere_in: Vec::new(),
            starts_on: turn_on,
            kept_off_for_risk,
            turned_off_in: Vec::new(),
            shared_settings: 0,
        };
        for &harness in &on_machine {
            let choice = picked.iter().find(|c| c.harness == harness).copied();
            let mut notes = Vec::new();
            if !loads(harness) {
                notes.push(TargetNote::CantLoad);
            } else if harness == Harness::ClaudeCode && !in_project {
                notes.push(TargetNote::NoOffSwitch);
            } else if in_project && harness != Harness::ClaudeCode {
                notes.push(TargetNote::NoJustMe);
            }
            targets.push(InstallTarget {
                harness,
                ticked: choice.is_some(),
                sharing: choice.and_then(|c| c.sharing),
                sharing_choices: sharing_choices(harness, in_project),
                reads_library: false,
                notes,
            });
            let Some(choice) = choice else { continue };
            outcome.gets_it.push(harness);
            let def = definition(&candidate, harness, turn_on);
            let project_path = project.as_ref().map(|p| p.path.as_path());
            let edited = self.mcp_definition(harness, &name, def, project_path, turn_on)?;
            let sharing = choice.sharing;
            for mut edited in edited {
                edited.sharing = sharing;
                planned.edited_as(
                    self,
                    Some(harness),
                    Change::AddItem { item: name.clone() },
                    project.clone(),
                    edited,
                )?;
            }
        }
        outcome.shared_settings = planned.shared_files();
        let mut plan = planned.finish()?;
        let conflicts = self.others_changed(&plan.files, project.as_ref().map(|p| &*p.path), &[]);
        if !conflicts.is_empty() {
            return Err(InstallError::WouldChangeOthers {
                skill: name,
                conflicts,
                targets,
            });
        }
        let variables = candidate.variables();
        let needs_setup = variables
            .iter()
            .map(|variable| NeedsSetup {
                variable: variable.clone(),
                harnesses: outcome.gets_it.clone(),
            })
            .collect();
        plan.summary = crate::install::summary_of(&name, &outcome, &variables);
        let item_id = match &project {
            Some(_) if picked.iter().any(|c| c.harness == Harness::ClaudeCode) => {
                format!("project:just-me/{name}")
            }
            Some(_) => format!("project:shared/{name}"),
            None => format!("settings/{name}"),
        };
        Ok(InstallPlan {
            kind: ItemKind::McpServer,
            choices: InstallChoices {
                skill: None,
                plugin: None,
                mcp_server: Some(name.clone()),
                project: project.as_ref().map(|p| p.path.clone()),
                harnesses: Some(picked),
                turn_on,
                risk_acknowledged: choices.risk_acknowledged,
            },
            skill: name,
            item_id,
            targets,
            outcome,
            plan,
            high_risk,
            at,
            needs_setup,
            version: candidate.version(),
        })
    }

    /// The edits that add the server `name`, defined as `def`, to
    /// `harness`'s settings: everywhere, or in `project`. Refused when that
    /// file already defines a server by that name.
    fn mcp_definition(
        &self,
        harness: Harness,
        name: &str,
        def: Value,
        project: Option<&Path>,
        on: bool,
    ) -> Result<Vec<Edited>, InstallError> {
        let home = self.home();
        let (file, format, path) = match (harness, project) {
            (Harness::ClaudeCode, None) => (
                self.shown(join(home, crate::mcp::CLAUDE_STATE_FILE)),
                Format::Json,
                vec!["mcpServers".to_owned()],
            ),
            (Harness::ClaudeCode, Some(project)) => {
                let file = self.shown(join(home, crate::mcp::CLAUDE_STATE_FILE));
                let edited = Edited::open(file.clone(), Format::Json, Some(Sharing::JustMe))?;
                let key = claude_code_project_key(&edited.doc.text(), project, self.platform());
                (
                    file,
                    Format::Json,
                    vec!["projects".to_owned(), key, "mcpServers".to_owned()],
                )
            }
            (Harness::Codex, None) => (
                self.shown(
                    self.homes()
                        .join(description(Harness::Codex).skill_switches),
                ),
                Format::Toml,
                vec!["mcp_servers".to_owned()],
            ),
            (Harness::Codex, Some(project)) => (
                self.shown(crate::detect::in_folder(project, ".codex/config.toml")),
                Format::Toml,
                vec!["mcp_servers".to_owned()],
            ),
            (Harness::OpenCode, None) => (
                opencode::settings_file(&self.homes()),
                Format::Jsonc,
                vec!["mcp".to_owned(), "servers".to_owned()],
            ),
            (Harness::OpenCode, Some(project)) => (
                opencode::project_settings_file(home, project),
                Format::Jsonc,
                vec!["mcp".to_owned(), "servers".to_owned()],
            ),
        };
        let mut edited = Edited::open(file, format, None)?;
        let unreadable = crate::turn::unreadable(&edited.file);
        let mut key = path.clone();
        key.push(name.to_owned());
        if edited.doc.get(&key).is_some() {
            return Err(InstallError::AlreadyInHarness {
                name: name.to_owned(),
                harness,
                at: edited.file.clone(),
            });
        }
        // TOML: one key at a time, so the server gets a table of its own
        // (`[mcp_servers.<name>]`), as Codex writes it.
        let parts: Vec<(Vec<String>, Value)> = match (format, def) {
            (Format::Toml, Value::Object(keys)) => keys
                .into_iter()
                .map(|(k, v)| {
                    let mut at = key.clone();
                    at.push(k);
                    (at, v)
                })
                .collect(),
            (_, def) => vec![(key.clone(), def)],
        };
        for (at, value) in parts {
            if let Some(edit) = edited.doc.set(&at, Some(value)).map_err(&unreadable)? {
                edited.edits.push(edit);
            }
        }
        // Kept off in a Project: that Project's own off switch.
        if let (Harness::ClaudeCode, Some(_), false) = (harness, project, on) {
            let mut list = path[..2].to_vec();
            list.push(crate::mcp::CLAUDE_DISABLED.to_owned());
            let edit = edited
                .doc
                .push_element(&list, Value::from(name))
                .map_err(&unreadable)?;
            edited.edits.push(edit);
        }
        Ok(vec![edited])
    }
}

/// How `harness` can save an MCP Server in a Project: Claude Code Just me
/// (its local servers), Codex and OpenCode Shared via git (the Project's own
/// settings, which teammates get).
fn sharing_choices(harness: Harness, in_project: bool) -> Vec<Sharing> {
    match (harness, in_project) {
        (_, false) => Vec::new(),
        (Harness::ClaudeCode, true) => vec![Sharing::JustMe],
        (_, true) => vec![Sharing::SharedViaGit],
    }
}

/// Whether `harness` is picked when nothing was asked: every one that can
/// run it everywhere (Claude Code only when it starts on); in a Project,
/// Claude Code only (the others would share it with the team).
fn default_picked(harness: Harness, in_project: bool, turn_on: bool) -> bool {
    match (harness, in_project) {
        (Harness::ClaudeCode, false) => turn_on,
        (Harness::ClaudeCode, true) => true,
        (_, in_project) => !in_project,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_one_exact_version_counts_as_pinned() {
        for exact in ["1.4.2", "0.1.0-beta.1", "2.0.0+build.5", "1.2.3-rc1"] {
            assert!(is_exact_version("npm", exact), "{exact}");
        }
        // npm reads these as ranges.
        for range in ["10", "1.2", "1.2.3rc1", "01.2.3", "1.2.3-", "1.2.3.4"] {
            assert!(!is_exact_version("npm", range), "{range}");
        }
        for exact in ["1.4.2", "1.2", "10", "1.2.3rc1"] {
            assert!(is_exact_version("pypi", exact), "{exact}");
        }
        for loose in [
            "latest", "^1.2.3", "~1.2", ">=1.0", "1.x", "1.*", "", "1.2.", "v1.2.3", "1 - 2",
            "1.2.3||2", "1..2", "*",
        ] {
            assert!(!is_exact_version("npm", loose), "{loose}");
            assert!(!is_exact_version("pypi", loose), "{loose}");
        }
    }

    #[test]
    fn a_secret_the_file_gives_is_still_read_from_the_environment() {
        let input = json!({ "name": "API_KEY", "isSecret": true, "value": "sk-not-written" });
        assert_eq!(
            input_value(&input, "API_KEY").ok().flatten(),
            Some(InputValue::FromEnv {
                prefix: String::new(),
                variable: "API_KEY".into()
            })
        );
    }
}
