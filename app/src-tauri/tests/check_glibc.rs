//! scripts/check-glibc.sh, the release workflow's glibc floor check (#103).
//! It runs on what the Linux build made; here it runs on this test binary
//! (an ELF file that needs glibc) and on folders and packages made in a
//! temporary folder. Linux only, as in the release; it needs bash and objdump
//! (binutils), and dpkg-deb for the .deb case.
#![cfg(target_os = "linux")]

use iskillo_testkit::FakeHome;
use std::path::{Path, PathBuf};
use std::process::{Command, Output};

const TAURI_DIR: &str = env!("CARGO_MANIFEST_DIR");

fn script() -> PathBuf {
    Path::new(TAURI_DIR).join("../../scripts/check-glibc.sh")
}

fn has(program: &str) -> bool {
    Command::new(program).arg("--version").output().is_ok()
}

/// Whether the tools the script needs are here; on CI they must be.
fn tools_present(tools: &[&str]) -> bool {
    let missing: Vec<&&str> = tools.iter().filter(|tool| !has(tool)).collect();
    if missing.is_empty() {
        return true;
    }
    assert!(
        std::env::var_os("CI").is_none(),
        "CI has {missing:?} (binutils, dpkg)"
    );
    eprintln!("skipped: {missing:?} not installed");
    false
}

fn run(floor: &str, args: &[&Path]) -> Output {
    Command::new("bash")
        .arg(script())
        .arg(floor)
        .args(args)
        .output()
        .expect("bash runs")
}

fn stderr(output: &Output) -> String {
    String::from_utf8_lossy(&output.stderr).into_owned()
}

fn this_binary() -> PathBuf {
    std::env::current_exe().expect("the test binary's path")
}

/// A folder holding one text file and no ELF file.
fn folder_without_elf(temp: &Path) -> PathBuf {
    let dir = temp.join("no-elf");
    std::fs::create_dir_all(dir.join("usr/share/doc")).unwrap();
    std::fs::write(dir.join("usr/share/doc/README"), "text, not ELF\n").unwrap();
    dir
}

#[test]
fn an_elf_file_under_the_floor_passes() {
    if !tools_present(&["objdump"]) {
        return;
    }
    let output = run("99.0", &[&this_binary()]);
    assert!(output.status.success(), "{}", stderr(&output));
}

#[test]
fn an_elf_file_over_the_floor_fails() {
    if !tools_present(&["objdump"]) {
        return;
    }
    let output = run("2.0", &[&this_binary()]);
    assert!(!output.status.success());
    assert!(stderr(&output).contains("newer glibc than 2.0"));
}

#[test]
fn a_folder_with_no_elf_file_fails_even_beside_one_that_has_one() {
    if !tools_present(&["objdump"]) {
        return;
    }
    // A temporary folder, removed when the test ends.
    let temp = FakeHome::empty();
    let empty = folder_without_elf(temp.path());
    let output = run("99.0", &[&this_binary(), &empty]);
    assert!(!output.status.success(), "a folder with no ELF file passed");
    assert!(
        stderr(&output).contains("no-elf"),
        "names the argument: {}",
        stderr(&output)
    );
}

#[test]
fn a_deb_with_no_elf_file_fails_even_beside_one_that_has_one() {
    if !tools_present(&["objdump", "dpkg-deb"]) {
        return;
    }
    // A temporary folder, removed when the test ends.
    let temp = FakeHome::empty();
    let root = folder_without_elf(temp.path());
    std::fs::create_dir_all(root.join("DEBIAN")).unwrap();
    std::fs::write(
        root.join("DEBIAN/control"),
        "Package: no-elf\nVersion: 1.0\nArchitecture: all\nMaintainer: test <test@example.invalid>\nDescription: no ELF inside\n",
    )
    .unwrap();
    let deb = temp.path().join("no-elf.deb");
    let built = Command::new("dpkg-deb")
        .args(["--root-owner-group", "-b"])
        .arg(&root)
        .arg(&deb)
        .output()
        .expect("dpkg-deb runs");
    assert!(built.status.success(), "{}", stderr(&built));

    let output = run("99.0", &[&this_binary(), &deb]);
    assert!(!output.status.success(), "a .deb with no ELF file passed");
    assert!(
        stderr(&output).contains("no-elf.deb"),
        "names the argument: {}",
        stderr(&output)
    );
}
