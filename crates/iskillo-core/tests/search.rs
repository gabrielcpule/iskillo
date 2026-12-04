//! Search and add: one search across skills.sh, the official MCP Registry,
//! Claude Code's and Codex's plugin marketplaces (the official ones and the
//! ones the user added), or a pasted GitHub link. Every catalog answers from
//! canned responses at the exact addresses iskillo uses; nothing reaches the
//! network.

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    ALLOWED_HOSTS, Catalog, CatalogOutcome, CatalogResult, CheckTarget, Environment, Harness,
    Iskillo, ResultKind, SearchCompatibility, SearchResults, UnsupportedReason,
};
use iskillo_testkit::FakeHome;
use iskillo_testkit::catalogs::{self, QUERY};

fn iskillo(home: &FakeHome, sources: &CannedSources) -> Iskillo {
    Iskillo::new(Environment {
        sources: Box::new(sources.clone()),
        ..Environment::stand_in(home.path())
    })
    .unwrap()
}

fn every_catalog() -> CannedSources {
    CannedSources::new().answer_all(catalogs::answers())
}

fn find<'a>(results: &'a SearchResults, name: &str) -> &'a CatalogResult {
    results
        .results
        .iter()
        .find(|r| r.name == name)
        .unwrap_or_else(|| {
            let names: Vec<&str> = results.results.iter().map(|r| r.name.as_str()).collect();
            panic!("no result {name} in {names:?}")
        })
}

fn compatibility(result: &CatalogResult, harness: Harness) -> &SearchCompatibility {
    &result
        .compatibility
        .iter()
        .find(|c| c.harness == harness)
        .expect("every Harness has a chip")
        .compatibility
}

fn outcome<'a>(results: &'a SearchResults, catalog: &Catalog) -> &'a CatalogOutcome {
    &results
        .catalogs
        .iter()
        .find(|c| &c.catalog == catalog)
        .unwrap_or_else(|| panic!("{catalog:?} wasn't searched"))
        .outcome
}

fn link(result: &CatalogResult) -> &str {
    match &result.check {
        CheckTarget::Link { link } => link,
        other => panic!("{} can't be checked: {other:?}", result.name),
    }
}

fn marketplace(harness: Harness, name: &str) -> Catalog {
    Catalog::Marketplace {
        harness,
        name: name.to_owned(),
    }
}

#[test]
fn a_search_asks_each_catalog_at_its_documented_address_and_nothing_else() {
    let home = FakeHome::empty();
    let sources = every_catalog();

    iskillo(&home, &sources).search(QUERY);

    let mut asked = sources.requested();
    asked.sort();
    let mut expected = vec![
        catalogs::SKILLS_SH,
        catalogs::MCP_REGISTRY,
        catalogs::CLAUDE_OFFICIAL,
        catalogs::CODEX_OFFICIAL,
    ];
    expected.sort();
    assert_eq!(asked, expected);
    for url in &asked {
        let host = url["https://".len()..].split('/').next().unwrap();
        assert!(ALLOWED_HOSTS.contains(&host), "{url} isn't an allowed host");
        assert!(!url.contains("/tele"), "{url} is skills.sh's telemetry");
    }
}

#[test]
fn skills_sh_results_are_skills_that_work_everywhere_and_open_their_repository() {
    let home = FakeHome::empty();
    let results = iskillo(&home, &every_catalog()).search(QUERY);

    let skill = find(&results, "pdf-tools");
    assert_eq!(skill.kind, ResultKind::Skill);
    assert_eq!(skill.catalog, Catalog::SkillsSh);
    assert_eq!(skill.from.as_deref(), Some("brightline-labs/agent-skills"));
    assert_eq!(skill.installs, Some(18400));
    assert_eq!(
        link(skill),
        "https://github.com/brightline-labs/agent-skills"
    );
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        assert_eq!(compatibility(skill, harness), &SearchCompatibility::Works);
    }
    assert_eq!(
        outcome(&results, &Catalog::SkillsSh),
        &CatalogOutcome::Searched { found: 2 }
    );
}

#[test]
fn mcp_registry_results_say_which_ai_tools_can_connect_and_skip_deprecated_servers() {
    let home = FakeHome::empty();
    let results = iskillo(&home, &every_catalog()).search(QUERY);

    let reader = find(&results, "PDF Reader");
    assert_eq!(reader.kind, ResultKind::McpServer);
    assert_eq!(reader.catalog, Catalog::McpRegistry);
    assert_eq!(
        reader.from.as_deref(),
        Some("io.github.acme-labs/pdf-reader")
    );
    assert_eq!(
        reader.description.as_deref(),
        Some("Reads PDF files page by page.")
    );
    // The folder the registry names, on the default branch.
    assert_eq!(
        link(reader),
        "https://github.com/acme-labs/mcp-servers/tree/HEAD/servers/pdf"
    );
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        assert_eq!(compatibility(reader, harness), &SearchCompatibility::Works);
    }

    // Reachable only over SSE: Claude Code connects; Codex and OpenCode speak
    // only streamable HTTP to remote servers.
    let cloud = find(&results, "pdf-cloud");
    assert_eq!(
        compatibility(cloud, Harness::ClaudeCode),
        &SearchCompatibility::Works
    );
    for harness in [Harness::Codex, Harness::OpenCode] {
        assert_eq!(
            compatibility(cloud, harness),
            &SearchCompatibility::Unsupported {
                reason: UnsupportedReason::CannotConnect
            }
        );
    }
    assert_eq!(cloud.check, CheckTarget::NotOnGitHub);

    assert!(results.results.iter().all(|r| r.name != "pdf-legacy"));
    assert_eq!(
        outcome(&results, &Catalog::McpRegistry),
        &CatalogOutcome::Searched { found: 2 }
    );
}

#[test]
fn the_official_marketplaces_are_fetched_when_the_ai_tools_have_no_copy() {
    let home = FakeHome::empty();
    let results = iskillo(&home, &every_catalog()).search(QUERY);

    let studio = find(&results, "pdf-studio");
    assert_eq!(studio.kind, ResultKind::Plugin);
    assert_eq!(
        studio.catalog,
        marketplace(Harness::ClaudeCode, "claude-plugins-official")
    );
    assert_eq!(
        link(studio),
        "https://github.com/anthropics/claude-plugins-official/tree/HEAD/plugins/pdf-studio"
    );
    assert_eq!(
        compatibility(studio, Harness::ClaudeCode),
        &SearchCompatibility::Works
    );
    assert!(matches!(
        compatibility(studio, Harness::Codex),
        SearchCompatibility::NotChecked { .. }
    ));
    assert_eq!(
        compatibility(studio, Harness::OpenCode),
        &SearchCompatibility::Unsupported {
            reason: UnsupportedReason::OtherFormat {
                made_for: Harness::ClaudeCode
            }
        }
    );
    // From npm: not on GitHub, so there's nothing to check yet.
    assert_eq!(find(&results, "pdf-forms").check, CheckTarget::NotOnGitHub);
    assert!(results.results.iter().all(|r| r.name != "commit-commands"));

    let viewer = find(&results, "pdf-viewer");
    assert_eq!(
        viewer.catalog,
        marketplace(Harness::Codex, "openai-curated")
    );
    assert_eq!(
        link(viewer),
        "https://github.com/openai/plugins/tree/HEAD/plugins/pdf-viewer"
    );
    assert_eq!(
        compatibility(viewer, Harness::Codex),
        &SearchCompatibility::Works
    );
    for harness in [Harness::ClaudeCode, Harness::OpenCode] {
        assert_eq!(
            compatibility(viewer, harness),
            &SearchCompatibility::Unsupported {
                reason: UnsupportedReason::OtherFormat {
                    made_for: Harness::Codex
                }
            }
        );
    }
}

#[test]
fn the_users_own_marketplaces_are_searched_from_the_copies_on_disk_without_asking_anyone() {
    let home = FakeHome::machine();
    home.write(
        catalogs::CODEX_ACME_MARKETPLACE,
        catalogs::CODEX_ACME_MARKETPLACE_JSON,
    );
    home.write(
        catalogs::CODEX_ACME_PDF_MANIFEST,
        catalogs::CODEX_ACME_PDF_MANIFEST_JSON,
    );
    let sources = every_catalog();
    let results = iskillo(&home, &sources).search(QUERY);

    // Claude Code's acme-tools, from known_marketplaces.json and its copy.
    let kit = find(&results, "pdf-kit");
    assert_eq!(kit.catalog, marketplace(Harness::ClaudeCode, "acme-tools"));
    assert_eq!(kit.description.as_deref(), Some("Read and fill PDF forms."));
    assert_eq!(
        link(kit),
        "https://github.com/acme-labs/acme-tools/tree/HEAD/plugins/pdf-kit"
    );
    // Codex's acme-tools, from config.toml and its copy; the description
    // comes from the Plugin's own manifest in that copy.
    let annotate = find(&results, "pdf-annotate");
    assert_eq!(annotate.catalog, marketplace(Harness::Codex, "acme-tools"));
    assert_eq!(
        annotate.description.as_deref(),
        Some("Add notes to PDF pages.")
    );
    assert_eq!(
        link(annotate),
        "https://github.com/acme-labs/acme-tools/tree/HEAD/plugins/pdf-annotate"
    );
    assert_eq!(
        outcome(&results, &marketplace(Harness::Codex, "acme-tools")),
        &CatalogOutcome::Searched { found: 1 }
    );

    // Which marketplaces the user has stays on this computer.
    for url in sources.requested() {
        assert!(!url.contains("acme"), "{url} names the user's marketplace");
    }
}

#[test]
fn a_copy_of_an_official_marketplace_on_disk_is_read_instead_of_fetched() {
    let home = FakeHome::empty();
    home.write(
        ".claude/plugins/known_marketplaces.json",
        &format!(
            r#"{{ "claude-plugins-official": {{
                "source": {{ "source": "github", "repo": "anthropics/claude-plugins-official" }},
                "installLocation": {:?} }} }}"#,
            home.join(".claude/plugins/marketplaces/claude-plugins-official")
        ),
    );
    home.write(
        ".claude/plugins/marketplaces/claude-plugins-official/.claude-plugin/marketplace.json",
        r#"{ "name": "claude-plugins-official", "owner": { "name": "Anthropic" },
             "plugins": [ { "name": "pdf-local", "description": "A PDF helper.", "source": "./plugins/pdf-local" } ] }"#,
    );
    home.write(
        ".codex/.tmp/plugins/.agents/plugins/marketplace.json",
        r#"{ "name": "openai-curated", "plugins": [ { "name": "pdf-curated", "source": "./plugins/pdf-curated" } ] }"#,
    );
    let sources = every_catalog();
    let results = iskillo(&home, &sources).search(QUERY);

    assert!(
        !sources
            .requested()
            .contains(&catalogs::CLAUDE_OFFICIAL.to_owned())
    );
    assert!(
        !sources
            .requested()
            .contains(&catalogs::CODEX_OFFICIAL.to_owned())
    );
    assert_eq!(
        link(find(&results, "pdf-local")),
        "https://github.com/anthropics/claude-plugins-official/tree/HEAD/plugins/pdf-local"
    );
    assert_eq!(
        link(find(&results, "pdf-curated")),
        "https://github.com/openai/plugins/tree/HEAD/plugins/pdf-curated"
    );
    assert!(results.results.iter().all(|r| r.name != "pdf-studio"));
}

#[test]
fn one_failing_catalog_doesnt_hide_the_others() {
    let home = FakeHome::empty();
    let sources = CannedSources::new()
        .answer(catalogs::MCP_REGISTRY, catalogs::MCP_REGISTRY_ANSWER)
        .answer(catalogs::CLAUDE_OFFICIAL, "{ this isn't JSON")
        .answer(catalogs::CODEX_OFFICIAL, catalogs::CODEX_OFFICIAL_ANSWER);

    let results = iskillo(&home, &sources).search(QUERY);

    assert!(matches!(
        outcome(&results, &Catalog::SkillsSh),
        CatalogOutcome::Failed { .. }
    ));
    match outcome(
        &results,
        &marketplace(Harness::ClaudeCode, "claude-plugins-official"),
    ) {
        CatalogOutcome::Failed { reason } => {
            assert!(reason.contains("isn't valid JSON"), "{reason}");
            assert!(!reason.contains("this isn't"), "{reason} quotes the file");
        }
        other => panic!("{other:?}"),
    }
    find(&results, "PDF Reader");
    find(&results, "pdf-viewer");
}

#[test]
fn a_query_too_short_for_the_registry_skips_it_and_still_searches_the_rest() {
    let home = FakeHome::empty();
    let sources = CannedSources::new()
        .answer(
            "https://skills.sh/api/search?q=pd",
            catalogs::SKILLS_SH_ANSWER,
        )
        .answer(catalogs::CLAUDE_OFFICIAL, catalogs::CLAUDE_OFFICIAL_ANSWER)
        .answer(catalogs::CODEX_OFFICIAL, catalogs::CODEX_OFFICIAL_ANSWER);

    let results = iskillo(&home, &sources).search(" pd ");

    assert_eq!(
        outcome(&results, &Catalog::McpRegistry),
        &CatalogOutcome::TooShort { least: 3 }
    );
    assert!(
        sources
            .requested()
            .iter()
            .all(|url| !url.contains("registry.modelcontextprotocol.io"))
    );
    find(&results, "pdf-tools");
    find(&results, "pdf-studio");
}

#[test]
fn the_query_is_sent_encoded() {
    let home = FakeHome::empty();
    let sources = CannedSources::new();

    iskillo(&home, &sources).search("pdf forms&x=1");

    let asked = sources.requested();
    assert!(asked.contains(&"https://skills.sh/api/search?q=pdf%20forms%26x%3D1".to_owned()));
    assert!(asked.contains(
        &"https://registry.modelcontextprotocol.io/v0.1/servers?search=pdf%20forms%26x%3D1&version=latest&limit=30"
            .to_owned()
    ));
}

#[test]
fn a_marketplace_entry_matches_every_word_in_its_name_description_or_category() {
    let home = FakeHome::empty();
    let sources = CannedSources::new()
        .answer(catalogs::CLAUDE_OFFICIAL, catalogs::CLAUDE_OFFICIAL_ANSWER)
        .answer(catalogs::CODEX_OFFICIAL, catalogs::CODEX_OFFICIAL_ANSWER);

    let results = iskillo(&home, &sources).search("Annotate PDF");
    let names: Vec<&str> = results
        .results
        .iter()
        .filter(|r| r.kind == ResultKind::Plugin)
        .map(|r| r.name.as_str())
        .collect();
    assert_eq!(names, ["pdf-studio"]);

    let results = iskillo(&home, &sources).search("communication");
    assert!(results.results.iter().any(|r| r.name == "gmail"));
}

#[test]
fn a_pasted_github_link_is_checked_as_it_is_without_searching() {
    let home = FakeHome::empty();
    let sources = every_catalog();

    let results =
        iskillo(&home, &sources).search("  https://github.com/brightline-labs/agent-skills  ");

    assert_eq!(
        results.link.as_deref(),
        Some("https://github.com/brightline-labs/agent-skills")
    );
    assert!(results.results.is_empty());
    assert!(results.catalogs.is_empty());
    assert!(sources.requested().is_empty());
}

#[test]
fn an_empty_query_asks_nobody() {
    let home = FakeHome::empty();
    let sources = every_catalog();

    let results = iskillo(&home, &sources).search("   ");

    assert!(results.results.is_empty() && results.catalogs.is_empty());
    assert!(sources.requested().is_empty());
}

#[test]
fn search_requests_carry_no_user_paths() {
    let home = FakeHome::machine();
    let sources = every_catalog();

    iskillo(&home, &sources).search(QUERY);

    let home_path = home.path().to_string_lossy().to_string();
    for url in sources.requested() {
        assert!(!url.contains(&home_path), "{url} names the home folder");
    }
}

#[test]
fn an_answer_too_large_to_read_fails_that_catalog_only() {
    let home = FakeHome::empty();
    let sources = every_catalog().answer(catalogs::SKILLS_SH, vec![b' '; 9 * 1024 * 1024]);

    let results = iskillo(&home, &sources).search(QUERY);

    match outcome(&results, &Catalog::SkillsSh) {
        CatalogOutcome::Failed { reason } => assert!(reason.contains("larger than"), "{reason}"),
        other => panic!("{other:?}"),
    }
    find(&results, "PDF Reader");
}

// --- Review fixes ---------------------------------------------------------

/// A Source that answers every URL after `delay`, or panics.
#[derive(Clone)]
struct Slow {
    delay: std::time::Duration,
    panics: bool,
    inner: CannedSources,
}

impl iskillo_core::SourceClient for Slow {
    fn get(&self, url: &str) -> Result<Vec<u8>, iskillo_core::SourceError> {
        if url.starts_with("https://skills.sh/") {
            if self.panics {
                panic!("a catalog went wrong");
            }
            std::thread::sleep(self.delay);
        }
        self.inner.get(url)
    }
}

fn with_sources(home: &FakeHome, sources: impl iskillo_core::SourceClient + 'static) -> Iskillo {
    Iskillo::new(Environment {
        sources: Box::new(sources),
        search_wait: std::time::Duration::from_millis(300),
        ..Environment::stand_in(home.path())
    })
    .unwrap()
}

#[test]
fn pasted_repository_addresses_are_never_sent_to_a_catalog() {
    for (pasted, link) in [
        (
            "git@github.com:myorg/secret-repo.git",
            Some("https://github.com/myorg/secret-repo"),
        ),
        (
            "ssh://git@github.com/myorg/secret-repo.git",
            Some("https://github.com/myorg/secret-repo"),
        ),
        (
            "https://github.com/myorg/secret-repo/pull/3",
            Some("https://github.com/myorg/secret-repo"),
        ),
        (
            "https://github.com/myorg/secret-repo/blob/main/README.md",
            Some("https://github.com/myorg/secret-repo"),
        ),
        (
            "github.com/myorg/secret-repo/issues",
            Some("https://github.com/myorg/secret-repo"),
        ),
        ("https://gitlab.com/myorg/secret-repo", None),
        ("gitlab.com/myorg/secret-repo", None),
        ("user@git.example.com:myorg/secret-repo.git", None),
        ("file:///home/me/secret-repo", None),
        ("/home/alice/projects/secret-repo", None),
        ("~/projects/secret-repo", None),
        ("C:\\Users\\alice\\secret-repo", None),
        ("c:/Users/alice/secret-repo", None),
        ("\\\\server\\share\\secret-repo", None),
        ("./secret-repo/skills", None),
        ("../secret-repo", None),
        ("secret-repo\\skills", None),
        ("github.com/secret-org", None),
        ("www.GitHub.com/secret-org", None),
        ("github.com:org/secret-repo", None),
        (
            "https://github.com/myorg/secret-repo/tree/main/skills?token=abc#x",
            Some("https://github.com/myorg/secret-repo/tree/main/skills"),
        ),
        (
            "https://www.github.com/myorg/secret-repo.git?tab=readme",
            Some("https://github.com/myorg/secret-repo"),
        ),
    ] {
        let home = FakeHome::empty();
        let sources = every_catalog();

        let results = iskillo(&home, &sources).search(pasted);

        assert!(
            sources.requested().is_empty(),
            "{pasted} was sent: {:?}",
            sources.requested()
        );
        assert_eq!(results.link.as_deref(), link, "{pasted}");
        assert_eq!(results.not_checkable, link.is_none(), "{pasted}");
        assert!(results.results.is_empty() && results.catalogs.is_empty());
    }
}

#[test]
fn catalog_folders_that_arent_plain_names_make_no_check_link() {
    let home = FakeHome::empty();
    let server = |name: &str, subfolder: &str| {
        serde_json::json!({ "server": { "name": name, "description": "pdf",
            "repository": { "url": "https://github.com/x/y", "subfolder": subfolder },
            "packages": [ { "transport": { "type": "stdio" } } ] } })
    };
    let answer = serde_json::json!({ "servers": [
        server("io.github.x/a", "..\\..\\..\\..\\.ssh"),
        server("io.github.x/b", "C:\\Windows"),
        server("io.github.x/c", "ok?/../../../other/repo"),
        server("io.github.x/d", "ok#frag"),
        server("io.github.x/e", "a%2F..%2Fb"),
        server("io.github.x/f", "servers/ok"),
    ]});
    let sources = CannedSources::new().answer(catalogs::MCP_REGISTRY, answer.to_string());

    let results = iskillo(&home, &sources).search(QUERY);

    for name in ["a", "b", "c", "d", "e"] {
        assert_eq!(
            find(&results, name).check,
            CheckTarget::NotOnGitHub,
            "{name}"
        );
    }
    assert_eq!(
        link(find(&results, "f")),
        "https://github.com/x/y/tree/HEAD/servers/ok"
    );
}

#[test]
fn a_slow_catalog_is_reported_late_and_the_others_still_show() {
    let home = FakeHome::empty();
    let slow = Slow {
        delay: std::time::Duration::from_secs(5),
        panics: false,
        inner: every_catalog(),
    };
    let started = std::time::Instant::now();

    let results = with_sources(&home, slow).search(QUERY);

    assert!(started.elapsed() < std::time::Duration::from_secs(3));
    assert_eq!(
        outcome(&results, &Catalog::SkillsSh),
        &CatalogOutcome::Failed {
            reason: "it didn't answer in time".to_owned()
        }
    );
    find(&results, "PDF Reader");
    find(&results, "pdf-studio");
}

#[test]
fn a_catalog_that_goes_wrong_is_reported_not_dropped() {
    let home = FakeHome::empty();
    let broken = Slow {
        delay: std::time::Duration::ZERO,
        panics: true,
        inner: every_catalog(),
    };

    let results = with_sources(&home, broken).search(QUERY);

    assert!(matches!(
        outcome(&results, &Catalog::SkillsSh),
        CatalogOutcome::Failed { .. }
    ));
    find(&results, "PDF Reader");
}

#[test]
fn a_claude_code_marketplace_codex_reads_works_in_claude_code_too() {
    let home = FakeHome::empty();
    home.write(
        ".codex/config.toml",
        "[marketplaces.team]\nsource_type = \"git\"\nsource = \"https://github.com/acme/team\"\n",
    );
    home.write(
        ".codex/.tmp/marketplaces/team/.claude-plugin/marketplace.json",
        r#"{"name":"team","plugins":[{"name":"pdfkit","source":"./plugins/pdfkit","description":"pdf"}]}"#,
    );

    let results = iskillo(&home, &CannedSources::new()).search("pdfkit");

    let kit = find(&results, "pdfkit");
    for harness in [Harness::ClaudeCode, Harness::Codex] {
        assert_eq!(
            compatibility(kit, harness),
            &SearchCompatibility::Works,
            "{harness}"
        );
    }
}

#[test]
fn in_a_claude_code_marketplace_codex_reads_a_plugin_from_a_source_codex_skips_isnt_said_to_work_in_codex()
 {
    // Codex reads `./` paths and `local`, `url`, `git-subdir` and `npm`
    // sources, and skips any other (openai/codex 5364d3a,
    // codex-rs/core-plugins/src/marketplace.rs).
    let home = FakeHome::empty();
    home.write(
        ".codex/config.toml",
        "[marketplaces.team]\nsource_type = \"git\"\nsource = \"https://github.com/acme/team\"\n",
    );
    home.write(
        ".codex/.tmp/marketplaces/team/.claude-plugin/marketplace.json",
        r#"{"name":"team","plugins":[
          {"name":"pdf-github","source":{"source":"github","repo":"acme/pdf"},"description":"pdf"},
          {"name":"pdf-url","source":{"source":"url","url":"https://github.com/acme/pdf.git"},"description":"pdf"},
          {"name":"pdf-npm","source":{"source":"npm","package":"pdf-kit"},"description":"pdf"},
          {"name":"pdf-plain","source":"plugins/pdf","description":"pdf"}
        ]}"#,
    );

    let results = iskillo(&home, &CannedSources::new()).search("pdf");

    for (name, codex_reads) in [
        ("pdf-github", false),
        ("pdf-url", true),
        ("pdf-npm", true),
        ("pdf-plain", false),
    ] {
        let found = find(&results, name);
        assert_eq!(
            compatibility(found, Harness::ClaudeCode),
            &SearchCompatibility::Works,
            "{name}"
        );
        let codex = compatibility(found, Harness::Codex);
        if codex_reads {
            assert_eq!(codex, &SearchCompatibility::Works, "{name}");
        } else {
            assert!(
                matches!(codex, SearchCompatibility::NotChecked { .. }),
                "{name}: {codex:?}"
            );
        }
    }
}

#[test]
fn a_claude_code_plugin_in_a_codex_marketplace_isnt_called_unsupported_in_claude_code() {
    let home = FakeHome::empty();
    home.write(
        ".codex/config.toml",
        "[marketplaces.team]\nsource_type = \"git\"\nsource = \"https://github.com/acme/team\"\n",
    );
    home.write(
        ".codex/.tmp/marketplaces/team/.agents/plugins/marketplace.json",
        r#"{"name":"team","plugins":[{"name":"pdfkit","source":"./plugins/pdfkit"}]}"#,
    );
    home.write(
        ".codex/.tmp/marketplaces/team/plugins/pdfkit/.claude-plugin/plugin.json",
        r#"{"name":"pdfkit","description":"pdf tools"}"#,
    );

    let results = iskillo(&home, &CannedSources::new()).search("pdfkit");

    assert!(matches!(
        compatibility(find(&results, "pdfkit"), Harness::ClaudeCode),
        SearchCompatibility::NotChecked { .. }
    ));
}

#[test]
fn an_mcp_server_with_no_known_way_to_run_is_not_checked_rather_than_unsupported() {
    let home = FakeHome::empty();
    let answer = r#"{"servers":[{"server":{"name":"io.github.x/odd","description":"pdf",
        "remotes":[{"type":"websocket","url":"wss://x.example/ws"}]}}]}"#;
    let sources = CannedSources::new().answer(catalogs::MCP_REGISTRY, answer);

    let results = iskillo(&home, &sources).search(QUERY);

    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        assert!(matches!(
            compatibility(find(&results, "odd"), harness),
            SearchCompatibility::NotChecked { .. }
        ));
    }
}
