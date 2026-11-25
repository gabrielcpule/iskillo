//! OpenCode's Plugins (OpenCode 2.x): packages and files listed in
//! `plugins` (or the older `plugin`) and files in its `plugins` folders,
//! turned off with a `-<id>` directive in `plugins` and on again by removing
//! it. A Project's settings file is shared via git.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::plugins::{Plugin, Plugins};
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
fn lists_npm_and_folder_plugins_as_code_that_runs_in_opencode() {
    let home = FakeHome::machine();

    let plugins = open(&home).plugins(Scope::Global);

    let wakatime = opencode(&plugins, "opencode-wakatime");
    assert_eq!(wakatime.version.as_deref(), Some("1.2.0"));
    assert_eq!(wakatime.marketplace, "npm");
    assert_eq!(wakatime.state, State::On);
    assert!(wakatime.runs_code);
    let notify = opencode(&plugins, "notify");
    assert_eq!(notify.marketplace, "files");
    assert_eq!(notify.state, State::On);
}

#[test]
fn a_minus_directive_turns_a_plugin_off_and_a_later_add_turns_it_back_on() {
    let home = FakeHome::machine();
    let config = read(&home, OPENCODE);
    home.write(
        OPENCODE,
        &config.replace(
            "\"plugins\": [\"opencode-wakatime@1.2.0\"],",
            "\"plugins\": [\"opencode-wakatime@1.2.0\", \"-*\", \"notify\"],",
        ),
    );

    let plugins = open(&home).plugins(Scope::Global);

    assert_eq!(opencode(&plugins, "opencode-wakatime").state, State::Off);
    assert_eq!(opencode(&plugins, "notify").state, State::On);
}

#[test]
fn turning_off_appends_a_minus_directive_and_on_again_is_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, OPENCODE);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn_plugin("notify", Harness::OpenCode, Scope::Global, false)
        .expect("plans");
    assert_eq!(plan.summary, "Turn off notify in OpenCode everywhere.");
    let id = iskillo.apply(&plan).expect("applies").id;
    assert!(
        read(&home, OPENCODE).contains("\"plugins\": [\"opencode-wakatime@1.2.0\", \"-notify\"]"),
        "{}",
        read(&home, OPENCODE)
    );
    assert_eq!(
        opencode(&iskillo.plugins(Scope::Global), "notify").state,
        State::Off
    );
    // The file is still there: Turn off never removes a Plugin.
    assert!(home.join(".config/opencode/plugins/notify.ts").is_file());

    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, OPENCODE), original);

    iskillo
        .apply(
            &iskillo
                .plan_turn_plugin("opencode-wakatime", Harness::OpenCode, Scope::Global, false)
                .unwrap(),
        )
        .unwrap();
    iskillo
        .apply(
            &iskillo
                .plan_turn_plugin("opencode-wakatime", Harness::OpenCode, Scope::Global, true)
                .unwrap(),
        )
        .unwrap();
    assert_eq!(read(&home, OPENCODE), original);
}

#[test]
fn in_a_project_it_saves_in_the_projects_opencode_settings_shared_via_git() {
    let home = FakeHome::machine();
    let original = read(&home, "code/notes-cli/opencode.jsonc");
    let iskillo = open(&home);
    let scope = || Scope::Project(home.join(names::NOTES_CLI));

    let plan = iskillo
        .plan_turn_plugin("opencode-wakatime", Harness::OpenCode, scope(), false)
        .expect("plans");
    assert_eq!(plan.steps[0].sharing, Some(Sharing::SharedViaGit));
    iskillo.apply(&plan).expect("applies");

    assert!(read(&home, "code/notes-cli/opencode.jsonc").contains("\"-opencode-wakatime\""));
    let here = opencode(&iskillo.plugins(scope()), "opencode-wakatime").clone();
    assert_eq!(here.state, State::Off);
    assert_eq!(
        here.project.and_then(|p| p.set_here),
        Some(Sharing::SharedViaGit)
    );
    assert_eq!(
        opencode(&iskillo.plugins(Scope::Global), "opencode-wakatime").state,
        State::On
    );

    iskillo
        .apply(
            &iskillo
                .plan_turn_plugin("opencode-wakatime", Harness::OpenCode, scope(), true)
                .unwrap(),
        )
        .unwrap();
    assert_eq!(read(&home, "code/notes-cli/opencode.jsonc"), original);
}
