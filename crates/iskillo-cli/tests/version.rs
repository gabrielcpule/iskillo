//! End-to-end: run the built `iskillo` binary.

use std::process::Command;

#[test]
fn version_flag_prints_the_name_and_version() {
    let output = Command::new(env!("CARGO_BIN_EXE_iskillo"))
        .arg("--version")
        .output()
        .expect("the iskillo binary runs");

    assert!(output.status.success(), "exit status: {}", output.status);
    let stdout = String::from_utf8(output.stdout).expect("utf-8 output");
    assert_eq!(stdout.trim(), "iskillo 0.1.0");
}
