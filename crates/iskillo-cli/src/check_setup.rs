//! `iskillo check-setup`: Check my setup as readable text, most severe
//! first, with paths as secondary lines under each Finding.

use iskillo_core::{SetupCheck, SetupFinding, SetupFindingKind, SetupLocation};
use std::io::{self, Write};

/// Width of the `[High risk]` column, so text lines up.
const LABEL_WIDTH: usize = 13;

pub(crate) fn render(out: &mut dyn Write, check: &SetupCheck) -> io::Result<()> {
    let count = check.findings.len();
    writeln!(
        out,
        "Check my setup: {} in {} installed {} checked. Read only; nothing changed.",
        match count {
            0 => "nothing to look at".to_owned(),
            1 => "1 finding".to_owned(),
            n => format!("{n} findings"),
        },
        check.items_checked,
        if check.items_checked == 1 {
            "item"
        } else {
            "items"
        },
    )?;
    for finding in &check.findings {
        writeln!(out)?;
        self::finding(out, finding)?;
    }
    Ok(())
}

fn finding(out: &mut dyn Write, finding: &SetupFinding) -> io::Result<()> {
    let label = format!("[{}]", finding.severity.label());
    writeln!(out, "{label:<LABEL_WIDTH$}{}", finding.title)?;
    let indent = " ".repeat(LABEL_WIDTH);
    let mut secondary = Vec::new();
    match (&finding.item, &finding.location) {
        (Some(item), Some(location)) => {
            secondary.push(format!("{} · {}", item.name, place(location)))
        }
        (None, Some(location)) => secondary.push(place(location)),
        (Some(item), None) => secondary.push(item.name.clone()),
        (None, None) => {}
    }
    match &finding.kind {
        SetupFindingKind::LeftoverFolder { folder, .. }
        | SetupFindingKind::NotChecked { folder } => secondary.push(folder.shown.clone()),
        SetupFindingKind::DanglingLink { link, .. } => secondary.push(link.shown.clone()),
        SetupFindingKind::Mismatch { skills, .. } | SetupFindingKind::SeenTwice { skills, .. } => {
            secondary.push(first_few(skills))
        }
        _ => {}
    }
    for location in &finding.also_in {
        secondary.push(format!("also {}", place(location)));
    }
    for line in secondary {
        writeln!(out, "{indent}{line}")?;
    }
    writeln!(out, "{indent}{}", finding.explanation)?;
    if let Some(fix) = &finding.fix {
        writeln!(
            out,
            "{indent}Fix offered: {} ({}) In the app; nothing changes until you choose it.",
            fix.label, fix.outcome
        )?;
    }
    Ok(())
}

/// Up to eight names, then how many more (`--json` has them all).
fn first_few(names: &[String]) -> String {
    const SHOWN: usize = 8;
    if names.len() <= SHOWN {
        return names.join(", ");
    }
    format!(
        "{} and {} more",
        names[..SHOWN].join(", "),
        names.len() - SHOWN
    )
}

fn place(location: &SetupLocation) -> String {
    match location.line {
        Some(line) => format!("{}:{line}", location.file.shown),
        None => location.file.shown.clone(),
    }
}
