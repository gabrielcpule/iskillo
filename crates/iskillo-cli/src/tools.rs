//! The AI tools `iskillo tools` lists, as readable text.

use iskillo_core::Detection;
use std::io::{self, Write};

/// Each Harness with its version and config locations, or "not installed"
/// with its install link, then the AI tools iskillo doesn't support yet.
pub(crate) fn render(out: &mut dyn Write, detection: &Detection) -> io::Result<()> {
    writeln!(out, "AI tools")?;
    for detected in &detection.harnesses {
        let name = detected.harness.to_string();
        let line = if detected.installed {
            let version = detected.version.as_deref().unwrap_or("version unknown");
            let config: Vec<&str> = detected.config.iter().map(|c| c.shown.as_str()).collect();
            format!("{name:<13} {version:<16} {}", config.join(", "))
        } else {
            format!(
                "{name:<13} {:<16} install it from {}",
                "not installed", detected.install_url
            )
        };
        writeln!(out, "  {}", line.trim_end())?;
    }
    if !detection.unsupported.is_empty() {
        writeln!(out)?;
        writeln!(out, "Not supported yet")?;
        for tool in &detection.unsupported {
            writeln!(out, "  {:<13} {}", tool.name, tool.folder.shown)?;
        }
    }
    Ok(())
}
