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
            let claude: serde_json::Value =
                serde_json::from_str(&std::fs::read_to_string(home.join(".claude.json")).unwrap())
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

/// After installing a Claude Code Plugin, the normal Plugin switch works on it.
#[test]
fn an_installed_claude_code_plugin_switches_with_the_normal_switch() {
    let repo = FakeRepo::new("acme", "meeting-notes")
        .file(
            ".claude-plugin/plugin.json",
            r#"{ "name": "meeting-notes", "version": "2.1.0", "description": "Takes notes." }"#,
        )
        .file("commands/summarize.md", "Summarize.\n");
    let (_home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None), (Harness::Codex, None)]),
        turn_on: true,
        ..InstallChoices::default()
    };
    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
    iskillo.install(&check.copy, &plan).expect("installs");
    for (id, harness) in [
        ("claude:meeting-notes@iskillo", Harness::ClaudeCode),
        ("codex:meeting-notes@iskillo", Harness::Codex),
    ] {
        let off = iskillo
            .plan_turn_plugin(id, harness, Scope::Global, false)
            .expect("plans off");
        iskillo.apply(&off).expect("off");
        let state = iskillo
            .plugins(Scope::Global)
            .all()
            .find(|p| p.id == id)
            .map(|p| format!("{:?}", p.state));
        assert_eq!(state.as_deref(), Some("Off"), "{id}");
    }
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
