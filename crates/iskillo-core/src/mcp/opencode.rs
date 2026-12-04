//! OpenCode's MCP Servers: `mcp.servers.<name>` (and the older `mcp.<name>`)
//! in its global settings files and, in a Project, the Project's files,
//! where a server of the same name replaces the global one whole. The off
//! switch is `"disabled": true` (`"enabled": false` in the older shape); see
//! the module docs of [`crate::mcp`].

use super::{
    Found, McpEntry, McpNotPossible, McpProjectSetting, McpProjectSwitch, McpSource, Paths,
    Protocol, Transport, Unmasked, command_transport, names_of, read_text_in, shown, strings,
    unreadable, url_transport,
};
use crate::inventory::{Problem, State};
use crate::opencode as settings;
use crate::read::Fence;
use crate::{Harness, Sharing, ShownPath};
use serde_json::Value;
use std::path::{Path, PathBuf};

const HARNESS: Harness = Harness::OpenCode;
pub(crate) const MCP: &str = "mcp";
pub(crate) const SERVERS: &str = "servers";
pub(crate) const DISABLED: &str = "disabled";
pub(crate) const ENABLED: &str = "enabled";

/// The two shapes a server can be written in.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shape {
    /// `mcp.servers.<name>`, switched by `disabled`.
    Current,
    /// `mcp.<name>`, switched by `enabled` (deprecated, still read).
    Older,
}

impl Shape {
    /// The key path of a server named `name` in this shape.
    pub(crate) fn path(self, name: &str) -> Vec<String> {
        match self {
            Shape::Current => vec![MCP.to_owned(), SERVERS.to_owned(), name.to_owned()],
            Shape::Older => vec![MCP.to_owned(), name.to_owned()],
        }
    }
}

/// One server definition as found in one file.
#[derive(Debug, Clone)]
pub(crate) struct Definition {
    pub(crate) name: String,
    pub(crate) def: Value,
    pub(crate) shape: Shape,
}

impl Definition {
    pub(crate) fn state(&self) -> State {
        let off = match self.shape {
            Shape::Current => self.def.get(DISABLED).and_then(Value::as_bool) == Some(true),
            Shape::Older => self.def.get(ENABLED).and_then(Value::as_bool) == Some(false),
        };
        if off { State::Off } else { State::On }
    }
}

/// Every server defined in an OpenCode settings document, in both shapes.
/// The older shape's `{ "enabled": … }`-only entries switch a server
/// defined elsewhere and aren't definitions; they're returned in
/// `switches`.
pub(crate) fn definitions(settings: &Value) -> (Vec<Definition>, Vec<(String, bool)>) {
    let mut defs = Vec::new();
    let mut switches = Vec::new();
    let Some(mcp) = settings.get(MCP).and_then(Value::as_object) else {
        return (defs, switches);
    };
    if let Some(servers) = mcp.get(SERVERS).and_then(Value::as_object) {
        for (name, def) in servers {
            if def.is_object() {
                defs.push(Definition {
                    name: name.clone(),
                    def: def.clone(),
                    shape: Shape::Current,
                });
            }
        }
    }
    for (name, def) in mcp {
        if name == SERVERS || name == "timeout" || !def.is_object() {
            continue;
        }
        if def.get("type").is_some() {
            defs.push(Definition {
                name: name.clone(),
                def: def.clone(),
                shape: Shape::Older,
            });
        } else if let Some(enabled) = def.get(ENABLED).and_then(Value::as_bool) {
            switches.push((name.clone(), enabled));
        }
    }
    (defs, switches)
}

/// The servers defined across `files`, read in order (a later file's server
/// replaces an earlier one of the same name), each with the file it's in.
pub(crate) fn merged(
    home: &Path,
    fence: &Fence,
    files: &[PathBuf],
    problems: &mut Vec<Problem>,
) -> Vec<(Definition, PathBuf)> {
    let mut merged: Vec<(Definition, PathBuf)> = Vec::new();
    for file in files {
        let Some(text) = read_text_in(home, fence, file, problems) else {
            continue;
        };
        let doc = match settings::parse(&text) {
            Ok(doc) => doc,
            Err(reason) => {
                if !problems.iter().any(
                    |p| matches!(p, Problem::UnreadableFile { file: f, .. } if f.path == *file),
                ) {
                    problems.push(unreadable(home, file, reason));
                }
                continue;
            }
        };
        let (defs, switches) = definitions(&doc);
        for def in defs {
            merged.retain(|(d, _)| d.name != def.name);
            merged.push((def, file.clone()));
        }
        for (name, enabled) in switches {
            if let Some((def, _)) = merged.iter_mut().find(|(d, _)| d.name == name) {
                match def.shape {
                    Shape::Current => {
                        def.def[DISABLED] = Value::from(!enabled);
                    }
                    Shape::Older => {
                        def.def[ENABLED] = Value::from(enabled);
                    }
                }
            }
        }
    }
    merged
}

pub(super) fn servers(
    paths: &Paths<'_>,
    project: Option<&Path>,
    problems: &mut Vec<Problem>,
) -> Vec<Found> {
    let home = paths.home;
    // The Skills adapter already reports a settings file it can't read.
    let global = merged(
        home,
        &Fence::none(),
        &settings::settings_files(home),
        &mut Vec::new(),
    );
    let entry = |def: &Definition, file: &ShownPath, project| McpEntry {
        harness: HARNESS,
        state: def.state(),
        transport: transport(&def.def),
        unmasked: unmasked(&def.def),
        needs_setup: Vec::new(),
        defined_in: Some(file.clone()),
        managed_by: None,
        not_possible: None,
        project,
    };
    let Some(project) = project else {
        return global
            .iter()
            .map(|(def, file)| Found {
                group_id: "settings".to_owned(),
                source: McpSource::Settings,
                place: None,
                name: def.name.clone(),
                entry: entry(def, &shown(home, file), None),
            })
            .collect();
    };
    let own = merged(
        home,
        &Fence::of(home, project),
        &settings::project_settings_files(project),
        problems,
    );
    let mut found = Vec::new();
    for (def, file) in &global {
        if own.iter().any(|(d, _)| d.name == def.name) {
            continue;
        }
        let reason = McpNotPossible::OpenCodeWouldCopyTheServer;
        let mut entry = entry(
            def,
            &shown(home, file),
            Some(McpProjectSetting {
                everywhere: def.state(),
                set_here: None,
                switch: McpProjectSwitch::NotPossible { reason },
            }),
        );
        entry.not_possible = Some(reason);
        found.push(Found {
            group_id: "settings".to_owned(),
            source: McpSource::Settings,
            place: None,
            name: def.name.clone(),
            entry,
        });
    }
    for (def, file) in &own {
        let set_here = match def.shape {
            Shape::Current => def.def.get(DISABLED).is_some(),
            Shape::Older => def.def.get(ENABLED) == Some(&Value::from(false)),
        };
        found.push(Found {
            group_id: "project:shared".to_owned(),
            source: McpSource::Project {
                sharing: Sharing::SharedViaGit,
            },
            place: None,
            name: def.name.clone(),
            entry: entry(
                def,
                &shown(home, file),
                Some(McpProjectSetting {
                    everywhere: State::On,
                    set_here: set_here.then_some(Sharing::SharedViaGit),
                    switch: McpProjectSwitch::Saves {
                        sharing: Sharing::SharedViaGit,
                        choices: vec![Sharing::SharedViaGit],
                    },
                }),
            ),
        });
    }
    found
}

/// An OpenCode server definition, unmasked, as a `.mcp.json` server object.
fn unmasked(def: &Value) -> Unmasked {
    let mut server = serde_json::Map::new();
    let mut put = |key: &str, value: Option<&Value>| {
        if let Some(value) = value {
            server.insert(key.to_owned(), value.clone());
        }
    };
    match def.get("type").and_then(Value::as_str) {
        Some("remote") => {
            put("type", Some(&Value::from("http")));
            put("url", def.get("url"));
            put("headers", def.get("headers"));
        }
        _ => match def
            .get("command")
            .and_then(Value::as_array)
            .map(Vec::as_slice)
        {
            Some([program, args @ ..]) => {
                put("command", Some(program));
                put("args", Some(&Value::from(args.to_vec())));
                put("env", def.get("environment"));
            }
            _ => put("command", def.get("command")),
        },
    }
    Unmasked::of(server)
}

/// `local`: a `command` array (the program, then its arguments) and an
/// `environment`; `remote`: a `url` (Streamable HTTP) and `headers`.
fn transport(def: &Value) -> Transport {
    match def.get("type").and_then(Value::as_str) {
        Some("remote") => match def.get("url").and_then(Value::as_str) {
            Some(url) => url_transport(url, Protocol::Http, names_of(def.get("headers")), None),
            None => Transport::Unknown,
        },
        _ => {
            let command = strings(def.get("command"));
            match command.split_first() {
                Some((program, args)) => {
                    command_transport(program, args, names_of(def.get("environment")))
                }
                None => Transport::Unknown,
            }
        }
    }
}
