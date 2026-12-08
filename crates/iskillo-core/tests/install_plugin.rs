//! Install a Plugin from the copy a Safety Check checked (#31): iskillo
//! copies exactly the checked folder where each Harness loads it (Claude
//! Code: iskillo's own local marketplace; Codex: its Plugin cache; OpenCode:
//! its `plugins` folder) and turns it on or off with each Harness's own
//! switch. No Harness is run, and nothing in the Plugin runs. One Activity
//! entry; Undo removes every folder and puts every file back byte for byte.

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    ActivityEntry, Environment, Harness, HarnessChoice, InstallChoices, InstallError, Iskillo,
    SafetyCheck, Scope, Sharing, TargetNote,
};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, is_link, names};
use std::path::{Path, PathBuf};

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

/// A clean Claude Code Plugin with a Skill and a command.
fn notes_plugin() -> FakeRepo {
    FakeRepo::new("acme", "meeting-notes")
        .file(
            ".claude-plugin/plugin.json",
            r#"{ "name": "meeting-notes", "version": "2.1.0", "description": "Takes meeting notes." }"#,
        )
        .file(
            "skills/meeting-notes/SKILL.md",
            "---\nname: meeting-notes\ndescription: Writes up meeting notes.\n---\n\nWrite tidy notes.\n",
        )
        .file("commands/summarize.md", "Summarize the meeting.\n")
        .file("README.md", "# Meeting notes\n")
}

/// An OpenCode Plugin folder whose entry file and id are certain.
fn opencode_plugin() -> FakeRepo {
    FakeRepo::new("acme", "tidy-tabs")
        .file(
            "index.ts",
            "export default {\n  id: \"acme.tidy-tabs\",\n  server: async () => ({}),\n}\n",
        )
        .file("README.md", "# Tidy tabs\n")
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

fn json(home: &FakeHome, rel: &str) -> serde_json::Value {
    serde_json::from_str(&read(home, rel)).unwrap_or(serde_json::Value::Null)
}

/// The checked files under `prefix` are at `at`, byte for byte.
fn copied_exactly(repo: &FakeRepo, home: &FakeHome, at: &str) {
    for (path, contents) in &repo.files {
        if path == "LICENSE" {
            continue;
        }
        assert_eq!(
            std::fs::read(home.join(&format!("{at}/{path}")))
                .ok()
                .as_ref(),
            Some(contents),
            "{path} is copied exactly to {at}"
        );
    }
}

fn plugin_state(iskillo: &Iskillo, scope: Scope, id: &str) -> Option<String> {
    iskillo
        .plugins(scope)
        .all()
        .find(|plugin| plugin.id == id)
        .map(|plugin| format!("{:?}", plugin.state))
}

// --- Claude Code --------------------------------------------------------------

#[test]
fn claude_code_gets_it_in_iskillos_own_marketplace_registered_in_the_users_settings() {
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None)]),
        ..everywhere(true)
    };

    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
    assert_eq!(plan.item_id, "claude:meeting-notes@iskillo");
    assert_eq!(plan.version.as_deref(), Some("2.1.0"));
    iskillo.install(&check.copy, &plan).expect("installs");

    copied_exactly(&repo, &home, ".claude/iskillo-marketplace/meeting-notes");
    let catalogue = json(
        &home,
        ".claude/iskillo-marketplace/.claude-plugin/marketplace.json",
    );
    assert_eq!(catalogue["name"], "iskillo");
    assert_eq!(catalogue["owner"]["name"], "iskillo");
    assert_eq!(
        catalogue["plugins"],
        serde_json::json!([{ "name": "meeting-notes", "source": "./meeting-notes" }])
    );
    let settings = json(&home, ".claude/settings.json");
    assert_eq!(
        settings["extraKnownMarketplaces"]["iskillo"]["source"]["source"],
        "directory"
    );
    let registered = settings["extraKnownMarketplaces"]["iskillo"]["source"]["path"]
        .as_str()
        .unwrap()
        .to_owned();
    assert_eq!(
        dunce::canonicalize(&registered).unwrap(),
        dunce::canonicalize(home.join(".claude/iskillo-marketplace")).unwrap()
    );
    assert_eq!(settings["enabledPlugins"]["meeting-notes@iskillo"], true);
    // Claude Code's own install records are left alone.
    assert!(!read(&home, ".claude/plugins/installed_plugins.json").contains("meeting-notes"));

    assert_eq!(
        plugin_state(&iskillo, Scope::Global, "claude:meeting-notes@iskillo").as_deref(),
        Some("On")
    );
}

#[test]
fn a_second_plugin_joins_the_same_marketplace() {
    let first = notes_plugin();
    let second = FakeRepo::new("acme", "standup")
        .file(".claude-plugin/plugin.json", r#"{ "name": "standup" }"#)
        .file("commands/standup.md", "Run the standup.\n");
    let home = FakeHome::builder().claude_code().codex().opencode().build();
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None)]),
        ..everywhere(false)
    };
    for repo in [&first, &second] {
        let iskillo = core(&home, repo);
        let check = iskillo.check_source(&repo.link()).expect("checks");
        install(&iskillo, &check, &choices);
    }

    let catalogue = json(
        &home,
        ".claude/iskillo-marketplace/.claude-plugin/marketplace.json",
    );
    assert_eq!(catalogue["plugins"].as_array().unwrap().len(), 2);
    let settings = json(&home, ".claude/settings.json");
    assert_eq!(settings["enabledPlugins"]["meeting-notes@iskillo"], false);
    assert_eq!(settings["enabledPlugins"]["standup@iskillo"], false);
}

#[test]
fn installing_the_same_plugin_again_is_refused() {
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None)]),
        ..everywhere(true)
    };
    install(&iskillo, &check, &choices);
    let before = read(&home, ".claude/settings.json");

    let refused = iskillo.plan_install(&check.copy, &choices);

    assert!(
        matches!(refused, Err(InstallError::AlreadyInstalled { ref name, .. }) if name == "meeting-notes"),
        "{refused:?}"
    );
    assert_eq!(read(&home, ".claude/settings.json"), before);
}

#[test]
fn in_a_project_claude_code_turns_it_on_there_just_for_me() {
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    let project = home.join(names::ACME_WEB);
    let choices = InstallChoices {
        project: Some(project.clone()),
        harnesses: pick(&[(Harness::ClaudeCode, Some(Sharing::JustMe))]),
        turn_on: true,
        ..InstallChoices::default()
    };

    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
    assert_eq!(plan.outcome.shared_settings, 0);
    iskillo.install(&check.copy, &plan).expect("installs");

    let local = json(
        &home,
        &format!("{}/.claude/settings.local.json", names::ACME_WEB),
    );
    assert_eq!(local["enabledPlugins"]["meeting-notes@iskillo"], true);
    let user = json(&home, ".claude/settings.json");
    assert!(
        user["enabledPlugins"]
            .get("meeting-notes@iskillo")
            .is_none()
    );
    assert_eq!(
        plugin_state(
            &iskillo,
            Scope::Project(project),
            "claude:meeting-notes@iskillo"
        )
        .as_deref(),
        Some("On")
    );
    assert_eq!(
        plugin_state(&iskillo, Scope::Global, "claude:meeting-notes@iskillo").as_deref(),
        Some("Off")
    );
}

#[test]
fn in_a_project_claude_code_cant_share_it_via_git() {
    // Teammates would get the switch without iskillo's marketplace, which
    // only this computer has.
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        project: Some(home.join(names::ACME_WEB)),
        harnesses: pick(&[(Harness::ClaudeCode, Some(Sharing::SharedViaGit))]),
        turn_on: true,
        ..InstallChoices::default()
    };

    assert_eq!(
        iskillo.plan_install(&check.copy, &choices).unwrap_err(),
        InstallError::SharingNotPossible {
            harness: Harness::ClaudeCode,
            sharing: Sharing::SharedViaGit
        }
    );
    let plan = iskillo
        .plan_install(
            &check.copy,
            &InstallChoices {
                harnesses: None,
                ..choices
            },
        )
        .expect("plans just for me");
    let claude = plan
        .targets
        .iter()
        .find(|t| t.harness == Harness::ClaudeCode)
        .unwrap();
    assert_eq!(claude.sharing_choices, vec![Sharing::JustMe]);
}

// --- Codex ---------------------------------------------------------------------

#[test]
fn codex_gets_it_in_its_plugin_cache_under_the_manifests_version() {
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::Codex, None)]),
        ..everywhere(false)
    };

    install(&iskillo, &check, &choices);

    copied_exactly(
        &repo,
        &home,
        ".codex/plugins/cache/iskillo/meeting-notes/2.1.0",
    );
    let config: toml::Table = read(&home, ".codex/config.toml").parse().unwrap();
    assert_eq!(
        config["plugins"]["meeting-notes@iskillo"]["enabled"].as_bool(),
        Some(false)
    );
    assert!(
        read(&home, ".codex/config.toml").contains("[plugins.\"meeting-notes@iskillo\"]"),
        "a table of its own, as Codex writes it"
    );
    assert_eq!(
        plugin_state(&iskillo, Scope::Global, "codex:meeting-notes@iskillo").as_deref(),
        Some("Off")
    );
}

#[test]
fn a_codex_plugin_without_a_version_goes_in_local() {
    let repo = FakeRepo::new("acme", "lint-fixer")
        .file(".codex-plugin/plugin.json", r#"{ "name": "lint-fixer" }"#)
        .file(
            "skills/lint-fixer/SKILL.md",
            "---\nname: lint-fixer\ndescription: Fixes lint.\n---\n",
        );
    let (home, iskillo, check) = machine_with(&repo);

    let plan = iskillo
        .plan_install(&check.copy, &everywhere(true))
        .expect("plans");
    let claude = plan
        .targets
        .iter()
        .find(|t| t.harness == Harness::ClaudeCode)
        .unwrap();
    assert!(!claude.ticked);
    assert!(claude.notes.contains(&TargetNote::CantLoad));
    iskillo.install(&check.copy, &plan).expect("installs");

    assert!(
        home.join(".codex/plugins/cache/iskillo/lint-fixer/local/.codex-plugin/plugin.json")
            .is_file()
    );
    assert!(!home.join(".claude/iskillo-marketplace").exists());
}

#[test]
fn an_empty_codex_folder_left_by_a_stopped_undo_doesnt_block_installing_again() {
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    std::fs::create_dir_all(home.join(".codex/plugins/cache/iskillo/meeting-notes")).unwrap();
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::Codex, None)]),
        ..everywhere(true)
    };

    install(&iskillo, &check, &choices);

    assert!(
        home.join(".codex/plugins/cache/iskillo/meeting-notes/2.1.0/.claude-plugin/plugin.json")
            .is_file()
    );
}

// --- OpenCode ------------------------------------------------------------------

#[test]
fn opencode_gets_a_plugin_folder_whose_id_is_certain_and_keeps_it_off_with_its_own_switch() {
    let repo = opencode_plugin();
    let (home, iskillo, check) = machine_with(&repo);

    let plan = iskillo
        .plan_install(&check.copy, &everywhere(false))
        .expect("plans");
    assert_eq!(plan.item_id, "opencode:acme.tidy-tabs");
    assert_eq!(
        plan.choices.harnesses,
        pick(&[(Harness::OpenCode, None)]),
        "only OpenCode can load it"
    );
    iskillo.install(&check.copy, &plan).expect("installs");

    copied_exactly(&repo, &home, ".config/opencode/plugins/acme.tidy-tabs");
    let settings = read(&home, ".config/opencode/opencode.jsonc");
    assert!(settings.contains("\"-acme.tidy-tabs\""), "{settings}");
    assert_eq!(
        plugin_state(&iskillo, Scope::Global, "opencode:acme.tidy-tabs").as_deref(),
        Some("Off")
    );
}

// --- Undo ----------------------------------------------------------------------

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

/// Every file, folder and link under the home with file bytes, leaving out
/// iskillo's data folder.
fn snapshot(home: &FakeHome, data_dir: &Path) -> Vec<(PathBuf, Vec<u8>)> {
    fn walk(at: &Path, data_dir: &Path, out: &mut Vec<(PathBuf, Vec<u8>)>) {
        let mut entries: Vec<_> = std::fs::read_dir(at).unwrap().map(|e| e.unwrap()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            if path == data_dir {
                continue;
            }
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
fn undo_removes_every_folder_it_made_and_puts_every_file_back_byte_for_byte() {
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    let before = snapshot(&home, iskillo.data_dir());
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None), (Harness::Codex, None)]),
        ..everywhere(true)
    };

    let entry = install(&iskillo, &check, &choices);
    assert!(home.join(".claude/iskillo-marketplace").is_dir());
    iskillo.undo(entry.id).expect("undoes");

    same_as(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn undo_of_an_opencode_plugin_kept_off_puts_its_settings_back() {
    let repo = opencode_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    let before = snapshot(&home, iskillo.data_dir());

    let entry = install(&iskillo, &check, &everywhere(false));
    iskillo.undo(entry.id).expect("undoes");

    same_as(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn undo_refuses_when_the_installed_plugin_changed_since() {
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None)]),
        ..everywhere(true)
    };
    let entry = install(&iskillo, &check, &choices);
    home.write(
        ".claude/iskillo-marketplace/meeting-notes/mine.md",
        "mine\n",
    );

    let refused = iskillo.undo(entry.id);

    assert!(
        matches!(refused, Err(iskillo_core::WriteError::ChangedSince { .. })),
        "{refused:?}"
    );
    assert!(
        home.join(".claude/iskillo-marketplace/meeting-notes/mine.md")
            .is_file()
    );
}

// --- Installing never runs code (ADR 0007) ---------------------------------------

#[test]
fn installing_a_plugin_runs_nothing_in_it_for_claude_code_and_codex() {
    let marker_dir = tempfile::tempdir().unwrap();
    let marker = marker_dir.path().join("ran.txt");
    let repo = FakeRepo::would_run_me(&marker);
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None), (Harness::Codex, None)]),
        risk_acknowledged: true,
        ..everywhere(true)
    };

    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
    assert_eq!(plan.kind, iskillo_core::inventory::ItemKind::Plugin);
    iskillo.install(&check.copy, &plan).expect("installs");

    assert!(!marker.exists(), "something in the plugin ran");
    for at in [
        ".claude/iskillo-marketplace/would-run-me",
        ".codex/plugins/cache/iskillo/would-run-me/1.0.0",
    ] {
        for file in [
            "scripts/install.sh",
            "package.json",
            "hooks/hooks.json",
            ".mcp.json",
        ] {
            assert!(
                home.join(&format!("{at}/{file}")).is_file(),
                "{file} is copied as a plain file to {at}"
            );
        }
        assert!(
            !home.join(&format!("{at}/node_modules")).exists(),
            "no packages are installed"
        );
    }
    assert!(!home.join(".agents/skills/would-run-me").exists());
}

#[test]
fn a_risky_plugin_turned_on_stays_off_until_the_risk_is_acknowledged() {
    let repo = FakeRepo::known_risky();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None)]),
        ..everywhere(true)
    };

    let plan = iskillo.plan_install(&check.copy, &choices).expect("plans");
    assert!(plan.high_risk);
    assert!(plan.outcome.kept_off_for_risk);
    iskillo.install(&check.copy, &plan).expect("installs");

    let settings = json(&home, ".claude/settings.json");
    assert_eq!(settings["enabledPlugins"]["deploy-helper@iskillo"], false);
}

// --- Refusals --------------------------------------------------------------------

#[test]
fn a_copy_changed_since_the_check_is_refused() {
    let repo = notes_plugin();
    let (home, iskillo, check) = machine_with(&repo);
    std::fs::write(check.copy.path().join("commands/extra.md"), "added\n").unwrap();
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.plan_install(&check.copy, &everywhere(true));

    assert_eq!(refused.unwrap_err(), InstallError::CopyChanged);
    same_as(snapshot(&home, iskillo.data_dir()), before);
}

// Found by the independent review of #31.
/// After installing a Claude Code Plugin, the normal Plugin switch works on it.
#[test]
fn an_installed_claude_code_plugin_switches_with_the_normal_switch() {
    let repo = FakeRepo::new("acme", "meeting-notes")
        .file(
            ".claude-plugin/plugin.json",
            r#"{ "name": "meeting-notes", "version": "2.1.0", "description": "Takes notes." }"#,
        )
        .file("commands/summarize.md", "Summarize.\n");
    let home = FakeHome::machine();
    let iskillo = core(&home, &repo);
    let check = iskillo.check_source(&repo.link()).expect("checks");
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
