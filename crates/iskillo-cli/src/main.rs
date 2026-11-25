//! `iskillo`: the developer command line. Each subcommand is a thin wrapper
//! over `iskillo-core`'s facade; no domain logic lives here.

use clap::Parser;

#[derive(Parser)]
#[command(name = "iskillo", version = iskillo_core::VERSION, about)]
struct Cli {}

fn main() {
    Cli::parse();
}
