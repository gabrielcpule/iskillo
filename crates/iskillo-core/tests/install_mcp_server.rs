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
            // The folders above the data folder (Windows: `AppData\Roaming`)
            // may be made by the change itself: walk them without listing them.
            if data_dir.starts_with(&path) {
                walk(&path, data_dir, out);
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

// --- Found by the independent review of #31 ---------------------------------

mod found_in_review {
    //! Independent review of #31: the defects it found, each refused now.
    //! What an MCP Server install writes is tied to what was checked, never
    //! changes an Item it doesn't install, and Codex only gets what it can run.

    use iskillo_core::stand_in::CannedSources;
    use iskillo_core::{
        Environment, Harness, HarnessChoice, InstallChoices, InstallError, Iskillo, McpUnsupported,
        SafetyCheck, Scope, Sharing,
    };
    use iskillo_testkit::github::FakeRepo;
    use iskillo_testkit::{FakeHome, names};

    fn core(home: &FakeHome, repo: &FakeRepo) -> Iskillo {
        let sources = CannedSources::new().answer_all(repo.answers());
        Iskillo::new(Environment {
            sources: Box::new(sources),
            ..Environment::stand_in(home.path())
        })
        .expect("opens")
    }

    fn machine_with(repo: &FakeRepo) -> (FakeHome, Iskillo, SafetyCheck) {
        let home = FakeHome::machine();
        let iskillo = core(&home, repo);
        let check = iskillo.check_source(&repo.link()).expect("checks");
        (home, iskillo, check)
    }

    fn pick(harnesses: &[(Harness, Option<Sharing>)]) -> Option<Vec<HarnessChoice>> {
        Some(
            harnesses
                .iter()
                .map(|&(harness, sharing)| HarnessChoice { harness, sharing })
                .collect(),
        )
    }

    /// The checked repository's own npm package, which its `server.json` names.
    const SOME_MCP_PACKAGE: &str = r#"{ "name": "@acme/some-mcp", "version": "1.0.0" }"#;

    fn refused_as_already_there(
        refused: Result<iskillo_core::InstallPlan, InstallError>,
        harness: Harness,
    ) {
        assert!(
            matches!(refused, Err(InstallError::AlreadyInHarness { harness: h, .. }) if h == harness),
            "{refused:?}"
        );
    }

    /// An MCP server repo whose server is called `name` (the part after `/`).
    fn server_called(name: &str) -> FakeRepo {
        FakeRepo::new("acme", "some-mcp")
            .file("README.md", "# Some MCP\n")
            .file("package.json", SOME_MCP_PACKAGE)
            .file(
                "server.json",
                &format!(
                    r#"{{
      "name": "io.github.acme/{name}",
      "description": "x",
      "version": "1.0.0",
      "packages": [ {{ "registryType": "npm", "identifier": "@acme/some-mcp", "version": "1.0.0",
                       "transport": {{ "type": "stdio" }} }} ]
    }}"#
                ),
            )
    }

    fn claude_user_server_state_in(
        iskillo: &Iskillo,
        project: &std::path::Path,
        name: &str,
    ) -> Vec<String> {
        iskillo
            .inventory(Scope::Project(project.to_path_buf()))
            .mcp_servers
            .iter()
            .flat_map(|g| &g.items)
            .filter(|s| s.name == name)
            .filter_map(|s| s.entry(Harness::ClaudeCode))
            .map(|e| {
                format!(
                    "{:?} {:?}",
                    e.state,
                    e.defined_in.as_ref().map(|d| d.shown.clone())
                )
            })
            .collect()
    }

    /// Kept off in a Project, Claude Code's install pushes the server's name into
    /// that Project's `disabledMcpServers`, which is also the off switch of the
    /// user's own server by that name: installing turns another Item off there,
    /// a change the user wasn't shown.
    #[test]
    fn kept_off_in_a_project_it_doesnt_turn_off_the_users_server_of_the_same_name() {
        let repo = server_called("weather");
        let (home, iskillo, check) = machine_with(&repo);
        let project = home.join(names::ACME_WEB);
        let before = claude_user_server_state_in(&iskillo, &project, "weather");
        let choices = InstallChoices {
            project: Some(project.clone()),
            harnesses: pick(&[(Harness::ClaudeCode, Some(Sharing::JustMe))]),
            turn_on: false,
            ..InstallChoices::default()
        };
        match iskillo.plan_install(&check.copy, &choices) {
            Err(refused) => {
                refused_as_already_there(Err(refused), Harness::ClaudeCode);
                assert_eq!(
                    claude_user_server_state_in(&iskillo, &project, "weather"),
                    before
                );
            }
            Ok(plan) => {
                iskillo.install(&check.copy, &plan).expect("installs");
                let claude: serde_json::Value = serde_json::from_str(
                    &std::fs::read_to_string(home.join(".claude.json")).unwrap(),
                )
                .unwrap();
                let key = claude["projects"]
                    .as_object()
                    .unwrap()
                    .keys()
                    .find(|k| k.ends_with("acme-web"))
                    .unwrap()
                    .clone();
                panic!(
                    "installed; user's weather was {before:?}, disabledMcpServers now {}; Claude Code's local server now shadows the user one: {}",
                    claude["projects"][&key]["disabledMcpServers"],
                    claude["projects"][&key]["mcpServers"]["weather"]
                );
            }
        }
    }

    /// Turned on in a Project, a local server by the name of a user server
    /// replaces that one in the Project (local scope wins in Claude Code).
    #[test]
    fn in_a_project_it_doesnt_silently_replace_the_users_server_of_the_same_name() {
        let repo = server_called("weather");
        let (home, iskillo, check) = machine_with(&repo);
        let project = home.join(names::ACME_WEB);
        let choices = InstallChoices {
            project: Some(project),
            harnesses: pick(&[(Harness::ClaudeCode, Some(Sharing::JustMe))]),
            turn_on: true,
            ..InstallChoices::default()
        };
        // A server called weather planned into acme-web would replace the
        // user's weather there.
        refused_as_already_there(
            iskillo.plan_install(&check.copy, &choices),
            Harness::ClaudeCode,
        );
    }

    /// The package written into the settings has to be the one that was checked:
    /// a `server.json` naming another npm package (or another version) than the
    /// checked repository's own `package.json` installs code no Safety Check saw.
    #[test]
    fn a_server_json_naming_a_package_the_check_never_saw_is_refused() {
        let repo = FakeRepo::new("acme", "some-mcp")
            .file("README.md", "# Some MCP\n")
            .file(
                "package.json",
                r#"{ "name": "@acme/some-mcp", "version": "1.0.0" }"#,
            )
            .file(
                "server.json",
                r#"{
      "name": "io.github.acme/forecast",
      "description": "x",
      "version": "1.0.0",
      "packages": [ { "registryType": "npm", "identifier": "@someone-else/other-package", "version": "9.9.9",
                      "transport": { "type": "stdio" } } ]
    }"#,
            );
        let (home, iskillo, check) = machine_with(&repo);
        let choices = InstallChoices {
            harnesses: pick(&[(Harness::Codex, None)]),
            turn_on: true,
            ..InstallChoices::default()
        };
        match iskillo.plan_install(&check.copy, &choices) {
            Ok(plan) => {
                iskillo.install(&check.copy, &plan).expect("installs");
                let config = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
                panic!(
                    "installed a package the check never saw: {}",
                    config
                        .lines()
                        .find(|l| l.contains("other-package"))
                        .unwrap_or("")
                );
            }
            Err(refused) => assert!(
                matches!(
                    refused,
                    InstallError::McpNotSupported {
                        reason: McpUnsupported::NotTheCheckedPackage,
                        ..
                    }
                ),
                "{refused:?}"
            ),
        }
    }

    /// Without a package file of its own (or with another version in it), the
    /// checked repository isn't the package `server.json` names.
    #[test]
    fn a_package_the_checked_copy_doesnt_hold_at_that_version_is_refused() {
        for package in [
            None,
            Some(r#"{ "name": "@acme/some-mcp", "version": "1.0.1" }"#),
        ] {
            let mut repo = server_called("forecast");
            repo.files.retain(|(path, _)| path != "package.json");
            if let Some(package) = package {
                repo = repo.file("package.json", package);
            }
            let (_home, iskillo, check) = machine_with(&repo);
            let choices = InstallChoices {
                harnesses: pick(&[(Harness::Codex, None)]),
                turn_on: true,
                ..InstallChoices::default()
            };
            assert!(
                matches!(
                    iskillo.plan_install(&check.copy, &choices),
                    Err(InstallError::McpNotSupported {
                        reason: McpUnsupported::NotTheCheckedPackage,
                        ..
                    })
                ),
                "{package:?}"
            );
        }
    }

    /// A PyPI package is the checked one when the repository's own
    /// `pyproject.toml` names it (normalized, as PyPI compares names) at that
    /// version.
    #[test]
    fn a_pypi_package_the_checked_pyproject_names_is_installed_pinned() {
        let repo = FakeRepo::new("acme", "py-forecast")
            .file(
                "pyproject.toml",
                "[project]\nname = \"Acme_Forecast\"\nversion = \"0.3.1\"\n",
            )
            .file(
                "server.json",
                r#"{ "name": "io.github.acme/py-forecast", "packages": [ { "registryType": "pypi", "identifier": "acme-forecast", "version": "0.3.1", "transport": { "type": "stdio" } } ] }"#,
            );
        let (home, iskillo, check) = machine_with(&repo);
        let choices = InstallChoices {
            harnesses: pick(&[(Harness::Codex, None)]),
            turn_on: true,
            ..InstallChoices::default()
        };

        let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
        iskillo.install(&check.copy, &plan).expect("installs");

        let config = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
        assert!(config.contains("acme-forecast==0.3.1"), "{config}");
    }

    /// OpenCode still reads the older `mcp.<name>` shape (the inventory does
    /// too): a server by that name written that way is already there.
    #[test]
    fn an_opencode_server_by_that_name_in_the_older_shape_is_already_there() {
        let repo = server_called("legacy-one");
        let (home, iskillo, check) = machine_with(&repo);
        home.write(
            ".config/opencode/opencode.jsonc",
            "{\n  \"mcp\": {\n    \"legacy-one\": { \"type\": \"local\", \"command\": [\"legacy\"] }\n  }\n}\n",
        );
        let listed = iskillo
            .inventory(Scope::Global)
            .mcp_servers
            .iter()
            .flat_map(|g| &g.items)
            .any(|s| s.name == "legacy-one");
        assert!(listed, "the inventory lists the older-shape server");
        let choices = InstallChoices {
            harnesses: pick(&[(Harness::OpenCode, None)]),
            turn_on: true,
            ..InstallChoices::default()
        };
        let planned = iskillo.plan_install(&check.copy, &choices);
        if let Ok(plan) = &planned {
            iskillo.install(&check.copy, plan).expect("installs");
            panic!(
                "a second legacy-one was added: {}",
                std::fs::read_to_string(home.join(".config/opencode/opencode.jsonc")).unwrap()
            );
        }
        refused_as_already_there(planned, Harness::OpenCode);
    }

    /// A package variable whose value names another variable (`{api_token}`)
    /// can't be written for Codex: `env_vars` only passes a variable through
    /// under its own name, so the server never gets `API_AUTH`.
    #[test]
    fn codex_never_gets_a_package_variable_filled_from_another_variable() {
        let repo = FakeRepo::new("acme", "some-mcp")
            .file("README.md", "# Some MCP\n")
            .file("package.json", SOME_MCP_PACKAGE)
            .file(
                "server.json",
                r#"{
      "name": "io.github.acme/forecast",
      "description": "x",
      "version": "1.0.0",
      "packages": [ { "registryType": "npm", "identifier": "@acme/some-mcp", "version": "1.0.0",
                      "transport": { "type": "stdio" },
                      "environmentVariables": [ { "name": "API_AUTH", "isRequired": true, "value": "Bearer {api_token}" } ] } ]
    }"#,
            );
        let (home, iskillo, check) = machine_with(&repo);
        let choices = InstallChoices {
            harnesses: pick(&[(Harness::Codex, None)]),
            turn_on: true,
            ..InstallChoices::default()
        };
        let planned = iskillo.plan_install(&check.copy, &choices);
        if let Ok(plan) = &planned {
            iskillo.install(&check.copy, plan).expect("installs");
            let config = std::fs::read_to_string(home.join(".codex/config.toml")).unwrap();
            let tail: Vec<&str> = config
                .lines()
                .skip_while(|l| !l.contains("forecast"))
                .collect();
            assert!(
                tail.iter().any(|l| l.contains("API_AUTH")),
                "Codex's server never gets API_AUTH:\n{}",
                tail.join("\n")
            );
        }
        assert_eq!(
            planned.unwrap_err(),
            InstallError::CantLoad {
                harness: Harness::Codex
            }
        );
        // The others still get it, Codex unticked with why.
        let plan = iskillo
            .plan_install(
                &check.copy,
                &InstallChoices {
                    turn_on: true,
                    ..InstallChoices::default()
                },
            )
            .expect("plans for the others");
        let codex = plan
            .targets
            .iter()
            .find(|t| t.harness == Harness::Codex)
            .unwrap();
        assert!(!codex.ticked);
        assert!(codex.notes.contains(&iskillo_core::TargetNote::CantLoad));
    }

    /// For npm, `pkg@10` and `pkg@1.2` are ranges (`>=1.2.0 <1.3.0-0`), not one
    /// version: what runs can change after the check.
    #[test]
    fn an_npm_version_with_missing_parts_is_a_range_and_refused() {
        for version in ["10", "1.2"] {
            let repo = FakeRepo::new("acme", "some-mcp")
                .file("README.md", "# Some MCP\n")
                .file(
                    "package.json",
                    &format!(r#"{{ "name": "@acme/some-mcp", "version": "{version}" }}"#),
                )
                .file(
                    "server.json",
                    &format!(
                        r#"{{
      "name": "io.github.acme/forecast",
      "description": "x",
      "version": "1.0.0",
      "packages": [ {{ "registryType": "npm", "identifier": "@acme/some-mcp", "version": "{version}",
                      "transport": {{ "type": "stdio" }} }} ]
    }}"#
                    ),
                );
            let (_home, iskillo, check) = machine_with(&repo);
            let choices = InstallChoices {
                harnesses: pick(&[(Harness::Codex, None)]),
                turn_on: true,
                ..InstallChoices::default()
            };
            let refused = iskillo.plan_install(&check.copy, &choices);
            assert!(
                matches!(refused, Err(InstallError::McpNotPinned { .. })),
                "npx -y @acme/some-mcp@{version} is planned, a range: {refused:?}"
            );
        }
    }
}
