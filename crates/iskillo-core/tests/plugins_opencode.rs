//! OpenCode's Plugins (OpenCode 2.x): packages and folders listed in
//! `plugins` (or the older `plugin`) and files in its `plugins` folders,
//! turned off with a `-<id>` directive in `plugins` and on again by removing
//! it. The id is the one the Plugin's code exports, so a switch is offered
//! only where iskillo can read it without running the code. A Project's
//! settings file is shared via git.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::plugins::{NoSwitch, Plugin, PluginTurnError, Plugins};
use iskillo_core::{Environment, Harness, Iskillo, Sharing};
use iskillo_testkit::{FakeHome, names};
use std::fs;

const OPENCODE: &str = ".config/opencode/opencode.jsonc";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn opencode<'a>(plugins: &'a Plugins, key: &str) -> &'a Plugin {
    plugins
        .all()
        .find(|p| p.harness == Harness::OpenCode && p.key == key)
        .unwrap_or_else(|| {
            panic!(
                "no OpenCode plugin {key} in {:?}",
                plugins.all().map(|p| &p.key).collect::<Vec<_>>()
            )
        })
}

#[test]
fn lists_packages_and_files_as_code_that_runs_in_opencode() {
    let home = FakeHome::machine();

    let plugins = open(&home).plugins(Scope::Global);

    let wakatime = opencode(&plugins, "opencode-wakatime");
    assert_eq!(wakatime.version.as_deref(), Some("1.2.0"));
    assert_eq!(wakatime.marketplace, "npm");
    assert_eq!(wakatime.state, State::On);
    assert!(wakatime.runs_code);
    // Known by the id its code exports, not by its file's name.
    let notify = opencode(&plugins, "acme.notify");
    assert_eq!(notify.marketplace, "files");
    assert_eq!(notify.state, State::On);
    assert_eq!(notify.no_switch, None);
}

#[test]
fn a_plugin_whose_id_cant_be_read_has_no_switch_and_says_why() {
    let home = FakeHome::machine();
    home.write(
        ".config/opencode/plugins/computed.ts",
        "const id = \"a\" + \"b\"\nexport default { id, tool: { id: \"not-this\" } }\n",
    );
    let original = read(&home, OPENCODE);
    let iskillo = open(&home);

    let plugins = iskillo.plugins(Scope::Global);

    // `-<id>` needs the id the code exports: a package's isn't in its name.
    for key in ["opencode-wakatime", "computed"] {
        assert_eq!(
            opencode(&plugins, key).no_switch,
            Some(NoSwitch::OpenCodeIdUnknown),
            "{key}"
        );
        for scope in [Scope::Global, Scope::Project(home.join(names::NOTES_CLI))] {
            let refused = iskillo.plan_turn_plugin(key, Harness::OpenCode, scope, false);
            assert!(
                matches!(
                    refused,
                    Err(PluginTurnError::NoSwitch {
                        reason: NoSwitch::OpenCodeIdUnknown,
                        ..
                    })
                ),
                "{refused:?}"
            );
        }
    }
    assert_eq!(read(&home, OPENCODE), original);
}

#[test]
fn a_minus_directive_turns_a_plugin_off_and_a_later_id_turns_it_back_on() {
    let home = FakeHome::machine();
    let config = read(&home, OPENCODE);
    home.write(
        OPENCODE,
        &config.replace(
            "\"plugins\": [\"opencode-wakatime@1.2.0\"],",
            "\"plugins\": [\"opencode-wakatime@1.2.0\", \"-*\", \"acme.*\"],",
        ),
    );

    let plugins = open(&home).plugins(Scope::Global);

    assert_eq!(opencode(&plugins, "opencode-wakatime").state, State::Off);
    assert_eq!(opencode(&plugins, "acme.notify").state, State::On);
    // Selectors pick Plugins; they aren't Plugins themselves.
    assert!(!plugins.all().any(|p| p.key.contains('*')));
}

#[test]
fn turning_off_appends_a_minus_directive_and_on_again_is_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, OPENCODE);
    let iskillo = open(&home);
    let turn = |on| {
        let plan = iskillo
            .plan_turn_plugin("acme.notify", Harness::OpenCode, Scope::Global, on)
            .expect("plans");
        iskillo.apply(&plan).expect("applies").id
    };

    let id = turn(false);
    assert_eq!(
        read(&home, OPENCODE),
        original.replace(
            "[\"opencode-wakatime@1.2.0\"]",
            "[\"opencode-wakatime@1.2.0\", \"-acme.notify\"]"
        )
    );
    assert_eq!(
        opencode(&iskillo.plugins(Scope::Global), "acme.notify").state,
        State::Off
    );
    // The file is still there: Turn off never removes a Plugin.
    assert!(home.join(".config/opencode/plugins/notify.ts").is_file());

    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, OPENCODE), original);

    turn(false);
    turn(true);
    assert_eq!(read(&home, OPENCODE), original);
}

#[test]
fn in_a_project_it_saves_in_the_projects_opencode_settings_shared_via_git() {
    let home = FakeHome::machine();
    let original = read(&home, "code/notes-cli/opencode.jsonc");
    let iskillo = open(&home);
    let scope = || Scope::Project(home.join(names::NOTES_CLI));

    let plan = iskillo
        .plan_turn_plugin("acme.notify", Harness::OpenCode, scope(), false)
        .expect("plans");
    assert_eq!(plan.steps[0].sharing, Some(Sharing::SharedViaGit));
    iskillo.apply(&plan).expect("applies");

    assert!(read(&home, "code/notes-cli/opencode.jsonc").contains("\"-acme.notify\""));
    let here = opencode(&iskillo.plugins(scope()), "acme.notify").clone();
    assert_eq!(here.state, State::Off);
    assert_eq!(
        here.project.and_then(|p| p.set_here),
        Some(Sharing::SharedViaGit)
    );
    assert_eq!(
        opencode(&iskillo.plugins(Scope::Global), "acme.notify").state,
        State::On
    );

    iskillo
        .apply(
            &iskillo
                .plan_turn_plugin("acme.notify", Harness::OpenCode, scope(), true)
                .unwrap(),
        )
        .unwrap();
    assert_eq!(read(&home, "code/notes-cli/opencode.jsonc"), original);
}

#[test]
fn turning_one_on_in_a_project_writes_its_id_never_a_path_in_the_users_home() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let off = iskillo
        .plan_turn_plugin("acme.notify", Harness::OpenCode, Scope::Global, false)
        .unwrap();
    iskillo.apply(&off).unwrap();

    let on = iskillo
        .plan_turn_plugin(
            "acme.notify",
            Harness::OpenCode,
            Scope::Project(home.join(names::NOTES_CLI)),
            true,
        )
        .unwrap();
    iskillo.apply(&on).unwrap();

    let shared = read(&home, "code/notes-cli/opencode.jsonc");
    assert!(shared.contains("\"acme.notify\""), "{shared}");
    assert!(!shared.contains("notify.ts"), "{shared}");
}
