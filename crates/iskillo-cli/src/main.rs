//! `iskillo`: the developer command line. See [`iskillo_cli::run`].

use iskillo_core::Environment;

fn main() {
    let code = iskillo_cli::run(
        std::env::args_os(),
        Environment::for_this_machine,
        &mut std::io::stdout(),
        &mut std::io::stderr(),
    );
    std::process::exit(code);
}
