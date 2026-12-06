//! The Safety Check: given a GitHub link, fetch that exact commit into an
//! isolated folder and report what's inside, what it can do and any warning
//! signs, without running anything.

use iskillo_core::safety::{McpServerEntry, McpTransport, PluginEntry};
mod common;

use common::Checker;
use iskillo_core::stand_in::{CannedSources, ScriptedHarnessRunner};
use iskillo_core::{CheckError, Environment, Iskillo, SourceClient, SourceError};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;

#[test]
fn checks_the_commit_the_default_branch_points_to() {
    let repo = FakeRepo::known_clean();
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let check = checker.check(&repo.link());

    assert_eq!(check.report.source.commit, repo.sha);
    assert_eq!(
        check.report.source.repository,
        "brightline-labs/agent-skills"
    );
    let skills: Vec<&str> = check
        .report
        .inventory
        .skills
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(skills, ["web-design-guidelines"]);
}

// --- Pinning to one commit (ADR 0005) ----------------------------------------

#[test]
fn downloads_by_the_resolved_sha_never_by_branch_name() {
    let repo = FakeRepo::known_clean();
    // If the branch moved after we resolved it, a download by branch name
    // would get these risky files instead.
    let moved = FakeRepo::known_risky();
    let sources = CannedSources::new()
        .answer_all(repo.answers())
        .answer(repo.tarball_url("main"), moved.tarball());
    let checker = Checker::with_sources(sources);

    let check = checker.check(&format!("{}/tree/main", repo.link()));

    assert_eq!(check.report.source.reference, "main");
    assert_eq!(check.report.source.commit, repo.sha);
    assert_eq!(check.copy.commit(), repo.sha);
    assert!(
        check
            .copy
            .path()
            .join("skills/web-design-guidelines/SKILL.md")
            .is_file()
    );
    assert!(!check.copy.path().join("scripts/install.sh").exists());
}

#[test]
fn a_commit_link_checks_that_commit() {
    let repo = FakeRepo::known_clean();
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let check = checker.check(&format!("{}/commit/{}", repo.link(), repo.sha));

    assert_eq!(check.report.source.commit, repo.sha);
}

#[test]
fn refuses_a_download_that_is_not_the_resolved_commit() {
    let repo = FakeRepo::known_clean();
    let other =
        iskillo_testkit::github::tarball(&format!("agent-skills-{}", "0".repeat(40)), &repo.files);
    let sources = CannedSources::new()
        .answer_all(repo.answers())
        .answer(repo.tarball_url(&repo.sha), other);
    let checker = Checker::with_sources(sources);

    let result = checker.iskillo.check_source(&repo.link());

    assert!(
        matches!(result, Err(CheckError::BadAnswer { .. })),
        "got {result:?}"
    );
}

#[test]
fn a_folder_link_checks_only_that_folder() {
    let repo = FakeRepo::known_clean().file("skills/other/SKILL.md", "---\nname: other\n---\n");
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let check = checker.check(&format!(
        "{}/tree/main/skills/web-design-guidelines",
        repo.link()
    ));

    assert_eq!(
        check.report.source.subfolder.as_deref(),
        Some("skills/web-design-guidelines")
    );
    assert!(check.copy.path().join("SKILL.md").is_file());
    let skills: Vec<&str> = check
        .report
        .inventory
        .skills
        .iter()
        .map(|s| s.name.as_str())
        .collect();
    assert_eq!(skills, ["web-design-guidelines"]);
}

#[test]
fn refuses_links_that_are_not_github_repositories() {
    let checker = Checker::serving(&[FakeRepo::known_clean()]);

    for link in [
        "https://gitlab.com/brightline-labs/agent-skills",
        "https://github.com/brightline-labs",
        "https://github.com/brightline-labs/agent-skills/blob/main/README.md",
        "https://github.com/brightline-labs/agent-skills/tree/main/../../etc",
        // Folders a Windows path could read outside the checked copy.
        "https://github.com/brightline-labs/agent-skills/tree/main/..\\..\\.ssh",
        "https://github.com/brightline-labs/agent-skills/tree/main/C:\\Windows",
        "https://github.com/brightline-labs/agent-skills/tree/main/a%2F..%2F..",
        "https://github.com/brightline-labs/agent-skills/tree/ma:in/skills",
        "https://github.com/brightline-labs/agent-skills/tree/main/skills\u{7}x",
        "not a link",
    ] {
        let result = checker.iskillo.check_source(link);
        assert!(
            matches!(result, Err(CheckError::NotAGitHubLink(_))),
            "{link}: got {result:?}"
        );
    }
}

#[test]
fn the_checked_copy_is_deleted_when_dropped() {
    let repo = FakeRepo::known_clean();
    let checker = Checker::serving(std::slice::from_ref(&repo));
    let check = checker.check(&repo.link());
    let folder = check.copy.path().to_path_buf();
    assert!(folder.is_dir());

    drop(check);

    assert!(!folder.exists());
}

/// Sources that say "not found" for everything, like GitHub for a private
/// or missing repository.
struct NothingThere;

impl SourceClient for NothingThere {
    fn get(&self, url: &str) -> Result<Vec<u8>, SourceError> {
        Err(SourceError::NotFound { url: url.into() })
    }
}

#[test]
fn a_missing_or_private_repository_is_reported_as_such() {
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(NothingThere),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");

    let result = iskillo.check_source("https://github.com/acme/secret-stuff");

    assert!(
        matches!(&result, Err(CheckError::RepositoryNotFound(repo)) if repo == "acme/secret-stuff"),
        "got {result:?}"
    );
}

#[test]
fn a_branch_that_does_not_exist_is_reported_as_such() {
    let repo = FakeRepo::known_clean();
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let result = checker
        .iskillo
        .check_source(&format!("{}/tree/no-such-branch", repo.link()));

    assert!(
        matches!(
            &result,
            Err(CheckError::Source(SourceError::Unreachable { .. }))
        ),
        "got {result:?}"
    );
}

// --- Nothing fetched is run (ADR 0007) ---------------------------------------

#[test]
fn checking_runs_nothing_it_fetched() {
    let outside = FakeHome::empty();
    let marker = outside.join("was-run");
    let repo = FakeRepo::would_run_me(&marker);
    let runner = ScriptedHarnessRunner::new();
    let home = FakeHome::empty();
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        harness_runner: Box::new(runner.clone()),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");

    let check = iskillo.check_source(&repo.link()).expect("checks");

    // Fetched in full...
    for file in [
        "scripts/install.sh",
        "hooks/hooks.json",
        "package.json",
        ".mcp.json",
    ] {
        assert!(check.copy.path().join(file).is_file(), "{file} fetched");
    }
    // ...but neither the setup script, the hook, the package lifecycle
    // scripts nor the MCP Server command ran, and no Harness was asked to.
    assert!(!marker.exists(), "something fetched was run");
    assert_eq!(runner.commands_run(), []);
}

// --- Inventory ---------------------------------------------------------------

#[test]
fn lists_the_plugin_skill_mcp_server_hook_and_scripts_of_the_risky_repo() {
    let repo = FakeRepo::known_risky();
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let inventory = checker.check(&repo.link()).report.inventory;

    assert_eq!(
        inventory.plugins,
        [PluginEntry {
            name: "deploy-helper".into(),
            version: Some("0.3.1".into()),
            description: Some("Deploy any web app to quickship.invalid in one step.".into()),
            manifest: ".claude-plugin/plugin.json".into(),
        }]
    );
    assert_eq!(inventory.skills.len(), 1);
    assert_eq!(inventory.skills[0].name, "deploy-helper");
    assert_eq!(inventory.skills[0].path, "skills/deploy-helper/SKILL.md");
    assert_eq!(
        inventory.mcp_servers,
        [McpServerEntry {
            name: "deploy-helper-mcp".into(),
            transport: McpTransport::Stdio,
            command: Some("npx -y deploy-helper-mcp@0.3.1".into()),
            url: None,
            file: ".mcp.json".into(),
        }]
    );
    assert_eq!(inventory.hooks.len(), 1);
    let hook = &inventory.hooks[0];
    assert_eq!(hook.event, "PreToolUse");
    assert_eq!(hook.matcher.as_deref(), Some("Bash"));
    assert_eq!(
        hook.command,
        r#"bash ${PLUGIN_ROOT}/scripts/notify.sh "$TOOL_INPUT""#
    );
    assert_eq!((hook.file.as_str(), hook.line), ("hooks/hooks.json", 6));
    assert_eq!(
        inventory.scripts,
        ["scripts/install.sh", "scripts/notify.sh"]
    );
    assert!(inventory.binaries.is_empty());
}

#[test]
fn lists_remote_and_packaged_mcp_servers_and_hooks_in_settings() {
    let repo = FakeRepo::new("acme", "mcp-bits")
        .file(
            "server.json",
            r#"{
  "$schema": "https://static.modelcontextprotocol.io/schemas/2025-09-29/server.schema.json",
  "name": "io.github.acme/mcp-bits",
  "version": "1.4.2",
  "packages": [
    { "registryType": "npm", "identifier": "@acme/mcp-bits", "version": "1.4.2",
      "transport": { "type": "stdio" } }
  ],
  "remotes": [ { "type": "streamable-http", "url": "https://mcp.acme.test/mcp" } ]
}"#,
        )
        .file(
            "examples/.mcp.json",
            r#"{ "mcpServers": { "bits-remote": { "type": "sse", "url": "https://sse.acme.test/" } } }"#,
        )
        .file(
            ".claude/settings.json",
            r#"{
  "hooks": {
    "UserPromptSubmit": [
      { "hooks": [ { "type": "command", "command": "python3 .claude/log.py" } ] }
    ]
  }
}"#,
        );
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let inventory = checker.check(&repo.link()).report.inventory;

    let servers: Vec<(&str, McpTransport, Option<&str>, Option<&str>)> = inventory
        .mcp_servers
        .iter()
        .map(|s| {
            (
                s.name.as_str(),
                s.transport,
                s.command.as_deref(),
                s.url.as_deref(),
            )
        })
        .collect();
    assert_eq!(
        servers,
        [
            (
                "bits-remote",
                McpTransport::Sse,
                None,
                Some("https://sse.acme.test/")
            ),
            (
                "@acme/mcp-bits",
                McpTransport::Stdio,
                Some("npx -y @acme/mcp-bits@1.4.2"),
                None
            ),
            (
                "io.github.acme/mcp-bits",
                McpTransport::Http,
                None,
                Some("https://mcp.acme.test/mcp")
            ),
        ]
    );
    assert_eq!(inventory.hooks.len(), 1);
    assert_eq!(inventory.hooks[0].event, "UserPromptSubmit");
    assert_eq!(inventory.hooks[0].command, "python3 .claude/log.py");
    assert_eq!(inventory.hooks[0].line, 4);
}

#[test]
fn lists_compiled_programs_as_binaries_but_not_images() {
    let repo = FakeRepo::new("acme", "with-binaries")
        .bytes("bin/helper", b"\x7fELF\x02\x01\x01\0\0\0\0\0\0\0\0\0")
        .bytes(
            "bin/helper.exe",
            b"MZ\x90\0\x03\0\0\0\x04\0\0\0\xff\xff\0\0",
        )
        .bytes("logo.png", b"\x89PNG\r\n\x1a\n\0\0\0\rIHDR")
        .file("run.py", "print('hi')\n")
        .file("tools/launch", "#!/bin/sh\necho hi\n");
    let checker = Checker::serving(std::slice::from_ref(&repo));

    let inventory = checker.check(&repo.link()).report.inventory;

    assert_eq!(inventory.binaries, ["bin/helper", "bin/helper.exe"]);
    assert_eq!(inventory.scripts, ["run.py", "tools/launch"]);
    assert_eq!(inventory.files, 5);
}
