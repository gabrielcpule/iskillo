//! `iskillo search <query>`: one search across every catalog, readably or as
//! JSON. Driven in-process over canned catalog answers; nothing reaches the
//! network.

use iskillo_core::Environment;
use iskillo_core::stand_in::CannedSources;
use iskillo_testkit::FakeHome;
use iskillo_testkit::catalogs;

fn iskillo(args: &[&str], sources: CannedSources) -> (i32, String, String) {
    let home = FakeHome::empty();
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = iskillo_cli::run(
        std::iter::once("iskillo").chain(args.iter().copied()),
        || {
            Ok(Environment {
                sources: Box::new(sources),
                ..Environment::stand_in(home.path())
            })
        },
        &mut stdout,
        &mut stderr,
    );
    (
        code,
        String::from_utf8(stdout).unwrap(),
        String::from_utf8(stderr).unwrap(),
    )
}

#[test]
fn search_lists_each_result_with_its_type_source_and_what_its_check_fetches() {
    let (code, out, err) = iskillo(
        &["search", catalogs::QUERY],
        CannedSources::new().answer_all(catalogs::answers()),
    );

    assert_eq!(code, 0, "{err}");
    for expected in [
        "pdf-tools  [skill]  skills.sh, brightline-labs/agent-skills, 18400 installs",
        "check: https://github.com/brightline-labs/agent-skills",
        "PDF Reader  [MCP server]  MCP Registry, io.github.acme-labs/pdf-reader",
        "Claude Code: works, Codex: doesn't work, OpenCode: doesn't work",
        "pdf-studio  [plugin]  Claude Code marketplace claude-plugins-official",
        "Claude Code: works, Codex: not checked, OpenCode: doesn't work",
        "not on GitHub, so it can't be checked yet",
    ] {
        assert!(out.contains(expected), "missing {expected:?} in:\n{out}");
    }
}

#[test]
fn search_names_a_catalog_that_failed_and_still_lists_the_others() {
    let (code, out, _) = iskillo(
        &["search", catalogs::QUERY],
        CannedSources::new().answer(catalogs::MCP_REGISTRY, catalogs::MCP_REGISTRY_ANSWER),
    );

    assert_eq!(code, 0);
    assert!(out.contains("Couldn't search skills.sh:"), "{out}");
    assert!(out.contains("PDF Reader"), "{out}");
}

#[test]
fn search_prints_a_github_link_back_for_check() {
    let (code, out, _) = iskillo(
        &["search", "https://github.com/acme/tools"],
        CannedSources::new(),
    );

    assert_eq!(code, 0);
    assert!(
        out.contains("iskillo check https://github.com/acme/tools"),
        "{out}"
    );
}

#[test]
fn search_says_an_address_off_github_cant_be_checked_and_asks_nobody() {
    let sources = CannedSources::new();
    let (code, out, _) = iskillo(
        &["search", "git@gitlab.example.com:team/secret.git"],
        sources.clone(),
    );

    assert_eq!(code, 0);
    assert!(out.contains("can't be checked yet"), "{out}");
    assert!(!out.contains("secret"), "{out}");
    assert!(sources.requested().is_empty());
}

#[test]
fn search_never_echoes_what_follows_a_github_link() {
    let (code, out, _) = iskillo(
        &["search", "https://github.com/acme/tools?token=abc"],
        CannedSources::new(),
    );

    assert_eq!(code, 0);
    assert!(
        out.contains("iskillo check https://github.com/acme/tools`"),
        "{out}"
    );
    assert!(!out.contains("token"), "{out}");
}

#[test]
fn search_json_is_the_core_results() {
    let (code, out, err) = iskillo(
        &["search", catalogs::QUERY, "--json"],
        CannedSources::new().answer_all(catalogs::answers()),
    );

    assert_eq!(code, 0, "{err}");
    let json: serde_json::Value = serde_json::from_str(&out).expect("JSON");
    assert_eq!(json["query"], "pdf");
    assert_eq!(json["results"][0]["kind"], "skill");
    assert_eq!(json["results"][0]["check"]["kind"], "link");
}
