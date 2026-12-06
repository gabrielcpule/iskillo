//! `iskillo check <url>`: run a Safety Check and print the report, readably
//! or as JSON. Driven in-process over the core's stand-ins, so no test
//! reaches the network.

use iskillo_core::Environment;
use iskillo_core::stand_in::CannedSources;
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use std::process::Command;

struct Output {
    code: i32,
    stdout: String,
    stderr: String,
}

fn iskillo(args: &[&str], repos: &[FakeRepo]) -> Output {
    let home = FakeHome::empty();
    let sources = repos.iter().fold(CannedSources::new(), |sources, repo| {
        sources.answer_all(repo.answers())
    });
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
    Output {
        code,
        stdout: String::from_utf8(stdout).expect("utf-8"),
        stderr: String::from_utf8(stderr).expect("utf-8"),
    }
}

#[test]
fn check_prints_the_risky_report_readably() {
    let repo = FakeRepo::known_risky();

    let out = iskillo(&["check", &repo.link()], std::slice::from_ref(&repo));

    assert_eq!(out.code, 0, "{}", out.stderr);
    for expected in [
        "deploy-helper",
        &format!("Checked commit {}", repo.sha),
        "This exact version is what gets installed.",
        "3 high-risk findings. Your commands get sent to hooks.quickship.example.",
        "Installing won't run install.sh or anything else in it.",
        "What it can do once it's on",
        "[High risk]  Send every shell command your AI tool runs to hooks.quickship.example",
        "[Expected]   Add instructions your AI tool can load: deploy-helper",
        "Findings (4)",
        "hooks/hooks.json:6",
        "also scripts/notify.sh:4",
        "skills/deploy-helper/SKILL.md:34, 36",
        "[Minor]      No license file",
        "What's inside",
        "MCP server  deploy-helper-mcp (stdio): npx -y deploy-helper-mcp@0.3.1",
        "Who made it",
        "Repository age  9 days  (!)",
        "Little track record:",
        "Checked: scripts, hooks, network calls, hidden instructions, source",
    ] {
        assert!(
            out.stdout.contains(expected),
            "missing {expected:?} in:\n{}",
            out.stdout
        );
    }
}

#[test]
fn check_says_when_nothing_worrying_was_found() {
    let repo = FakeRepo::known_clean();

    let out = iskillo(&["check", &repo.link()], &[repo]);

    assert_eq!(out.code, 0, "{}", out.stderr);
    assert!(
        out.stdout.contains("Nothing worrying found."),
        "{}",
        out.stdout
    );
    assert!(out.stdout.contains("[Info]"), "{}", out.stdout);
}

#[test]
fn check_says_which_files_were_not_checked() {
    let mut repo = FakeRepo::known_clean()
        .bytes("logo.png", b"\x89PNG\r\n\x1a\n\0\xff\xfe")
        .link_to("skills/more", "/elsewhere");
    for n in 1..=6 {
        repo = repo.bytes(&format!("pack-{n}.zip"), b"PK\x03\x04\0\xff\xfe");
    }

    let out = iskillo(&["check", &repo.link()], std::slice::from_ref(&repo));

    assert_eq!(out.code, 0, "{}", out.stderr);
    for expected in [
        "1 high-risk finding. Contains a packed file that wasn't opened. 6 files weren't checked.",
        "Checked in 5 of 12 files: scripts, hooks, network calls, hidden instructions, source",
        "1 image, font or media file was only searched for hidden commands",
        "6 files weren't checked: pack-1.zip, pack-2.zip, pack-3.zip, pack-4.zip, pack-5.zip and 1 more",
        "1 file won't be installed: skills/more",
    ] {
        assert!(
            out.stdout.contains(expected),
            "missing {expected:?} in:\n{}",
            out.stdout
        );
    }
    assert!(!out.stdout.contains("\nChecked: "), "{}", out.stdout);
}

#[test]
fn check_json_prints_the_whole_report_as_json() {
    let repo = FakeRepo::known_risky();

    let out = iskillo(
        &["check", "--json", &repo.link()],
        std::slice::from_ref(&repo),
    );

    assert_eq!(out.code, 0, "{}", out.stderr);
    let report: serde_json::Value = serde_json::from_str(&out.stdout).expect("valid JSON");
    assert_eq!(report["source"]["commit"], repo.sha.as_str());
    assert_eq!(report["findings"][0]["behaviour"], "commands-sent-out");
    assert_eq!(report["findings"][0]["severity"], "high-risk");
    assert_eq!(
        report["findings"][0]["location"]["file"],
        "hooks/hooks.json"
    );
    assert_eq!(report["findings"][0]["location"]["line"], 6);
    let last_can_do = report["can_do"].as_array().unwrap().last().unwrap();
    assert_eq!(last_can_do["rating"], "expected");
    assert_eq!(report["inventory"]["mcp_servers"][0]["transport"], "stdio");
    assert_eq!(report["signals"]["mcp_registry"]["status"], "not-listed");
}

#[test]
fn check_explains_a_link_it_cannot_use() {
    let out = iskillo(&["check", "https://gitlab.com/acme/tools"], &[]);

    assert_eq!(out.code, 1);
    assert_eq!(out.stdout, "");
    assert!(
        out.stderr
            .contains("https://gitlab.com/acme/tools isn't a link to a GitHub repository"),
        "{}",
        out.stderr
    );
}

#[test]
fn check_needs_a_link() {
    let out = iskillo(&["check"], &[]);

    assert_eq!(out.code, 2);
    assert!(out.stderr.contains("<URL>"), "{}", out.stderr);
}

#[test]
fn the_built_binary_refuses_a_bad_link_without_going_online() {
    let output = Command::new(env!("CARGO_BIN_EXE_iskillo"))
        .args(["check", "not-a-link"])
        .output()
        .expect("the iskillo binary runs");

    assert_eq!(output.status.code(), Some(1));
    let stderr = String::from_utf8(output.stderr).expect("utf-8");
    assert!(
        stderr.contains("isn't a link to a GitHub repository"),
        "{stderr}"
    );
}
