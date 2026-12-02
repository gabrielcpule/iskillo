//! Text from a Source, made safe to show. A name with a line break, a
//! terminal code or a direction change in it could make the report look like
//! it says something else, and a very long one could bury it.

use super::report::{Finding, Location, SafetyReport};
use std::borrow::Cow;

/// Names, paths, versions and the like.
const NAME: usize = 300;
/// Titles, commands, descriptions and explanations.
const TEXT: usize = 2_000;

/// Characters that change how what's around them is shown, or aren't seen.
fn is_unsafe(c: char) -> bool {
    c.is_control()
        || matches!(c,
            '\u{AD}' | '\u{61C}' | '\u{180E}' | '\u{200B}' | '\u{200E}' | '\u{200F}'
            | '\u{2028}'..='\u{202E}' | '\u{2060}'..='\u{206F}' | '\u{FEFF}'
            | '\u{FFF9}'..='\u{FFFB}' | '\u{E0000}'..='\u{E0FFF}'
            // Blank letters and marks that show as nothing.
            | '\u{34F}' | '\u{115F}' | '\u{1160}' | '\u{17B4}' | '\u{17B5}'
            | '\u{180B}'..='\u{180F}' | '\u{2800}' | '\u{3164}' | '\u{FE00}'..='\u{FE0F}'
            | '\u{FFA0}')
}

/// Whether a file by this name could be shown as it is.
pub(crate) fn is_plain(name: &str) -> bool {
    !name.contains(is_unsafe)
}

/// `text` on one line, with nothing in it that changes how it's shown, at
/// most `longest` characters.
pub(crate) fn one_line(text: &str, longest: usize) -> String {
    let mut out = String::new();
    let mut left = longest;
    for c in text.chars() {
        let piece: Cow<str> = match c {
            '\n' | '\r' | '\t' => " ".into(),
            c if is_unsafe(c) => format!("[U+{:04X}]", u32::from(c)).into(),
            c => c.to_string().into(),
        };
        let size = piece.chars().count();
        if size > left {
            out.push('…');
            break;
        }
        left -= size;
        out.push_str(&piece);
    }
    out
}

/// A file's text, for reading: lines stay lines, and what can't be seen can.
pub(crate) fn visible(text: String) -> String {
    let hidden = |c: char| is_unsafe(c) && !matches!(c, '\n' | '\r' | '\t');
    if !text.contains(hidden) {
        return text;
    }
    let mut out = String::with_capacity(text.len());
    for (i, c) in text.char_indices() {
        // A byte-order mark is ordinary.
        if hidden(c) && !(i == 0 && c == '\u{FEFF}') {
            out.push_str(&format!("[U+{:04X}]", u32::from(c)));
        } else {
            out.push(c);
        }
    }
    out
}

fn name(text: &mut String) {
    *text = one_line(text, NAME);
}

fn text(value: &mut String) {
    *value = one_line(value, TEXT);
}

pub(crate) fn finding(finding: &mut Finding) {
    name(&mut finding.title);
    text(&mut finding.explanation);
    finding.location.iter_mut().for_each(location);
    finding.also_in.iter_mut().for_each(location);
}

fn location(location: &mut Location) {
    // A path is only looked up as it is: ones that aren't plain are left out
    // of a checked copy, so this changes none of them.
    if !is_plain(&location.file) {
        name(&mut location.file);
    }
    location.snippet.iter_mut().for_each(text);
}

/// Every part of the report that comes from the Source.
pub(crate) fn report(report: &mut SafetyReport) {
    let path = |path: &mut String| {
        if !is_plain(path) {
            name(path);
        }
    };
    text(&mut report.verdict.headline);
    text(&mut report.verdict.install_note);
    for line in &mut report.can_do {
        text(&mut line.text);
    }
    report.findings.iter_mut().for_each(finding);
    for file in &mut report.coverage.not_checked {
        path(&mut file.file);
    }
    report.coverage.left_out.iter_mut().for_each(name);
    let inventory = &mut report.inventory;
    for plugin in &mut inventory.plugins {
        name(&mut plugin.name);
        plugin.version.iter_mut().for_each(name);
        plugin.description.iter_mut().for_each(text);
        path(&mut plugin.manifest);
    }
    for skill in &mut inventory.skills {
        name(&mut skill.name);
        skill.description.iter_mut().for_each(text);
        path(&mut skill.path);
    }
    for server in &mut inventory.mcp_servers {
        name(&mut server.name);
        server.command.iter_mut().for_each(text);
        server.url.iter_mut().for_each(text);
        path(&mut server.file);
    }
    for hook in &mut inventory.hooks {
        name(&mut hook.event);
        hook.matcher.iter_mut().for_each(name);
        text(&mut hook.command);
        path(&mut hook.file);
    }
    inventory.scripts.iter_mut().for_each(path);
    inventory.binaries.iter_mut().for_each(path);
    let source = &mut report.source;
    for field in [
        &mut source.link,
        &mut source.repository,
        &mut source.reference,
        &mut source.commit,
    ] {
        name(field);
    }
    source.subfolder.iter_mut().for_each(path);
    let signals = &mut report.signals;
    for field in [
        &mut signals.repository_created,
        &mut signals.last_change,
        &mut signals.license,
        &mut signals.owner.created,
    ]
    .into_iter()
    .flatten()
    {
        name(field);
    }
    name(&mut signals.owner.login);
    if let Some(super::report::RegistryListing::Listed { name: listed }) = &mut signals.mcp_registry
    {
        name(listed);
    }
    for row in &mut signals.rows {
        name(&mut row.value);
    }
    text(&mut signals.reading);
}
