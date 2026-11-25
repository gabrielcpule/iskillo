//! `iskillo`: the developer command line. Each subcommand is a thin wrapper
//! over `iskillo-core`'s facade; no domain logic lives here.
//!
//! [`run`] is the whole program, with the environment and output streams
//! passed in, so tests can drive it over the core's stand-ins.

mod list;
mod render;
mod tools;

use clap::{Parser, Subcommand};
use iskillo_core::{Environment, Error, Iskillo, Scope};
use std::ffi::OsString;
use std::io::Write;

#[derive(Parser)]
#[command(name = "iskillo", version = iskillo_core::VERSION, about)]
struct Cli {
    #[command(subcommand)]
    command: Option<Command>,
}

#[derive(Subcommand)]
enum Command {
    /// Run a Safety Check on a GitHub repository: fetch the exact commit it
    /// points to and report what's inside, what it can do and any warning
    /// signs. Installs nothing and runs nothing.
    Check {
        /// A GitHub link, such as https://github.com/owner/repo or
        /// https://github.com/owner/repo/tree/main/skills/name
        url: String,
        /// Print the full Safety Report as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the Skills each AI tool loads everywhere, grouped by where they
    /// came from, with whether each is on. Reads only; changes nothing.
    List {
        /// Print the inventory as JSON.
        #[arg(long)]
        json: bool,
    },
    /// List the AI tools on this computer: each one's version and where its
    /// settings live, or how to install it. Reads only; changes nothing.
    Tools,
}

/// Runs the command line `args` (program name first) and returns the exit
/// code: 0 when it worked, 1 when the operation failed, 2 for a usage error.
/// The environment is only opened for subcommands that need it.
pub fn run<I, T>(
    args: I,
    environment: impl FnOnce() -> Result<Environment, Error>,
    out: &mut dyn Write,
    err: &mut dyn Write,
) -> i32
where
    I: IntoIterator<Item = T>,
    T: Into<OsString> + Clone,
{
    let cli = match Cli::try_parse_from(args) {
        Ok(cli) => cli,
        Err(e) => {
            let stream: &mut dyn Write = if e.use_stderr() { err } else { out };
            let _ = write!(stream, "{}", e.render());
            return e.exit_code();
        }
    };
    let Some(command) = cli.command else {
        let _ = writeln!(
            out,
            "iskillo {}: try `iskillo check <url>` or `iskillo --help`.",
            iskillo_core::VERSION
        );
        return 0;
    };
    let iskillo = match environment().and_then(Iskillo::new) {
        Ok(iskillo) => iskillo,
        Err(e) => {
            let _ = writeln!(err, "iskillo: {e}");
            return 1;
        }
    };
    match command {
        Command::List { json } => {
            let inventory = iskillo.inventory(Scope::Global);
            let written = if json {
                serde_json::to_string_pretty(&inventory)
                    .map_err(std::io::Error::other)
                    .and_then(|text| writeln!(out, "{text}"))
            } else {
                list::render(out, &inventory)
            };
            match written {
                Ok(()) => 0,
                Err(e) => {
                    let _ = writeln!(err, "iskillo: {e}");
                    1
                }
            }
        }
        Command::Tools => match tools::render(out, &iskillo.detect_harnesses()) {
            Ok(()) => 0,
            Err(e) => {
                let _ = writeln!(err, "iskillo: {e}");
                1
            }
        },
        Command::Check { url, json } => match iskillo.check_source(&url) {
            Ok(check) => {
                let written = if json {
                    serde_json::to_string_pretty(&check.report)
                        .map_err(std::io::Error::other)
                        .and_then(|text| writeln!(out, "{text}"))
                } else {
                    render::report(out, &check.report)
                };
                match written {
                    Ok(()) => 0,
                    Err(e) => {
                        let _ = writeln!(err, "iskillo: {e}");
                        1
                    }
                }
            }
            Err(e) => {
                let _ = writeln!(err, "iskillo: {e}");
                1
            }
        },
    }
}
