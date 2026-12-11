//! The Rust `tauri` crate and the UI's `@tauri-apps/api` and `@tauri-apps/cli`
//! packages share major.minor (#103). `tauri build` refuses a mismatch
//! ("Found version mismatched Tauri packages", crates/tauri-cli/src/info/
//! plugins.rs in tauri-apps/tauri), but CI never runs `tauri build`: only
//! the release workflow does, so without this a Dependabot update on one side
//! surfaces only when a release is cut. docs/agents/releasing.md says so.

use std::path::Path;

const TAURI_DIR: &str = env!("CARGO_MANIFEST_DIR");

fn repo_file(path: &str) -> String {
    let path = Path::new(TAURI_DIR).join("../..").join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} exists", path.display()))
}

/// The version Cargo.lock records for a package (the workspace has one).
fn locked_version(lock: &str, name: &str) -> String {
    let header = format!("name = \"{name}\"");
    let mut lines = lock.lines().skip_while(|line| *line != header).skip(1);
    lines
        .next()
        .and_then(|line| line.strip_prefix("version = \""))
        .and_then(|rest| rest.strip_suffix('"'))
        .unwrap_or_else(|| panic!("Cargo.lock has {name} with a version"))
        .to_owned()
}

/// The version package.json asks for a package, without a range operator.
fn npm_version(package: &serde_json::Value, name: &str) -> String {
    let wanted = ["dependencies", "devDependencies"]
        .iter()
        .find_map(|section| package[section][name].as_str())
        .unwrap_or_else(|| panic!("app/ui/package.json depends on {name}"));
    wanted.trim_start_matches(['^', '~', '=']).to_owned()
}

/// "2.13.0" -> "2.13".
fn major_minor(version: &str) -> String {
    let mut parts = version.split('.');
    match (parts.next(), parts.next()) {
        (Some(major), Some(minor)) => format!("{major}.{minor}"),
        _ => panic!("{version} isn't major.minor.patch"),
    }
}

#[test]
fn major_minor_drops_the_patch() {
    assert_eq!(major_minor("2.13.0"), "2.13");
    assert_eq!(major_minor("2.12.7"), "2.12");
}

#[test]
fn the_tauri_crate_and_the_ui_packages_share_major_minor() {
    let lock = repo_file("Cargo.lock");
    let package: serde_json::Value =
        serde_json::from_str(&repo_file("app/ui/package.json")).expect("package.json is JSON");
    let crate_version = locked_version(&lock, "tauri");
    for name in ["@tauri-apps/api", "@tauri-apps/cli"] {
        let npm = npm_version(&package, name);
        assert_eq!(
            major_minor(&crate_version),
            major_minor(&npm),
            "the tauri crate is {crate_version} in Cargo.lock but {name} is {npm}; \
             `tauri build` refuses that, so the release would fail"
        );
    }
}
