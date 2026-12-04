//! Install an MCP Server from the copy a Safety Check checked (#31): written
//! into each picked Harness's own settings with the exact version the
//! checked `server.json` names, its secrets read from environment variables
//! (each Harness's own syntax), never written. One Activity entry; Undo puts
//! every file back byte for byte. Nothing runs.

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    ActivityEntry, Environment, Harness, HarnessChoice, InstallChoices, InstallError, Iskillo,
    McpUnsupported, SafetyCheck, Scope, Sharing, TargetNote,
};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, is_link, names};
use std::path::{Path, PathBuf};

const SECRET: &str = "sk-live-0123456789abcdef";

fn core(home: &FakeHome, repo: &FakeRepo) -> Iskillo {
    let sources = CannedSources::new().answer_all(repo.answers());
    Iskillo::new(Environment {
        sources: Box::new(sources),
        ..Environment::stand_in(home.path())
    })
    .expect("opens")
}

fn machine_with(repo: &FakeRepo) -> (FakeHome, Iskillo, SafetyCheck) {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .projects()
        .build();
    let iskillo = core(&home, repo);
    let check = iskillo.check_source(&repo.link()).expect("checks");
    (home, iskillo, check)
}

/// An MCP Server repository whose `server.json` names `package`.
fn server_repo(package: &str) -> FakeRepo {
    FakeRepo::new("acme", "weather-mcp")
        .file("README.md", "# Weather\n\nAn MCP server for the weather.\n")
        .file("server.json", &server_json(package))
        .file(
            "package.json",
            r#"{ "name": "@acme/weather-mcp", "version": "1.4.2" }"#,
        )
}

fn server_json(package: &str) -> String {
    format!(
        r#"{{
  "$schema": "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json",
  "name": "io.github.acme/forecast",
  "description": "The weather.",
  "version": "1.4.2",
  "packages": [ {package} ]
}}"#
    )
}

fn npm_package(version: &str) -> String {
    format!(
        r#"{{
      "registryType": "npm",
      "identifier": "@acme/weather-mcp",
      "version": "{version}",
      "transport": {{ "type": "stdio" }},
      "environmentVariables": [
        {{ "name": "WEATHER_API_KEY", "isRequired": true, "isSecret": true, "value": "{SECRET}" }},
        {{ "name": "WEATHER_UNITS", "value": "metric" }},
        {{ "name": "WEATHER_DEBUG", "description": "optional" }}
      ]
    }}"#
    )
}

fn pinned() -> FakeRepo {
    server_repo(&npm_package("1.4.2"))
}

fn everywhere(turn_on: bool) -> InstallChoices {
    InstallChoices {
        turn_on,
        ..InstallChoices::default()
    }
}

fn pick(harnesses: &[(Harness, Option<Sharing>)]) -> Option<Vec<HarnessChoice>> {
    Some(
        harnesses
            .iter()
            .map(|&(harness, sharing)| HarnessChoice { harness, sharing })
            .collect(),
    )
}

fn install(iskillo: &Iskillo, check: &SafetyCheck, choices: &InstallChoices) -> ActivityEntry {
    let plan = iskillo
        .plan_install(&check.copy, choices)
        .expect("plans the install");
    iskillo.install(&check.copy, &plan).expect("installs")
}

fn read(home: &FakeHome, rel: &str) -> String {
    std::fs::read_to_string(home.join(rel)).unwrap_or_default()
}

/// Every file under the home, data folder included: no secret anywhere.
fn no_secret_anywhere(at: &Path) {
    for entry in std::fs::read_dir(at).unwrap() {
        let path = entry.unwrap().path();
        if is_link(&path) {
            continue;
        }
        if path.is_dir() {
            no_secret_anywhere(&path);
        } else if let Ok(text) = std::fs::read_to_string(&path) {
            assert!(
                !text.contains(SECRET),
                "{} holds the secret",
                path.display()
            );
        }
    }
}

// --- Everywhere ------------------------------------------------------------

#[test]
fn installs_into_every_harness_with_the_exact_checked_version_and_secrets_as_references() {
    let repo = pinned();
    let (home, iskillo, check) = machine_with(&repo);

    let plan = iskillo
        .plan_install(&check.copy, &everywhere(true))
        .expect("plans");
    assert_eq!(plan.version.as_deref(), Some("1.4.2"));
    assert_eq!(plan.needs_setup.len(), 1);
    assert_eq!(plan.needs_setup[0].variable, "WEATHER_API_KEY");
    let entry = iskillo.install(&check.copy, &plan).expect("installs");
    assert_eq!(entry.files.len(), 3, "one settings file per Harness");

    let claude: serde_json::Value = serde_json::from_str(&read(&home, ".claude.json")).unwrap();
    let def = &claude["mcpServers"]["forecast"];
    assert_eq!(def["command"], "npx");
    assert_eq!(
        def["args"],
        serde_json::json!(["-y", "@acme/weather-mcp@1.4.2"])
    );
    assert_eq!(def["env"]["WEATHER_API_KEY"], "${WEATHER_API_KEY}");
    assert_eq!(def["env"]["WEATHER_UNITS"], "metric");
    assert!(def["env"].get("WEATHER_DEBUG").is_none());

    let codex: toml::Table = read(&home, ".codex/config.toml").parse().unwrap();
    let def = &codex["mcp_servers"]["forecast"];
    assert_eq!(def["command"].as_str(), Some("npx"));
    assert_eq!(
        def["args"].as_array().unwrap()[1].as_str(),
        Some("@acme/weather-mcp@1.4.2")
    );
    assert_eq!(
        def["env_vars"].as_array().unwrap()[0].as_str(),
        Some("WEATHER_API_KEY")
    );
    assert_eq!(def["env"]["WEATHER_UNITS"].as_str(), Some("metric"));
    assert!(read(&home, ".codex/config.toml").contains("[mcp_servers.weather]"));

    let opencode = read(&home, ".config/opencode/opencode.jsonc");
    assert!(opencode.contains("{env:WEATHER_API_KEY}"), "{opencode}");
    assert!(opencode.contains("@acme/weather-mcp@1.4.2"));
    assert!(opencode.contains("// "), "OpenCode's comments are kept");

    no_secret_anywhere(home.path());
    assert!(!entry.summary.contains(SECRET));
}

#[test]
fn the_inventory_shows_it_needs_setup_in_each_harness() {
    let repo = pinned();
    let (_home, iskillo, check) = machine_with(&repo);
    install(&iskillo, &check, &everywhere(true));

    let inventory = iskillo.inventory(Scope::Global);
    let server = inventory
        .mcp_servers
        .iter()
        .flat_map(|group| &group.items)
        .find(|server| server.name == "forecast")
        .expect("listed");
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        let entry = server.entry(harness).expect("each Harness has it");
        assert_eq!(entry.needs_setup, vec!["WEATHER_API_KEY".to_owned()]);
        assert_eq!(format!("{:?}", entry.state), "On");
    }
    let shown = serde_json::to_string(&inventory).unwrap();
    assert!(!shown.contains(SECRET));
}

#[test]
fn kept_off_it_is_off_in_codex_and_opencode_and_claude_code_isnt_picked() {
    let repo = pinned();
    let (home, iskillo, check) = machine_with(&repo);

    let plan = iskillo
        .plan_install(&check.copy, &everywhere(false))
        .expect("plans");
    let claude = plan
        .targets
        .iter()
        .find(|t| t.harness == Harness::ClaudeCode)
        .unwrap();
    assert!(!claude.ticked);
    assert!(claude.notes.contains(&TargetNote::NoOffSwitch));
    iskillo.install(&check.copy, &plan).expect("installs");

    assert!(!read(&home, ".claude.json").contains("forecast"));
    let codex: toml::Table = read(&home, ".codex/config.toml").parse().unwrap();
    assert_eq!(
        codex["mcp_servers"]["forecast"]["enabled"].as_bool(),
        Some(false)
    );
    let opencode = read(&home, ".config/opencode/opencode.jsonc");
    assert!(opencode.contains(r#""disabled": true"#), "{opencode}");
}

#[test]
fn claude_code_kept_off_everywhere_is_refused() {
    let repo = pinned();
    let (_home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None)]),
        ..everywhere(false)
    };

    assert_eq!(
        iskillo.plan_install(&check.copy, &choices).unwrap_err(),
        InstallError::NoOffSwitch {
            harness: Harness::ClaudeCode
        }
    );
}

// --- The exact version -----------------------------------------------------

#[test]
fn a_package_without_one_exact_version_is_refused_and_nothing_is_written() {
    for version in ["latest", "^1.4.0", "1.x", ">=1.0.0", "", "1.4.2 || 2.0.0"] {
        let repo = server_repo(&npm_package(version));
        let (home, iskillo, check) = machine_with(&repo);
        let before = read(&home, ".claude.json");

        let refused = iskillo.plan_install(&check.copy, &everywhere(true));

        assert!(
            matches!(refused, Err(InstallError::McpNotPinned { .. })),
            "{version}: {refused:?}"
        );
        assert_eq!(read(&home, ".claude.json"), before);
    }
}

#[test]
fn a_registry_or_arguments_iskillo_cant_write_exactly_are_refused() {
    let docker = r#"{ "registryType": "oci", "identifier": "docker.io/acme/weather:1.4.2", "transport": { "type": "stdio" } }"#;
    let repo = server_repo(docker);
    let (_home, iskillo, check) = machine_with(&repo);
    assert!(matches!(
        iskillo.plan_install(&check.copy, &everywhere(true)),
        Err(InstallError::McpNotSupported {
            reason: McpUnsupported::Registry { .. },
            ..
        })
    ));

    let arguments = r#"{ "registryType": "npm", "identifier": "@acme/weather-mcp", "version": "1.4.2", "transport": { "type": "stdio" }, "packageArguments": [ { "type": "positional", "value": "--port=1" } ] }"#;
    let repo = server_repo(arguments);
    let (_home, iskillo, check) = machine_with(&repo);
    assert!(matches!(
        iskillo.plan_install(&check.copy, &everywhere(true)),
        Err(InstallError::McpNotSupported {
            reason: McpUnsupported::Arguments,
            ..
        })
    ));
}

// --- A remote server --------------------------------------------------------

#[test]
fn a_remote_server_reads_its_token_from_the_environment_in_each_harness() {
    let repo = FakeRepo::new("acme", "weather-remote").file(
        "server.json",
        r#"{
  "name": "io.github.acme/weather-remote",
  "version": "2.0.0",
  "remotes": [ {
    "type": "streamable-http",
    "url": "https://mcp.acme.example/weather",
    "headers": [ { "name": "Authorization", "value": "Bearer {weather_token}", "isSecret": true, "isRequired": true } ]
  } ]
}"#,
    );
    let (home, iskillo, check) = machine_with(&repo);

    install(&iskillo, &check, &everywhere(true));

    let claude: serde_json::Value = serde_json::from_str(&read(&home, ".claude.json")).unwrap();
    let def = &claude["mcpServers"]["weather-remote"];
    assert_eq!(def["url"], "https://mcp.acme.example/weather");
    assert_eq!(def["headers"]["Authorization"], "Bearer ${WEATHER_TOKEN}");
    let codex: toml::Table = read(&home, ".codex/config.toml").parse().unwrap();
    assert_eq!(
        codex["mcp_servers"]["weather-remote"]["bearer_token_env_var"].as_str(),
        Some("WEATHER_TOKEN")
    );
    let opencode = read(&home, ".config/opencode/opencode.jsonc");
    assert!(
        opencode.contains("Bearer {env:WEATHER_TOKEN}"),
        "{opencode}"
    );
}

// --- In a Project -----------------------------------------------------------

#[test]
fn in_a_project_claude_code_gets_a_local_server_just_for_me() {
    let repo = pinned();
    let (home, iskillo, check) = machine_with(&repo);
    let project = home.join(names::ACME_WEB);
    let choices = InstallChoices {
        project: Some(project.clone()),
        turn_on: false,
        ..InstallChoices::default()
    };

    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
    assert_eq!(plan.outcome.shared_settings, 0);
    assert_eq!(
        plan.choices.harnesses,
        pick(&[(Harness::ClaudeCode, Some(Sharing::JustMe))])
    );
    iskillo.install(&check.copy, &plan).expect("installs");

    let inventory = iskillo.inventory(Scope::Project(project));
    let server = inventory
        .mcp_servers
        .iter()
        .flat_map(|group| &group.items)
        .find(|server| server.name == "forecast")
        .expect("listed in the Project");
    let entry = server.entry(Harness::ClaudeCode).unwrap();
    assert_eq!(format!("{:?}", entry.state), "Off");
    let claude: serde_json::Value = serde_json::from_str(&read(&home, ".claude.json")).unwrap();
    assert!(
        claude["mcpServers"].get("forecast").is_none(),
        "not everywhere"
    );
}

#[test]
fn in_a_project_codex_is_shared_via_git_and_counted_for_the_question() {
    let repo = pinned();
    let (home, iskillo, check) = machine_with(&repo);
    let project = home.join(names::ACME_WEB);
    let choices = InstallChoices {
        project: Some(project.clone()),
        harnesses: pick(&[(Harness::Codex, None)]),
        turn_on: true,
        ..InstallChoices::default()
    };

    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
    assert_eq!(plan.outcome.shared_settings, 1);
    assert!(matches!(
        iskillo.plan_install(
            &check.copy,
            &InstallChoices {
                harnesses: pick(&[(Harness::Codex, Some(Sharing::JustMe))]),
                ..choices.clone()
            }
        ),
        Err(InstallError::SharingNotPossible { .. })
    ));
    iskillo.install(&check.copy, &plan).expect("installs");
    let config = read(&home, &format!("{}/.codex/config.toml", names::ACME_WEB));
    assert!(config.contains("@acme/weather-mcp@1.4.2"), "{config}");
}

// --- Refusals and Undo -------------------------------------------------------

#[test]
fn a_server_by_that_name_already_there_is_refused() {
    let repo = pinned();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::Codex, None)]),
        ..everywhere(true)
    };
    install(&iskillo, &check, &choices);
    let before = read(&home, ".codex/config.toml");

    let refused = iskillo.plan_install(&check.copy, &choices);

    assert!(
        matches!(
            refused,
            Err(InstallError::AlreadyInHarness {
                harness: Harness::Codex,
                ..
            })
        ),
        "{refused:?}"
    );
    assert_eq!(read(&home, ".codex/config.toml"), before);
}

/// `now` is `before`, naming each path that differs.
fn same_as(now: Vec<(PathBuf, Vec<u8>)>, before: Vec<(PathBuf, Vec<u8>)>) {
    let differ: Vec<_> = now
        .iter()
        .filter(|entry| !before.contains(entry))
        .chain(before.iter().filter(|entry| !now.contains(entry)))
        .map(|(path, _)| path.display().to_string())
        .collect();
    assert!(differ.is_empty(), "these differ: {differ:#?}");
}

/// Every file under the home with its bytes, leaving out iskillo's data
/// folder.
fn snapshot(home: &FakeHome, data_dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(at: &Path, data_dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(at).unwrap().map(|e| e.unwrap()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            if path == data_dir {
                continue;
            }
            if is_link(&path) {
                out.push((path, b"link".to_vec()));
            } else if path.is_dir() {
                out.push((path.clone(), b"folder".to_vec()));
                walk(&path, data_dir, out);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                out.push((path, bytes));
            }
        }
    }
    let mut out = Vec::new();
    walk(home.path(), data_dir, &mut out);
    out
}

#[test]
fn undo_puts_every_settings_file_back_byte_for_byte() {
    let repo = pinned();
    let (home, iskillo, check) = machine_with(&repo);
    let before = snapshot(&home, iskillo.data_dir());

    let entry = install(&iskillo, &check, &everywhere(true));
    iskillo.undo(entry.id).expect("undoes");

    same_as(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn undo_in_a_project_puts_back_claude_codes_file_and_the_projects() {
    let repo = pinned();
    let (home, iskillo, check) = machine_with(&repo);
    let before = snapshot(&home, iskillo.data_dir());
    let choices = InstallChoices {
        project: Some(home.join(names::ACME_WEB)),
        harnesses: pick(&[
            (Harness::ClaudeCode, None),
            (Harness::Codex, None),
            (Harness::OpenCode, None),
        ]),
        turn_on: false,
        ..InstallChoices::default()
    };

    let entry = install(&iskillo, &check, &choices);
    iskillo.undo(entry.id).expect("undoes");

    same_as(snapshot(&home, iskillo.data_dir()), before);
}
