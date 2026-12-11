//! `$CODEX_HOME` and `$XDG_CONFIG_HOME` (#84, #46): Codex keeps what it
//! keeps in `~/.codex` in `$CODEX_HOME` instead, and OpenCode its
//! `~/.config/opencode` in `$XDG_CONFIG_HOME/opencode`. With them set
//! (`Environment::codex_home`, `Environment::xdg_config_home`), iskillo reads
//! and writes there, exactly as it does in the default folders, and never
//! touches the default ones.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    Environment, Harness, HarnessChoice, InstallChoices, Iskillo, SafetyCheck, SetupFindingKind,
    WriteError,
};
use iskillo_testkit::catalogs::{self, QUERY};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, LinkTarget, is_link, names};
use serde::Serialize;
use serde_json::Value;
use std::fs;
use std::path::{MAIN_SEPARATOR as SEP, Path, PathBuf};

/// Where the moved machine keeps Codex's folder, relative to the home: a
/// name that sorts where `.codex` does, so every list keeps its order.
const CODEX_HOME: &str = ".codey";
/// Where it keeps the config folders (`$XDG_CONFIG_HOME`), sorting where
/// `.config` does.
const XDG_CONFIG_HOME: &str = ".confih";

const LIBRARY_SKILL: &str = "npx-skills:acme-labs/agent-skills/release-notes";

/// The machine-shaped fixture with `~/.codex` moved to [`CODEX_HOME`] and
/// `~/.config/opencode` to [`XDG_CONFIG_HOME`]`/opencode`. Moving keeps
/// every link (the fixture's links into them are absolute or have the same
/// depth), and no file names a path in them.
fn moved_machine() -> FakeHome {
    let home = machine();
    move_folders(&home);
    home
}

/// The machine-shaped fixture, with Codex's copy of a marketplace for Search.
fn machine() -> FakeHome {
    let home = FakeHome::machine();
    home.write(
        catalogs::CODEX_ACME_MARKETPLACE,
        catalogs::CODEX_ACME_MARKETPLACE_JSON,
    );
    home.write(
        catalogs::CODEX_ACME_PDF_MANIFEST,
        catalogs::CODEX_ACME_PDF_MANIFEST_JSON,
    );
    home
}

/// The stand-ins, with the catalogs answering Search.
fn stand_in(home: &FakeHome) -> Environment {
    Environment {
        sources: Box::new(CannedSources::new().answer_all(catalogs::answers())),
        ..Environment::stand_in(home.path())
    }
}

fn move_folders(home: &FakeHome) {
    fs::rename(home.join(".codex"), home.join(CODEX_HOME)).expect("moves ~/.codex");
    fs::create_dir_all(home.join(XDG_CONFIG_HOME)).expect("makes the config home");
    fs::rename(
        home.join(".config/opencode"),
        home.join(XDG_CONFIG_HOME).join("opencode"),
    )
    .expect("moves ~/.config/opencode");
}

fn moved_environment(home: &FakeHome) -> Environment {
    Environment {
        codex_home: Some(home.join(CODEX_HOME)),
        xdg_config_home: Some(home.join(XDG_CONFIG_HOME)),
        ..stand_in(home)
    }
}

fn open(environment: Environment) -> Iskillo {
    Iskillo::new(environment).expect("opens")
}

fn rel(rel: &str) -> String {
    rel.replace('/', std::path::MAIN_SEPARATOR_STR)
}

/// Whether `text` names a path in the default `~/.codex` or
/// `~/.config/opencode` of `home`, absolute or shown as `~/...`.
fn names_a_default_folder(home: &Path, text: &str) -> bool {
    let roots = [home.display().to_string(), "~".to_owned()];
    roots.iter().any(|root| {
        [".codex", ".config/opencode"].iter().any(|folder| {
            let at = format!("{root}{SEP}{}", rel(folder));
            text == at || text.contains(&format!("{at}{SEP}"))
        })
    })
}

/// Every string in `value`.
fn strings(value: &Value, out: &mut Vec<String>) {
    match value {
        Value::String(text) => out.push(text.clone()),
        Value::Array(items) => items.iter().for_each(|item| strings(item, out)),
        Value::Object(map) => map.iter().for_each(|(key, item)| {
            out.push(key.clone());
            strings(item, out);
        }),
        _ => {}
    }
}

/// `value` with the home's path as `<home>` and the moved folders' names as
/// the default ones, so a moved machine's reads compare with the default's.
fn normalised(value: &Value, home: &Path) -> Value {
    let home = home.display().to_string();
    match value {
        Value::String(text) => Value::String(
            text.replace(&home, "<home>")
                .replace(CODEX_HOME, ".codex")
                .replace(XDG_CONFIG_HOME, ".config"),
        ),
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|v| normalised(v, Path::new(&home)))
                .collect(),
        ),
        Value::Object(map) => Value::Object(
            map.iter()
                .map(|(key, v)| {
                    let key = normalised(&Value::String(key.clone()), Path::new(&home));
                    (
                        key.as_str().unwrap_or_default().to_owned(),
                        normalised(v, Path::new(&home)),
                    )
                })
                .collect(),
        ),
        other => other.clone(),
    }
}

/// What every read gives on `iskillo`, as JSON.
fn reads(iskillo: &Iskillo) -> Vec<(&'static str, Value)> {
    fn json(value: impl Serialize) -> Value {
        serde_json::to_value(value).expect("serializes")
    }
    let project_folder = iskillo.home().join(names::ACME_WEB);
    let project = Scope::Project(project_folder.clone());
    let details: Vec<Value> = iskillo
        .inventory(Scope::Global)
        .all_skills()
        .map(|item| json(iskillo.item_detail(&item.id, Scope::Global)))
        .collect();
    vec![
        ("detect_harnesses", json(iskillo.detect_harnesses())),
        ("inventory", json(iskillo.inventory(Scope::Global))),
        (
            "inventory in a Project",
            json(iskillo.inventory(project.clone())),
        ),
        ("plugins", json(iskillo.plugins(Scope::Global))),
        (
            "plugins in a Project",
            json(iskillo.plugins(project.clone())),
        ),
        ("bundles", json(iskillo.bundles(Scope::Global))),
        ("projects", json(iskillo.projects())),
        ("watched_paths", json(iskillo.watched_paths())),
        (
            "watched_paths_in a Project",
            json(iskillo.watched_paths_in(&project_folder)),
        ),
        ("check_my_setup", json(iskillo.check_my_setup())),
        ("search", json(iskillo.search(QUERY))),
        ("item_detail", Value::Array(details)),
        (
            "plan_uninstall",
            json(iskillo.plan_uninstall(LIBRARY_SKILL).expect("plans")),
        ),
        ("item_updates", json(iskillo.item_updates())),
        (
            "check_item_updates",
            json(iskillo.check_item_updates().ok()),
        ),
    ]
}

#[test]
fn a_moved_codex_and_opencode_read_exactly_like_the_default_folders() {
    let default = machine();
    let expected = reads(&open(stand_in(&default)));
    let moved = moved_machine();

    let got = reads(&open(moved_environment(&moved)));

    for ((read, expected), (_, got)) in expected.iter().zip(&got) {
        let mut texts = Vec::new();
        strings(got, &mut texts);
        let wrong: Vec<&String> = texts
            .iter()
            .filter(|text| names_a_default_folder(moved.path(), text))
            .collect();
        assert!(wrong.is_empty(), "{read} names a default folder: {wrong:?}");
        assert_eq!(
            normalised(got, moved.path()),
            normalised(expected, default.path()),
            "{read} reads the moved folders as the default ones"
        );
    }
}

#[test]
fn the_moved_folders_are_watched_and_the_default_ones_are_not() {
    let home = moved_machine();
    let iskillo = open(moved_environment(&home));

    let watched: Vec<PathBuf> = iskillo
        .watched_paths()
        .into_iter()
        .map(|w| w.path.path)
        .collect();

    for moved in [
        format!("{CODEX_HOME}/config.toml"),
        format!("{CODEX_HOME}/skills"),
        format!("{XDG_CONFIG_HOME}/opencode/opencode.jsonc"),
        format!("{XDG_CONFIG_HOME}/opencode/skills"),
    ] {
        assert!(watched.contains(&home.join(&moved)), "{moved} is watched");
    }
    assert!(
        !watched
            .iter()
            .any(|path| path.starts_with(home.join(".codex")))
    );
    assert!(
        !watched
            .iter()
            .any(|path| path.starts_with(home.join(".config/opencode")))
    );
}

fn codex_state(iskillo: &Iskillo, id: &str) -> Option<State> {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.id == id)
        .and_then(|item| item.entry(Harness::Codex))
        .map(|entry| entry.state)
}

#[test]
fn a_codex_switch_is_written_in_codex_home_and_undone_there() {
    let home = moved_machine();
    let config = home.join(CODEX_HOME).join("config.toml");
    let before = fs::read(&config).expect("reads config.toml");
    let iskillo = open(moved_environment(&home));

    let plan = iskillo
        .plan_turn(LIBRARY_SKILL, Harness::Codex, Scope::Global, false)
        .expect("plans");
    let entry = iskillo.apply(&plan).expect("turns it off");

    assert_ne!(fs::read(&config).expect("reads config.toml"), before);
    assert_eq!(codex_state(&iskillo, LIBRARY_SKILL), Some(State::Off));
    assert!(!home.join(".codex").exists(), "~/.codex stays absent");
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(fs::read(&config).expect("reads config.toml"), before);
    assert_eq!(codex_state(&iskillo, LIBRARY_SKILL), Some(State::On));
    assert!(!home.join(".codex").exists());
}

#[test]
fn make_available_links_into_codex_home() {
    let home = moved_machine();
    let iskillo = open(moved_environment(&home));

    let plan = iskillo
        .plan_make_available(&["orchestra/chart-maker".to_owned()])
        .expect("plans");
    let entry = iskillo.make_available(&plan).expect("makes it available");

    let link = home.join(CODEX_HOME).join("skills").join("chart-maker");
    assert!(is_link(&link), "the link is in $CODEX_HOME/skills");
    assert_eq!(
        codex_state(&iskillo, "orchestra/chart-maker"),
        Some(State::Off)
    );
    assert!(!home.join(".codex").exists(), "~/.codex stays absent");
    iskillo.undo(entry.id).expect("undoes");
    assert!(!link.exists() && !is_link(&link));
}

#[test]
fn a_codex_pin_puts_its_copy_in_codex_home() {
    let home = moved_machine();
    let iskillo = open(moved_environment(&home));

    let plan = iskillo
        .plan_pin(LIBRARY_SKILL, Harness::Codex)
        .expect("plans the pin");
    let entry = iskillo.apply(&plan).expect("pins");

    let copy = home.join(CODEX_HOME).join("skills/release-notes/SKILL.md");
    assert!(copy.is_file(), "the copy is in $CODEX_HOME/skills");
    assert!(!home.join(".codex").exists(), "~/.codex stays absent");
    iskillo.undo(entry.id).expect("undoes");
    assert!(!copy.exists());
}

#[test]
fn opencode_is_read_and_switched_in_the_xdg_config_home() {
    let home = moved_machine();
    let settings = home.join(XDG_CONFIG_HOME).join("opencode/opencode.jsonc");
    let before = fs::read(&settings).expect("reads opencode.jsonc");
    let iskillo = open(moved_environment(&home));
    let state = |name: &str| {
        iskillo
            .inventory(Scope::Global)
            .all_skills()
            .find(|item| item.name == name)
            .and_then(|item| item.entry(Harness::OpenCode))
            .map(|entry| entry.state)
    };
    // An Orchestra Skill OpenCode sees only through its own folder.
    assert_eq!(state("chart-maker"), Some(State::On));

    let plan = iskillo
        .plan_turn("chart-maker", Harness::OpenCode, Scope::Global, false)
        .expect("plans");
    let entry = iskillo.apply(&plan).expect("turns it off");

    assert_ne!(fs::read(&settings).expect("reads opencode.jsonc"), before);
    assert_eq!(state("chart-maker"), Some(State::Off));
    assert!(
        !home.join(".config/opencode").exists(),
        "~/.config/opencode stays absent"
    );
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(fs::read(&settings).expect("reads opencode.jsonc"), before);
}

#[test]
fn a_codex_home_that_is_a_link_is_read_and_written_through_like_a_linked_dot_codex() {
    let home = FakeHome::machine();
    fs::create_dir_all(home.join("dotfiles")).expect("makes dotfiles");
    fs::rename(home.join(".codex"), home.join("dotfiles/codex")).expect("moves ~/.codex");
    home.link_dir("codex-link", LinkTarget::InHome("dotfiles/codex"));
    let config = home.join("dotfiles/codex/config.toml");
    let before = fs::read(&config).expect("reads config.toml");
    let iskillo = open(Environment {
        codex_home: Some(home.join("codex-link")),
        ..Environment::stand_in(home.path())
    });

    let plan = iskillo
        .plan_turn(LIBRARY_SKILL, Harness::Codex, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&plan).expect("turns it off");

    assert_ne!(fs::read(&config).expect("reads config.toml"), before);
    assert!(is_link(&home.join("codex-link")), "the link stays a link");
    assert!(!home.join(".codex").exists());
}

/// `$CODEX_HOME` names a link that isn't there when iskillo starts (the app
/// keeps running) and is made later: from then on iskillo uses the folder it
/// leads to, as Codex does, exactly as if it had been there at the start.
#[test]
fn a_codex_home_made_after_iskillo_started_is_used_by_its_real_path() {
    let home = machine();
    fs::create_dir_all(home.join("dotfiles")).expect("makes dotfiles");
    fs::rename(home.join(".codex"), home.join("dotfiles/codex")).expect("moves ~/.codex");
    let started_without = open(Environment {
        codex_home: Some(home.join("codex-link")),
        ..stand_in(&home)
    });

    home.link_dir("codex-link", LinkTarget::InHome("dotfiles/codex"));
    let got = reads(&started_without);

    let expected = reads(&open(Environment {
        codex_home: Some(home.join("dotfiles/codex")),
        ..stand_in(&home)
    }));
    // Both share the one data folder, where the first `check_item_updates`
    // keeps what `item_updates` shows the second; the check itself compares.
    for ((read, expected), (_, got)) in expected.iter().zip(&got) {
        if *read != "item_updates" {
            assert_eq!(got, expected, "{read}");
        }
    }
}

#[test]
fn a_codex_home_that_is_not_there_is_never_read_around_or_made() {
    // The default ~/.codex is full, but Codex reads only $CODEX_HOME, which
    // is missing: Codex doesn't start, and iskillo shows nothing of Codex's
    // own and doesn't make the folder.
    let home = FakeHome::machine();
    let missing = home.join("missing-codex-home");
    let iskillo = open(Environment {
        codex_home: Some(missing.clone()),
        ..Environment::stand_in(home.path())
    });

    let inventory = iskillo.inventory(Scope::Global);
    let plugins = iskillo.plugins(Scope::Global);
    iskillo.check_my_setup();
    iskillo.watched_paths();

    assert!(
        !inventory
            .all_skills()
            .any(|item| item.name == "commit-style"),
        "~/.codex/skills isn't read"
    );
    assert!(
        !plugins
            .groups
            .iter()
            .any(|group| group.harness == Harness::Codex),
        "~/.codex/plugins isn't read"
    );
    assert!(!missing.exists(), "reading never makes $CODEX_HOME");
}

#[test]
fn a_change_is_refused_rather_than_make_a_codex_home_that_went_away() {
    let home = moved_machine();
    let codex_home = home.join(CODEX_HOME);
    fs::remove_file(codex_home.join("config.toml")).expect("removes config.toml");
    let iskillo = open(moved_environment(&home));
    let plan = iskillo
        .plan_turn(LIBRARY_SKILL, Harness::Codex, Scope::Global, false)
        .expect("plans");

    fs::remove_dir_all(&codex_home).expect("removes $CODEX_HOME");
    let refused = iskillo.apply(&plan).expect_err("refused");

    assert!(matches!(refused, WriteError::Io { .. }), "{refused:?}");
    assert!(!codex_home.exists(), "$CODEX_HOME isn't made again");
    assert!(!home.join(".codex").exists());
    assert!(iskillo.activity().expect("reads Activity").is_empty());
}

/// The same through a `$CODEX_HOME` link, whose plans name the folder it
/// leads to: that folder going away refuses the change too.
#[test]
fn a_change_is_refused_when_the_folder_a_codex_home_link_leads_to_went_away() {
    let home = machine();
    fs::create_dir_all(home.join("dotfiles")).expect("makes dotfiles");
    fs::rename(home.join(".codex"), home.join("dotfiles/codex")).expect("moves ~/.codex");
    home.link_dir("codex-link", LinkTarget::InHome("dotfiles/codex"));
    let real = home.join("dotfiles/codex");
    fs::remove_file(real.join("config.toml")).expect("removes config.toml");
    let iskillo = open(Environment {
        codex_home: Some(home.join("codex-link")),
        ..stand_in(&home)
    });
    let plan = iskillo
        .plan_turn(LIBRARY_SKILL, Harness::Codex, Scope::Global, false)
        .expect("plans");

    fs::remove_dir_all(&real).expect("removes the folder the link leads to");
    let refused = iskillo.apply(&plan).expect_err("refused");

    assert!(matches!(refused, WriteError::Io { .. }), "{refused:?}");
    assert!(!real.exists(), "it isn't made again");
    assert!(iskillo.activity().expect("reads Activity").is_empty());
}

/// Everything under the home's default `~/.codex` and `~/.config/opencode`:
/// whether either is there.
fn default_folders_absent(home: &FakeHome) {
    assert!(!home.join(".codex").exists(), "~/.codex stays absent");
    assert!(
        !home.join(".config/opencode").exists(),
        "~/.config/opencode stays absent"
    );
}

fn installing(home: &FakeHome, repo: &FakeRepo) -> (Iskillo, SafetyCheck) {
    let iskillo = open(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..moved_environment(home)
    });
    let check = iskillo.check_source(&repo.link()).expect("checks");
    (iskillo, check)
}

fn install(iskillo: &Iskillo, check: &SafetyCheck, harnesses: &[Harness]) -> u64 {
    let choices = InstallChoices {
        turn_on: false,
        harnesses: Some(
            harnesses
                .iter()
                .map(|&harness| HarnessChoice {
                    harness,
                    sharing: None,
                })
                .collect(),
        ),
        ..InstallChoices::default()
    };
    let plan = iskillo
        .plan_install(&check.copy, &choices)
        .expect("plans the install");
    iskillo.install(&check.copy, &plan).expect("installs").id
}

#[test]
fn a_codex_plugin_is_installed_in_codex_homes_cache_and_switched_there() {
    let repo = FakeRepo::new("acme", "meeting-notes")
        .file(
            ".claude-plugin/plugin.json",
            r#"{ "name": "meeting-notes", "version": "2.1.0", "description": "Takes meeting notes." }"#,
        )
        .file(
            "skills/meeting-notes/SKILL.md",
            "---\nname: meeting-notes\ndescription: Writes up meeting notes.\n---\n",
        );
    let home = moved_machine();
    let (iskillo, check) = installing(&home, &repo);

    let id = install(&iskillo, &check, &[Harness::Codex]);

    let cache = home
        .join(CODEX_HOME)
        .join("plugins/cache/iskillo/meeting-notes/2.1.0");
    assert!(cache.join("skills/meeting-notes/SKILL.md").is_file());
    let config = fs::read_to_string(home.join(CODEX_HOME).join("config.toml")).expect("reads");
    assert!(
        config.contains("[plugins.\"meeting-notes@iskillo\"]"),
        "{config}"
    );
    default_folders_absent(&home);
    iskillo.undo(id).expect("undoes");
    assert!(!home.join(CODEX_HOME).join("plugins/cache/iskillo").exists());
}

#[test]
fn an_opencode_plugin_is_installed_in_the_xdg_config_home() {
    let repo = FakeRepo::new("acme", "tidy-tabs").file(
        "index.ts",
        "export default {\n  id: \"acme.tidy-tabs\",\n  server: async () => ({}),\n}\n",
    );
    let home = moved_machine();
    let (iskillo, check) = installing(&home, &repo);

    install(&iskillo, &check, &[Harness::OpenCode]);

    let folder = home
        .join(XDG_CONFIG_HOME)
        .join("opencode/plugins/acme.tidy-tabs");
    assert!(folder.join("index.ts").is_file());
    let settings = fs::read_to_string(home.join(XDG_CONFIG_HOME).join("opencode/opencode.jsonc"))
        .expect("reads");
    assert!(settings.contains("-acme.tidy-tabs"), "kept off: {settings}");
    default_folders_absent(&home);
}

#[test]
fn an_mcp_server_is_installed_in_codex_home_and_the_xdg_config_home() {
    let repo = FakeRepo::new("acme", "weather-mcp").file(
        "server.json",
        r#"{
  "$schema": "https://static.modelcontextprotocol.io/schemas/2025-12-11/server.schema.json",
  "name": "io.github.acme/forecast",
  "description": "The weather.",
  "version": "1.4.2",
  "packages": [ { "registryType": "npm", "identifier": "@acme/weather-mcp", "version": "1.4.2", "transport": { "type": "stdio" } } ]
}"#,
    )
    .file(
        "package.json",
        r#"{ "name": "@acme/weather-mcp", "version": "1.4.2" }"#,
    );
    let home = moved_machine();
    let (iskillo, check) = installing(&home, &repo);

    install(&iskillo, &check, &[Harness::Codex, Harness::OpenCode]);

    let codex: toml::Table = fs::read_to_string(home.join(CODEX_HOME).join("config.toml"))
        .expect("reads")
        .parse()
        .expect("is TOML");
    assert_eq!(
        codex["mcp_servers"]["forecast"]["enabled"].as_bool(),
        Some(false)
    );
    let opencode = fs::read_to_string(home.join(XDG_CONFIG_HOME).join("opencode/opencode.jsonc"))
        .expect("reads");
    assert!(opencode.contains("forecast"), "{opencode}");
    default_folders_absent(&home);
}

#[test]
fn uninstall_clears_the_moved_folders_and_undo_puts_them_back() {
    let home = moved_machine();
    let iskillo = open(moved_environment(&home));
    // Off in Codex first, so Uninstall has a Codex setting to clear.
    let plan = iskillo
        .plan_turn(LIBRARY_SKILL, Harness::Codex, Scope::Global, false)
        .expect("plans");
    iskillo.apply(&plan).expect("turns it off");
    let config = home.join(CODEX_HOME).join("config.toml");
    let before = fs::read(&config).expect("reads");

    let plan = iskillo.plan_uninstall(LIBRARY_SKILL).expect("plans");
    let entry = iskillo.uninstall(&plan).expect("uninstalls");

    assert_ne!(
        fs::read(&config).expect("reads"),
        before,
        "its Codex setting goes"
    );
    default_folders_absent(&home);
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(fs::read(&config).expect("reads"), before);
    default_folders_absent(&home);
}

#[test]
fn fix_duplicates_works_in_opencodes_moved_skills_folder() {
    let home = moved_machine();
    let own = format!("{XDG_CONFIG_HOME}/opencode/skills/release-notes");
    home.link_dir(&own, LinkTarget::InHome(".agents/skills/release-notes"));
    let iskillo = open(moved_environment(&home));
    let finding = iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| matches!(f.kind, SetupFindingKind::SeenTwice { .. }) && f.fix.is_some())
        .expect("a Seen twice Finding with a fix");
    // Its steps name the folder the fix changes (#46).
    let SetupFindingKind::SeenTwice { own_folder, .. } = &finding.kind else {
        unreachable!()
    };
    let own_folder = own_folder.as_ref().expect("OpenCode's own folder");
    assert_eq!(
        own_folder.shown,
        format!(
            "~{}{}",
            std::path::MAIN_SEPARATOR,
            rel(&format!("{XDG_CONFIG_HOME}/opencode/skills"))
        )
    );
    assert_eq!(
        own_folder.path,
        home.join(&format!("{XDG_CONFIG_HOME}/opencode/skills"))
    );

    let plan = iskillo.plan_setup_fix(&finding.id).expect("plans");
    let entry = iskillo.apply(&plan).expect("fixes");

    assert!(
        !is_link(&home.join(&own)),
        "the extra link in the moved folder goes"
    );
    default_folders_absent(&home);
    iskillo.undo(entry.id).expect("undoes");
    assert!(is_link(&home.join(&own)));
}

#[test]
fn a_codex_home_outside_the_home_gets_only_folders_undo_takes_away_again() {
    let repo = FakeRepo::new("acme", "meeting-notes").file(
        ".codex-plugin/plugin.json",
        r#"{ "name": "meeting-notes", "version": "2.1.0", "description": "Takes meeting notes." }"#,
    );
    let home = FakeHome::builder().claude_code().library().build();
    let elsewhere = FakeHome::empty();
    elsewhere.write("codex/config.toml", "");
    let codex_home = elsewhere.join("codex");
    let iskillo = open(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        codex_home: Some(codex_home.clone()),
        ..Environment::stand_in(home.path())
    });
    let check = iskillo.check_source(&repo.link()).expect("checks");

    let id = install(&iskillo, &check, &[Harness::Codex]);

    assert!(
        codex_home
            .join("plugins/cache/iskillo/meeting-notes/2.1.0/.codex-plugin/plugin.json")
            .is_file()
    );
    assert!(!home.join(".codex").exists(), "~/.codex stays absent");
    iskillo.undo(id).expect("undoes");
    assert!(
        !codex_home.join("plugins").exists(),
        "the folders the install made go again"
    );
    assert_eq!(
        fs::read_to_string(codex_home.join("config.toml")).unwrap(),
        ""
    );
}

/// A path a Plugin's own manifest names is the Plugin's own file, even when
/// it looks like one of Codex's or OpenCode's folders: it is found in the
/// Plugin's folder, and reading it never trips the check that such paths
/// follow `$CODEX_HOME` (a debug assertion, so this runs in tests).
#[test]
fn a_plugin_file_named_like_codexs_folder_is_the_plugins_own() {
    let home = FakeHome::machine();
    let root = ".claude/plugins/cache/acme-tools/commit-helper/1.2.0";
    home.write(
        &format!("{root}/.claude-plugin/plugin.json"),
        r#"{ "name": "commit-helper", "version": "1.2.0", "mcpServers": "./.codex/servers.json" }"#,
    );
    home.write(
        &format!("{root}/.codex/servers.json"),
        r#"{ "mcpServers": { "helper-server": { "command": "helper" } } }"#,
    );
    let inventory = open(Environment::stand_in(home.path())).inventory(Scope::Global);

    let server = inventory
        .mcp_server("helper-server")
        .expect("read from the Plugin's folder");
    let defined_in = server.harnesses[0].defined_in.as_ref().expect("a file");
    assert_eq!(
        defined_in.path,
        home.join(&format!("{root}/.codex/servers.json"))
    );
}
