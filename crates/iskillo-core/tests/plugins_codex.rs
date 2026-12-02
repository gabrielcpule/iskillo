//! Codex's Plugins: the `[plugins."<id>"]` entries in `config.toml`, read
//! with their cache folder, and turned on or off with `enabled` (verified in
//! `codex-rs/config/src/types.rs` and `plugin_edit.rs`). A Project's
//! `.codex/config.toml` can switch them only when Codex trusts the Project,
//! and that file is shared via git.

use iskillo_core::inventory::{NotPossible, ProjectSwitch, Scope, State};
use iskillo_core::plugins::{Contents, NoSwitch, Plugin, PluginTurnError, Plugins};
use iskillo_core::{Environment, Harness, Iskillo, Sharing};
use iskillo_testkit::{FakeHome, names};
use std::fs;

const CODEX: &str = ".codex/config.toml";
/// acme-web's own Codex config, committed with the Project.
const ACME_CODEX: &str = "code/acme-web/.codex/config.toml";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn codex<'a>(plugins: &'a Plugins, key: &str) -> &'a Plugin {
    plugins
        .all()
        .find(|p| p.harness == Harness::Codex && p.key == key)
        .unwrap_or_else(|| panic!("no Codex plugin {key}"))
}

#[test]
fn lists_codex_plugins_from_config_with_version_contents_and_state() {
    let home = FakeHome::machine();

    let plugins = open(&home).plugins(Scope::Global);

    assert!(plugins.harnesses.contains(&Harness::Codex));
    let lint = codex(&plugins, "lint-pack@acme-tools");
    assert_eq!(lint.version.as_deref(), Some("1.4.0"));
    assert_eq!(lint.state, State::On);
    assert_eq!(
        lint.contents,
        Contents {
            skills: 1,
            mcp_servers: 1,
            hooks: 1,
            ..Contents::default()
        }
    );
    assert_eq!(lint.hook_events, ["SessionStart"]);
    let group = plugins
        .groups
        .iter()
        .find(|g| g.id == "codex:acme-tools")
        .unwrap();
    assert_eq!(
        group.repository.as_deref(),
        Some("https://github.com/acme-labs/acme-tools.git")
    );

    let notes = codex(&plugins, "notes-sync@acme-tools");
    assert_eq!(notes.state, State::Off);
    assert_eq!(notes.version.as_deref(), Some("local"));
}

#[test]
fn a_plugin_installed_from_a_chatgpt_account_is_shown_without_a_switch() {
    let home = FakeHome::machine();

    let plugins = open(&home).plugins(Scope::Global);

    let remote = codex(&plugins, "visualize@openai-curated-remote");
    assert_eq!(remote.no_switch, Some(NoSwitch::CodexRemotePlugin));
    assert_eq!(remote.state, State::On);
}

#[test]
fn plugins_default_off_turns_off_every_plugin_without_its_own_setting() {
    let home = FakeHome::machine();
    let config = read(&home, CODEX);
    home.write(
        CODEX,
        &config.replace(
            "[plugins.\"lint-pack@acme-tools\"]\nenabled = true\n",
            "[plugins._default]\nenabled = false\n\n[plugins.\"lint-pack@acme-tools\"]\n",
        ),
    );

    let plugins = open(&home).plugins(Scope::Global);

    assert_eq!(codex(&plugins, "lint-pack@acme-tools").state, State::Off);
    assert!(!plugins.all().any(|p| p.key.starts_with("_default")));
}

#[test]
fn turning_a_codex_plugin_off_writes_enabled_false_and_on_again_is_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, CODEX);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_plugin("lint-pack@acme-tools", Harness::Codex, Scope::Global, false)
        .expect("plans");
    assert_eq!(plan.summary, "Turn off lint-pack in Codex everywhere.");
    iskillo.apply(&plan).expect("applies");
    assert_eq!(
        read(&home, CODEX),
        original.replace(
            "[plugins.\"lint-pack@acme-tools\"]\nenabled = true",
            "[plugins.\"lint-pack@acme-tools\"]\nenabled = false"
        )
    );
    assert_eq!(
        codex(&iskillo.plugins(Scope::Global), "lint-pack@acme-tools").state,
        State::Off
    );

    let on = iskillo
        .plan_turn_plugin("lint-pack@acme-tools", Harness::Codex, Scope::Global, true)
        .expect("plans");
    iskillo.apply(&on).expect("applies");
    assert_eq!(read(&home, CODEX), original);
}

#[test]
fn turning_on_keeps_the_comment_on_the_line() {
    let home = FakeHome::machine();
    let original = read(&home, CODEX);
    let iskillo = open(&home);

    let id = iskillo
        .apply(
            &iskillo
                .plan_turn_plugin("notes-sync@acme-tools", Harness::Codex, Scope::Global, true)
                .expect("plans"),
        )
        .expect("applies")
        .id;

    assert!(
        read(&home, CODEX).contains("enabled = true # too chatty"),
        "{}",
        read(&home, CODEX)
    );
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, CODEX), original);
}

#[test]
fn a_remote_plugin_is_refused() {
    let home = FakeHome::machine();

    let refused = open(&home).plan_turn_plugin(
        "visualize@openai-curated-remote",
        Harness::Codex,
        Scope::Global,
        false,
    );

    assert!(
        matches!(
            refused,
            Err(PluginTurnError::NoSwitch {
                reason: NoSwitch::CodexRemotePlugin,
                ..
            })
        ),
        "{refused:?}"
    );
}

#[test]
fn in_a_trusted_project_it_saves_in_the_projects_shared_codex_config() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let scope = || Scope::Project(home.join(names::ACME_WEB));

    let lint = iskillo.plugins(scope());
    let setting = codex(&lint, "lint-pack@acme-tools")
        .project
        .clone()
        .expect("a project setting");
    assert_eq!(
        setting.switch,
        ProjectSwitch::Saves {
            sharing: Sharing::SharedViaGit,
            choices: vec![Sharing::SharedViaGit]
        }
    );

    let original = read(&home, ACME_CODEX);
    let plan = iskillo
        .plan_turn_plugin_as(
            "lint-pack@acme-tools",
            Harness::Codex,
            scope(),
            false,
            Sharing::SharedViaGit,
        )
        .expect("plans");
    assert_eq!(plan.steps[0].sharing, Some(Sharing::SharedViaGit));
    let id = iskillo.apply(&plan).expect("applies").id;

    assert_eq!(
        read(&home, ACME_CODEX),
        format!("{original}\n[plugins.\"lint-pack@acme-tools\"]\nenabled = false\n")
    );
    let here = codex(&iskillo.plugins(scope()), "lint-pack@acme-tools").clone();
    assert_eq!(here.state, State::Off);
    assert_eq!(
        here.project.and_then(|p| p.set_here),
        Some(Sharing::SharedViaGit)
    );
    assert_eq!(
        codex(&iskillo.plugins(Scope::Global), "lint-pack@acme-tools").state,
        State::On
    );

    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, ACME_CODEX), original);
}

#[test]
fn codex_cant_save_a_plugin_setting_just_for_you_in_a_project() {
    let home = FakeHome::machine();

    let refused = open(&home).plan_turn_plugin_as(
        "lint-pack@acme-tools",
        Harness::Codex,
        Scope::Project(home.join(names::ACME_WEB)),
        false,
        Sharing::JustMe,
    );

    assert_eq!(
        refused,
        Err(PluginTurnError::SharingNotPossible {
            harness: Harness::Codex,
            sharing: Sharing::JustMe
        })
    );
}

#[test]
fn in_a_project_codex_doesnt_trust_there_is_no_project_switch() {
    let home = FakeHome::machine();
    home.write("code/untrusted/README.md", "# untrusted\n");

    let plugins = open(&home).plugins(Scope::Project(home.join("code/untrusted")));

    assert_eq!(
        codex(&plugins, "lint-pack@acme-tools")
            .project
            .as_ref()
            .unwrap()
            .switch,
        ProjectSwitch::NotPossible {
            reason: NotPossible::CodexProjectNotTrusted
        }
    );
}

#[test]
fn a_projects_default_applies_only_where_no_setting_is_explicit() {
    let home = FakeHome::machine();
    home.write(ACME_CODEX, "[plugins._default]\nenabled = false\n");
    let config = read(&home, CODEX);
    home.write(
        CODEX,
        &config.replace("enabled = false # too chatty", "# on by default"),
    );
    let iskillo = open(&home);
    let scope = || Scope::Project(home.join(names::ACME_WEB));

    let plugins = iskillo.plugins(scope());
    assert_eq!(codex(&plugins, "lint-pack@acme-tools").state, State::On);
    assert_eq!(codex(&plugins, "notes-sync@acme-tools").state, State::Off);

    // Turning it on there has to outweigh the Project's default.
    let on = iskillo
        .plan_turn_plugin_as(
            "notes-sync@acme-tools",
            Harness::Codex,
            scope(),
            true,
            Sharing::SharedViaGit,
        )
        .unwrap();
    iskillo.apply(&on).unwrap();
    assert_eq!(
        codex(&iskillo.plugins(scope()), "notes-sync@acme-tools").state,
        State::On
    );
}
