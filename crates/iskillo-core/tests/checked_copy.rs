//! The checked copy behind "View all files": its file list, and reading one
//! file read-only, never anything outside the copy.

mod common;

use common::Checker;
use iskillo_core::safety::{FileContents, ReadFileError};
use iskillo_testkit::github::FakeRepo;

fn risky_copy() -> (Checker, iskillo_core::CheckedCopy) {
    let repo = FakeRepo::known_risky();
    let checker = Checker::serving(std::slice::from_ref(&repo));
    let check = checker.check(&repo.link());
    (checker, check.copy)
}

#[test]
fn lists_every_fetched_file_sorted_with_slash_separators() {
    let repo = FakeRepo::known_risky();
    let (_checker, copy) = risky_copy();

    let files = copy.files().expect("lists");

    let mut expected: Vec<String> = repo.files.iter().map(|(path, _)| path.clone()).collect();
    expected.sort();
    assert_eq!(files, expected);
    assert!(files.contains(&"hooks/hooks.json".to_string()));
}

#[test]
fn reads_a_text_file_by_its_path_in_the_copy() {
    let repo = FakeRepo::known_risky();
    let (_checker, copy) = risky_copy();
    let (_, expected) = repo
        .files
        .iter()
        .find(|(path, _)| path == "hooks/hooks.json")
        .expect("the risky repo has hooks");

    let contents = copy.read_file("hooks/hooks.json").expect("reads");

    assert_eq!(
        contents,
        FileContents::Text {
            text: String::from_utf8(expected.clone()).unwrap()
        }
    );
}

#[test]
fn a_compiled_program_is_not_shown_as_text() {
    let repo = FakeRepo::new("someone", "with-binary")
        .file("README.md", "hello\n")
        .bytes("bin/tool", b"\x7fELF\x02\x01\x01\0\0\0\0\0");
    let checker = Checker::serving(std::slice::from_ref(&repo));
    let copy = checker.check(&repo.link()).copy;

    assert_eq!(
        copy.read_file("bin/tool").expect("reads"),
        FileContents::Binary { bytes: 12 }
    );
}

#[test]
fn refuses_any_path_that_leaves_the_copy() {
    // Check only the hooks folder, so the rest of the repository sits right
    // next to the copy: a successful escape would find a real file.
    let repo = FakeRepo::known_risky();
    let checker = Checker::serving(std::slice::from_ref(&repo));
    let copy = checker
        .check(&format!("{}/tree/main/hooks", repo.link()))
        .copy;
    let outside = copy
        .path()
        .parent()
        .unwrap()
        .join(".claude-plugin/plugin.json");
    assert!(outside.is_file());
    assert_eq!(copy.files().unwrap(), ["hooks.json"]);

    for path in [
        "../.claude-plugin/plugin.json",
        "x/../../.claude-plugin/plugin.json",
        "..\\.claude-plugin\\plugin.json",
        "/etc/passwd",
        "\\etc\\passwd",
        "C:/Windows/win.ini",
        "C:\\Windows\\win.ini",
        "C:hooks.json",
        outside.to_str().unwrap(),
        "./hooks.json",
        "hooks.json/",
        "",
    ] {
        assert!(
            matches!(copy.read_file(path), Err(ReadFileError::OutsideCopy(_))),
            "{path:?} should be refused"
        );
    }
}

#[test]
fn a_path_that_isnt_in_the_copy_is_not_found() {
    let (_checker, copy) = risky_copy();

    assert!(matches!(
        copy.read_file("no/such/file.txt"),
        Err(ReadFileError::NotFound(_))
    ));
    assert!(matches!(
        copy.read_file("hooks"),
        Err(ReadFileError::NotFound(_))
    ));
}
