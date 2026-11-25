//! The parts of the report a person reads first: the verdict, "What it can
//! do once it's on", and what was checked.

use super::report::{Capability, Finding, Inventory, McpTransport, Rating, Severity, Verdict};
use super::rules::{RuleSet, render};
use std::collections::BTreeMap;

/// What every Safety Check looks at, for "Checked: ...".
const CHECKED: &[&str] = &[
    "scripts",
    "hooks",
    "network calls",
    "hidden instructions",
    "source",
];

pub(crate) fn checked() -> Vec<String> {
    CHECKED.iter().map(|s| s.to_string()).collect()
}

/// "What it can do": one line per capability a Finding describes (rated by
/// its Findings), then what the Inventory adds (Expected).
pub(crate) fn can_do(
    rules: &RuleSet,
    findings: &[(Finding, BTreeMap<&'static str, String>)],
    inventory: &Inventory,
) -> Vec<Capability> {
    let mut lines: Vec<Capability> = Vec::new();
    for (finding, vars) in findings {
        let Some(template) = rules.copy(&finding.behaviour).and_then(|c| c.can_do) else {
            continue;
        };
        let text = render(template, vars);
        match lines.iter_mut().find(|line| line.text == text) {
            Some(line) => {
                line.findings.push(finding.id.clone());
                line.rating = line.rating.max_with(finding.severity);
            }
            None => lines.push(Capability {
                text,
                rating: Rating::Severity(finding.severity),
                findings: vec![finding.id.clone()],
            }),
        }
    }
    let mut expected: Vec<String> = Vec::new();
    for server in &inventory.mcp_servers {
        expected.push(match (&server.transport, &server.command, &server.url) {
            (McpTransport::Stdio, Some(command), _) => {
                format!("Run `{command}` on your computer as an MCP server")
            }
            (_, _, Some(url)) => format!("Connect your AI tool to the MCP server at {url}"),
            _ => format!("Add the MCP server {}", server.name),
        });
    }
    match inventory.skills.as_slice() {
        [] => {}
        [skill] => expected.push(format!(
            "Add instructions your AI tool can load: {}",
            skill.name
        )),
        skills => expected.push(format!("Add {} skills your AI tool can load", skills.len())),
    }
    match inventory.scripts.len() {
        0 => {}
        1 => expected.push("Include 1 script your AI tool can run".to_string()),
        n => expected.push(format!("Include {n} scripts your AI tool can run")),
    }
    let runs_something = !inventory.scripts.is_empty()
        || !inventory.hooks.is_empty()
        || !inventory.binaries.is_empty()
        || inventory
            .mcp_servers
            .iter()
            .any(|s| s.transport == McpTransport::Stdio);
    if !runs_something {
        expected.push("Nothing runs on its own: no scripts, hooks or programs".to_string());
    }
    for text in expected {
        if !lines.iter().any(|line| line.text == text) {
            lines.push(Capability {
                text,
                rating: Rating::Expected,
                findings: Vec::new(),
            });
        }
    }
    lines.sort_by_key(|line| std::cmp::Reverse(line.rating.rank()));
    lines
}

impl Rating {
    fn max_with(self, severity: Severity) -> Rating {
        match self {
            Rating::Severity(current) => Rating::Severity(current.max(severity)),
            Rating::Expected => Rating::Severity(severity),
        }
    }

    fn rank(self) -> u8 {
        match self {
            Rating::Severity(severity) => severity as u8 + 1,
            Rating::Expected => 0,
        }
    }
}

/// The headline and the install promise.
pub(crate) fn verdict(findings: &[Finding], inventory: &Inventory) -> Verdict {
    let count = |severity: Severity| findings.iter().filter(|f| f.severity == severity).count();
    let high = count(Severity::HighRisk);
    let check = count(Severity::CheckThis);
    let headline = if high > 0 {
        let first = findings
            .iter()
            .find(|f| f.severity == Severity::HighRisk)
            .map(|f| f.title.as_str())
            .unwrap_or_default();
        format!("{}. {first}.", plural(high, "high-risk finding"))
    } else if check > 0 {
        format!(
            "Nothing high-risk, but {} to check.",
            plural(check, "thing")
        )
    } else {
        "Nothing worrying found.".to_string()
    };
    let install_note = match inventory.scripts.first() {
        Some(script) => format!(
            "Installing won't run {} or anything else in it. It can only run once you turn it on and your AI tool uses it.",
            script.rsplit('/').next().unwrap_or(script)
        ),
        None if !inventory.hooks.is_empty() || !inventory.binaries.is_empty() => {
            "Installing won't run anything in it. It can only run once you turn it on and your AI tool uses it.".to_string()
        }
        None => "Installing only copies these files and writes settings. Nothing in it runs until your AI tool loads it.".to_string(),
    };
    Verdict {
        headline,
        install_note,
    }
}

fn plural(n: usize, noun: &str) -> String {
    if n == 1 {
        format!("1 {noun}")
    } else {
        format!("{n} {noun}s")
    }
}
