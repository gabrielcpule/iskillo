//! `iskillo`: the developer command line. Each subcommand is a thin wrapper
//! over `iskillo-core`'s facade; no domain logic lives here.

use clap::{Parser, Subcommand};
use iskillo_core::{Detection, Environment, Iskillo};
use std::path::PathBuf;
use std::process::ExitCode;

#[derive(Parser)]
#[command(name = "iskillo", version = iskillo_core::VERSION, about)]
struct Cli {
    /// Read this folder as the home folder instead of your own.
    #[arg(long, global = true, value_name = "FOLDER")]
    home: Option<PathBuf>,

    #[command(subcommand)]
    command: Option<Commands>,
}

#[derive(Subcommand)]
enum Commands {
    /// List the AI tools on this computer: version, settings, or how to install.
    Tools,
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let Some(command) = cli.command else {
        return ExitCode::SUCCESS;
    };
    let iskillo = match open(cli.home) {
        Ok(iskillo) => iskillo,
        Err(error) => {
            eprintln!("iskillo: {error}");
            return ExitCode::FAILURE;
        }
    };
    match command {
        Commands::Tools => print!("{}", tools(&iskillo.detect_harnesses())),
    }
    ExitCode::SUCCESS
}

fn open(home: Option<PathBuf>) -> Result<Iskillo, iskillo_core::Error> {
    let mut environment = Environment::for_this_machine()?;
    if let Some(home) = home {
        environment.home = home;
    }
    Iskillo::new(environment)
}

/// The table `iskillo tools` prints.
fn tools(detection: &Detection) -> String {
    let mut out = String::from("AI tools\n");
    for detected in &detection.harnesses {
        let name = detected.harness.to_string();
        let line = if !detected.installed {
            format!(
                "{name:<13} {:<16} install it from {}",
                "not installed", detected.install_url
            )
        } else {
            let version = detected.version.as_deref().unwrap_or("version unknown");
            let config: Vec<&str> = detected.config.iter().map(|l| l.shown.as_str()).collect();
            format!("{name:<13} {version:<16} {}", config.join(", "))
        };
        out.push_str(&format!("  {}\n", line.trim_end()));
    }
    if !detection.unsupported.is_empty() {
        out.push_str("\nNot supported yet\n");
        for tool in &detection.unsupported {
            out.push_str(&format!("  {:<13} {}\n", tool.name, tool.folder.shown));
        }
    }
    out
}
