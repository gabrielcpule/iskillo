//! Building fake homes piece by piece.

use iskillo_testkit::{FakeHome, LinkTarget};
use std::fs;

#[test]
fn a_built_home_holds_only_the_pieces_asked_for() {
    let home = FakeHome::builder().claude_code().library().build();

    assert!(home.join(".claude/settings.json").is_file());
    assert!(home.join(".agents/.skill-lock.json").is_file());
    assert!(!home.join(".codex").exists(), "no Codex");
    assert!(!home.join(".config/opencode").exists(), "no OpenCode");
    assert!(!home.join(".orchestra").exists(), "no Orchestra");
    assert!(!home.join("code").exists(), "no Projects");
}

#[test]
fn an_empty_home_is_an_empty_folder() {
    let home = FakeHome::empty();

    assert!(home.path().is_dir());
    assert_eq!(fs::read_dir(home.path()).unwrap().count(), 0);
}

#[test]
fn the_home_is_removed_when_dropped() {
    let home = FakeHome::machine();
    let path = home.path().to_path_buf();

    drop(home);

    assert!(!path.exists());
}

#[test]
fn path_placeholders_become_absolute_paths_escaped_for_json_and_toml() {
    let home = FakeHome::empty();

    let rendered = home.render(r#"{"at": "{{path:code/a b}}", "home": "{{path:}}"}"#);
    let value: serde_json::Value = serde_json::from_str(&rendered).expect("still valid JSON");

    assert_eq!(value["at"], home.join("code/a b").display().to_string());
    assert_eq!(value["home"], home.path().display().to_string());
    let toml: toml::Table = toml::from_str(&home.render(r#"at = "{{path:x}}""#)).unwrap();
    assert_eq!(
        toml["at"].as_str(),
        Some(home.join("x").display().to_string().as_str())
    );
}

#[test]
fn raw_placeholders_become_plain_absolute_paths() {
    let home = FakeHome::empty();

    assert_eq!(
        home.render("gitdir: {{raw:repo/.git}}\n"),
        format!("gitdir: {}\n", home.join("repo/.git").display())
    );
}

#[test]
fn tests_can_add_their_own_files_and_links() {
    let home = FakeHome::empty();

    home.write("store/my-skill/SKILL.md", "---\nname: my-skill\n---\n");
    let relative = home.link_dir("a/my-skill", LinkTarget::Relative("../store/my-skill"));
    let absolute = home.link_dir("b/my-skill", LinkTarget::InHome("store/my-skill"));

    for link in [relative, absolute] {
        assert!(iskillo_testkit::is_link(&link));
        assert!(link.join("SKILL.md").is_file());
    }
}

#[test]
fn a_dangling_link_is_still_a_link() {
    let home = FakeHome::empty();

    let link = home.link_dir("skills/gone", LinkTarget::InHome("store/gone"));

    assert!(iskillo_testkit::is_link(&link));
    assert!(!link.join("SKILL.md").exists());
}
