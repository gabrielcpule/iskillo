//! End-to-end: `iskillo tools` lists the AI tools found in a home folder.
//!
//! The binary runs real processes for versions, so `PATH` points at a folder
//! holding only a fake `claude` (on Unix): no real Harness ever runs.

use iskillo_testkit::FakeHome;
use std::path::MAIN_SEPARATOR as SEP;
use std::process::Command;

fn tools(home: &FakeHome) -> String {
    let output = Command::new(env!("CARGO_BIN_EXE_iskillo"))
        .arg("--home")
        .arg(home.path())
        .arg("tools")
        .env("PATH", home.join("fake-bin"))
        .output()
        .expect("the iskillo binary runs");
    assert!(
        output.status.success(),
        "exit status: {}\nstderr: {}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout).expect("utf-8 output")
}

fn line_with<'a>(stdout: &'a str, text: &str) -> &'a str {
    stdout
        .lines()
        .find(|line| line.contains(text))
        .unwrap_or_else(|| panic!("no line with {text:?} in:\n{stdout}"))
}

#[cfg(unix)]
fn fake_claude(home: &FakeHome) {
    use std::os::unix::fs::PermissionsExt;
    let script = home.write(
        "fake-bin/claude",
        "#!/bin/sh\necho '2.0.14 (Claude Code)'\n",
    );
    std::fs::set_permissions(&script, std::fs::Permissions::from_mode(0o755)).unwrap();
}

#[test]
fn lists_each_ai_tool_with_its_version_config_location_or_install_link() {
    let home = FakeHome::builder().claude_code().codex().build();
    home.write(".kiro/settings/mcp.json", "{}\n");
    #[cfg(unix)]
    fake_claude(&home);

    let stdout = tools(&home);

    let claude = line_with(&stdout, "Claude Code");
    assert!(
        claude.contains(&format!("~{SEP}.claude, ~{SEP}.claude.json")),
        "{claude}"
    );
    #[cfg(unix)]
    assert!(claude.contains("2.0.14"), "{claude}");

    let codex = line_with(&stdout, "Codex");
    assert!(codex.contains("version unknown"), "{codex}");
    assert!(
        codex.contains(&format!("~{SEP}.codex{SEP}config.toml")),
        "{codex}"
    );

    let opencode = line_with(&stdout, "OpenCode");
    assert!(opencode.contains("not installed"), "{opencode}");
    assert!(opencode.contains("https://opencode.ai/docs/"), "{opencode}");

    assert!(stdout.contains("Not supported yet"), "{stdout}");
    let kiro = line_with(&stdout, "Kiro");
    assert!(kiro.contains(&format!("~{SEP}.kiro")), "{kiro}");
}

#[test]
fn a_home_folder_that_does_not_exist_is_an_error() {
    let home = FakeHome::empty();

    let output = Command::new(env!("CARGO_BIN_EXE_iskillo"))
        .arg("--home")
        .arg(home.join("nobody"))
        .arg("tools")
        .output()
        .expect("the iskillo binary runs");

    assert!(!output.status.success());
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(stderr.contains("home folder not found"), "{stderr}");
}
