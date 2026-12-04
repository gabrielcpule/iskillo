//! `iskillo bundles`: each tool as one Bundle with its parts, driven
//! in-process over the core's stand-ins against a fake home.

use iskillo_core::Environment;
use iskillo_testkit::{FakeHome, bundles as fixture};

fn bundles(home: &FakeHome, args: &[&str]) -> String {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = iskillo_cli::run(
        ["iskillo", "bundles"].iter().chain(args),
        || {
            Ok(Environment {
                program_folders: vec![home.join(fixture::PATH_FOLDER)],
                ..Environment::stand_in(home.path())
            })
        },
        &mut stdout,
        &mut stderr,
    );
    assert_eq!(code, 0, "{}", String::from_utf8_lossy(&stderr));
    String::from_utf8(stdout).expect("utf-8")
}

#[test]
fn lists_each_bundle_with_its_parts_and_what_iskillo_does_not_manage() {
    let home = fixture::with_bundles();

    let stdout = bundles(&home, &[]);

    assert!(stdout.starts_with("Bundles, everywhere\n"), "{stdout}");
    assert!(stdout.contains("\nRTK (rtk-ai/rtk)\n"), "{stdout}");
    assert!(stdout.contains("  program rtk"), "{stdout}");
    assert!(stdout.contains("managed outside iskillo"), "{stdout}");
    assert!(stdout.contains("\ntokenwise (guessed)\n"), "{stdout}");
    assert!(!stdout.contains("rtk hook claude"), "{stdout}");
}

#[test]
fn prints_json_too() {
    let home = fixture::with_bundles();

    let stdout = bundles(&home, &["--json"]);

    let value: serde_json::Value = serde_json::from_str(&stdout).expect("JSON");
    assert_eq!(value["bundles"][3]["id"], "rtk");
}

#[test]
fn says_when_there_are_none() {
    let home = FakeHome::machine();

    assert!(bundles(&home, &[]).contains("No bundles found."));
}
