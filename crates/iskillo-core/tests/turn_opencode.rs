//! Turning a Skill on or off in OpenCode at Global scope, through OpenCode's
//! own switch (ADR 0002): a permission rule `{ "action": "skill",
//! "resource": "<id>", "effect": "deny" }` in `permissions`, written into
//! `opencode.jsonc` with its comments, trailing commas and layout kept.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::{Change, Environment, Format, Harness, Iskillo, TurnError};
use iskillo_testkit::FakeHome;
use std::fs;

const JSONC: &str = ".config/opencode/opencode.jsonc";
const JSON: &str = ".config/opencode/opencode.json";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn turn(iskillo: &Iskillo, skill: &str, on: bool) -> u64 {
    let plan = iskillo
        .plan_turn(skill, Harness::OpenCode, Scope::Global, on)
        .unwrap_or_else(|e| panic!("planning {skill}: {e}"));
    iskillo
        .apply(&plan)
        .unwrap_or_else(|e| panic!("applying {skill}: {e}"))
        .id
}

fn opencode_state(iskillo: &Iskillo, name: &str) -> State {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.name == name)
        .and_then(|item| item.entry(Harness::OpenCode))
        .unwrap_or_else(|| panic!("no OpenCode entry for {name}"))
        .state
}

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: {name}.\n---\n")
}

/// A home with OpenCode Skills `names` in its own folder and `config` as its
/// `rel` settings file.
fn home_with(names: &[&str], rel: &str, config: &str) -> FakeHome {
    let home = FakeHome::empty();
    for name in names {
        home.write(
            &format!(".config/opencode/skills/{name}/SKILL.md"),
            &skill_md(name),
        );
    }
    home.write(rel, config);
    home
}

#[test]
fn turning_a_skill_off_adds_a_deny_rule_and_changes_nothing_else() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let claude_before = read(&home, ".claude/settings.json");

    turn(&iskillo, "csv-wrangler", false);

    assert_eq!(
        read(&home, JSONC),
        r#"{
  // OpenCode settings.
  "$schema": "https://opencode.ai/config.json",
  "theme": "system",
  /* MCP Servers. "local" runs a command,
     "remote" talks to a URL. */
  "mcp": {
    "servers": {
      "weather": {
        "type": "local",
        "command": ["npx", "-y", "weather-mcp@1.4.2"],
        "environment": { "WEATHER_API_KEY": "wx-fixture-secret-0001" },
      },
      "docs-search": {
        "type": "remote",
        "url": "https://mcp.docs-search.example/mcp",
        "headers": { "Authorization": "Bearer docs-fixture-secret-0002" },
        "disabled": true, // not yet
      },
    },
  },
  // Plugins: npm packages (and files); "-<id>" turns one off.
  "plugins": ["opencode-wakatime@1.2.0"],
  "permissions": [
    { "action": "skill", "resource": "legacy-deploy", "effect": "deny" }, // off here too
    {
      "action": "skill",
      "resource": "csv-wrangler",
      "effect": "deny",
    },
  ],
}
"#
    );
    assert_eq!(opencode_state(&iskillo, "csv-wrangler"), State::Off);
    // Claude Code's switch is its own.
    assert_eq!(read(&home, ".claude/settings.json"), claude_before);
}

#[test]
fn turning_a_skill_on_removes_its_deny_rule() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    turn(&iskillo, "legacy-deploy", true);

    let text = read(&home, JSONC);
    assert!(!text.contains("legacy-deploy"), "{text}");
    assert!(text.contains("\"permissions\": ["), "{text}");
    assert_eq!(opencode_state(&iskillo, "legacy-deploy"), State::On);
}

#[test]
fn turning_off_and_on_again_leaves_commented_jsonc_byte_identical() {
    let original = "{\n\t// Line comment.\n\t\"theme\": \"tokyonight\", /* block */\n\t\"permissions\": [\n\t\t// Keep reading files.\n\t\t{ \"action\": \"read\", \"resource\": \"*\", \"effect\": \"allow\" },\n\t],\n\t\"mcp\": {},\n}";
    let home = home_with(&["alpha"], JSONC, original);
    let iskillo = open(&home);

    turn(&iskillo, "alpha", false);
    assert_ne!(read(&home, JSONC), original);
    assert_eq!(opencode_state(&iskillo, "alpha"), State::Off);
    turn(&iskillo, "alpha", true);

    assert_eq!(read(&home, JSONC), original);
    assert_eq!(opencode_state(&iskillo, "alpha"), State::On);
}

#[test]
fn turning_off_and_on_again_on_the_machine_home_leaves_the_file_byte_identical() {
    let home = FakeHome::machine();
    let original = read(&home, JSONC);
    let iskillo = open(&home);

    turn(&iskillo, "csv-wrangler", false);
    turn(&iskillo, "csv-wrangler", true);

    assert_eq!(read(&home, JSONC), original);
}

#[test]
fn opencode_json_is_written_when_there_is_no_opencode_jsonc() {
    let home = home_with(&["alpha"], JSON, "{\n  \"theme\": \"system\"\n}\n");
    let iskillo = open(&home);

    turn(&iskillo, "alpha", false);

    assert!(!home.join(JSONC).exists());
    assert_eq!(
        read(&home, JSON),
        "{\n  \"theme\": \"system\",\n  \"permissions\": [\n    {\n      \"action\": \"skill\",\n      \"resource\": \"alpha\",\n      \"effect\": \"deny\"\n    }\n  ]\n}\n"
    );
    assert_eq!(opencode_state(&iskillo, "alpha"), State::Off);
}

#[test]
fn opencode_jsonc_wins_when_both_files_exist() {
    let home = home_with(&["alpha"], JSON, "{}\n");
    home.write(JSONC, "{}\n");
    let iskillo = open(&home);

    turn(&iskillo, "alpha", false);

    assert_eq!(read(&home, JSON), "{}\n");
    assert!(read(&home, JSONC).contains("\"alpha\""));
}

#[test]
fn turning_off_creates_opencode_jsonc_when_there_is_no_settings_file() {
    let home = FakeHome::empty();
    home.write(".config/opencode/skills/alpha/SKILL.md", &skill_md("alpha"));
    let iskillo = open(&home);

    turn(&iskillo, "alpha", false);

    let text = read(&home, JSONC);
    assert!(text.contains("\"resource\": \"alpha\""), "{text}");
    assert_eq!(opencode_state(&iskillo, "alpha"), State::Off);
}

#[test]
fn turning_on_a_skill_a_wider_rule_denies_adds_an_allow_rule() {
    let home = home_with(
        &["internal-docs"],
        JSONC,
        "{\n  \"permissions\": [\n    { \"action\": \"skill\", \"resource\": \"internal-*\", \"effect\": \"deny\" },\n  ],\n}\n",
    );
    let iskillo = open(&home);

    turn(&iskillo, "internal-docs", true);

    let text = read(&home, JSONC);
    assert!(
        text.contains("\"internal-*\""),
        "the wider rule stays: {text}"
    );
    assert!(text.contains("\"effect\": \"allow\""), "{text}");
    assert_eq!(opencode_state(&iskillo, "internal-docs"), State::On);
}

#[test]
fn turning_on_removes_a_deny_in_the_older_permission_object() {
    let original = "{\n  \"permission\": {\n    \"skill\": {\n      \"alpha\": \"deny\",\n      \"beta\": \"ask\"\n    }\n  }\n}\n";
    let home = home_with(&["alpha"], JSONC, original);
    let iskillo = open(&home);
    assert_eq!(opencode_state(&iskillo, "alpha"), State::Off);

    turn(&iskillo, "alpha", true);

    assert_eq!(
        read(&home, JSONC),
        "{\n  \"permission\": {\n    \"skill\": {\n      \"beta\": \"ask\"\n    }\n  }\n}\n"
    );
    assert_eq!(opencode_state(&iskillo, "alpha"), State::On);
}

#[test]
fn the_plan_names_opencode_its_file_and_the_jsonc_format_and_writes_nothing() {
    let home = FakeHome::machine();
    let before = read(&home, JSONC);
    let iskillo = open(&home);

    let plan = iskillo
        .plan_turn("csv-wrangler", Harness::OpenCode, Scope::Global, false)
        .expect("plans");

    assert_eq!(
        plan.summary,
        "Turn off csv-wrangler in OpenCode everywhere."
    );
    assert_eq!(plan.steps.len(), 1);
    assert_eq!(plan.steps[0].harness, Some(Harness::OpenCode));
    assert_eq!(
        plan.steps[0].change,
        Change::TurnOff {
            item: "csv-wrangler".to_owned()
        }
    );
    assert_eq!(plan.steps[0].file.path, home.join(JSONC));
    assert_eq!(plan.steps[0].sharing, None);
    assert_eq!(plan.files[0].format, Format::Jsonc);
    assert_eq!(read(&home, JSONC), before);
    assert!(iskillo.activity().expect("reads").is_empty());
}

#[test]
fn turning_on_or_off_what_cant_be_is_refused_with_a_reason() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plan = |skill: &str, on: bool| {
        iskillo
            .plan_turn(skill, Harness::OpenCode, Scope::Global, on)
            .expect_err("refused")
    };

    assert_eq!(
        plan("legacy-deploy", false),
        TurnError::AlreadyThere {
            item: "legacy-deploy".to_owned(),
            harness: Harness::OpenCode,
            on: false
        }
    );
    // A Claude Code Plugin's Skill isn't loaded by OpenCode.
    assert_eq!(
        plan("write-commit", false),
        TurnError::NotSeenBy {
            item: "write-commit".to_owned(),
            harness: Harness::OpenCode
        }
    );
}

#[test]
fn a_settings_file_that_isnt_valid_jsonc_is_never_written() {
    let broken = "{ \"permissions\": [ ";
    let home = home_with(&["alpha"], JSONC, broken);
    let iskillo = open(&home);

    let error = iskillo
        .plan_turn("alpha", Harness::OpenCode, Scope::Global, false)
        .expect_err("refused");

    assert!(
        matches!(error, TurnError::SettingsUnreadable { .. }),
        "{error:?}"
    );
    assert_eq!(read(&home, JSONC), broken);
}

#[test]
fn undo_restores_the_exact_bytes() {
    let home = FakeHome::machine();
    let original = read(&home, JSONC);
    let iskillo = open(&home);

    let id = turn(&iskillo, "csv-wrangler", false);
    iskillo.undo(id).expect("undoes");

    assert_eq!(read(&home, JSONC), original);
    assert_eq!(opencode_state(&iskillo, "csv-wrangler"), State::On);
    let entry = &iskillo.activity().expect("reads")[0];
    assert!(entry.undone_at.is_some());
    assert_eq!(entry.files[0].format, Format::Jsonc);
}

#[test]
fn undoing_an_older_change_keeps_the_later_ones() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let first = turn(&iskillo, "csv-wrangler", false);
    let second = turn(&iskillo, "chart-maker", false);
    let third = turn(&iskillo, "legacy-deploy", true);
    iskillo.undo(first).expect("undoes the first");

    assert_eq!(opencode_state(&iskillo, "csv-wrangler"), State::On);
    assert_eq!(opencode_state(&iskillo, "chart-maker"), State::Off);
    assert_eq!(opencode_state(&iskillo, "legacy-deploy"), State::On);

    // Undoing the turn-on puts legacy-deploy's rule back where it was. Each
    // of these undos follows a later change, so only its own rule is put
    // back (in iskillo's layout); every other byte stays.
    iskillo.undo(third).expect("undoes the third");
    iskillo.undo(second).expect("undoes the second");
    let parse = |text: &str| -> serde_json::Value {
        jsonc_parser::parse_to_serde_value(text, &Default::default()).expect("valid JSONC")
    };
    let text = read(&home, JSONC);
    assert_eq!(parse(&text), parse(&read(&FakeHome::machine(), JSONC)));
    assert!(text.contains("// OpenCode settings."), "{text}");
    assert!(text.contains("\"remote\" talks to a URL. */"), "{text}");
    assert_eq!(opencode_state(&iskillo, "legacy-deploy"), State::Off);
}

/// What OpenCode reads but jsonc-parser alone wouldn't (a BOM, a lone
/// surrogate escape, `{env:…}` and `{file:…}` put in before parsing): a
/// switch writes its rule and keeps every other byte, Undo puts the file
/// back exactly, and the file stays one OpenCode reads.
#[test]
fn a_switch_keeps_what_only_opencode_reads_and_undo_puts_it_back() {
    let original = "\u{feff}{\n  // {env:IN_A_COMMENT}\n  \"port\": {env:PORT},\n  \"prompt\": \"{file:./prompt.txt}\",\n  \"key\": \"{env:API_KEY}\",\n  \"odd\": \"\\ud800\",\n}\n";
    let home = home_with(&["chart-maker"], JSONC, original);
    let iskillo = open(&home);
    assert!(
        iskillo.inventory(Scope::Global).problems.is_empty(),
        "{:?}",
        iskillo.inventory(Scope::Global).problems
    );

    let id = turn(&iskillo, "chart-maker", false);

    let written = read(&home, JSONC);
    assert_eq!(opencode_state(&iskillo, "chart-maker"), State::Off);
    for kept in [
        "\u{feff}{\n",
        "// {env:IN_A_COMMENT}",
        "\"port\": {env:PORT},",
        "\"prompt\": \"{file:./prompt.txt}\",",
        "\"key\": \"{env:API_KEY}\",",
        "\"odd\": \"\\ud800\",",
    ] {
        assert!(written.contains(kept), "lost {kept:?}:\n{written}");
    }
    assert!(!written.contains('\u{e000}'), "{written}");
    assert!(written.matches('\u{feff}').count() == 1, "{written}");
    assert!(
        iskillo.inventory(Scope::Global).problems.is_empty(),
        "the written file still reads"
    );

    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, JSONC), original);
}

/// An `{env:…}` value outside a string is OpenCode's to fill in: iskillo
/// never changes, removes or copies it, and nothing it shows or writes
/// carries what it reads in its place.
#[test]
fn a_setting_whose_value_comes_from_env_is_never_changed() {
    let original = "{\n  \"mcp\": {\n    \"servers\": {\n      \"docs\": { \"type\": \"remote\", \"url\": {env:DOCS_URL}, \"disabled\": {env:DOCS_OFF} },\n    },\n  },\n  \"permissions\": [\n    { \"action\": \"skill\", \"resource\": \"chart-maker\", \"effect\": {env:EFFECT} },\n  ],\n}\n";
    let home = home_with(&["chart-maker"], JSONC, original);
    let iskillo = open(&home);
    let shown = serde_json::to_string(&iskillo.inventory(Scope::Global)).unwrap();
    assert!(!shown.contains('\u{e000}'), "{shown}");

    let mut refused = 0;
    for on in [true, false] {
        let attempts = [
            iskillo
                .plan_mcp_turn("docs", Harness::OpenCode, Scope::Global, on)
                .map_err(|e| e.to_string()),
            iskillo
                .plan_turn("chart-maker", Harness::OpenCode, Scope::Global, on)
                .map_err(|e| e.to_string()),
        ];
        for attempt in attempts {
            match attempt {
                Ok(plan) => {
                    iskillo.apply(&plan).expect("applies");
                }
                Err(e) => {
                    assert!(!e.contains('\u{e000}'), "{e}");
                    if e.contains("{env:") {
                        refused += 1;
                    }
                }
            }
            let text = read(&home, JSONC);
            assert!(!text.contains('\u{e000}'), "{text}");
            for kept in [
                "\"url\": {env:DOCS_URL}",
                "\"disabled\": {env:DOCS_OFF}",
                "\"effect\": {env:EFFECT}",
            ] {
                assert!(text.contains(kept), "lost {kept:?}:\n{text}");
            }
        }
    }
    // Turning docs off would change `disabled`: refused, saying why. The
    // Skill's switches add their own rule and leave the `{env:EFFECT}` one.
    assert_eq!(refused, 1);
}

/// Undo of an earlier change after a later one takes the reverse path (only
/// its own keys go back), past an `{env:…}` value it must keep.
#[test]
fn undo_after_a_later_change_keeps_an_env_value() {
    let original = "{\n  \"port\": {env:PORT},\n}\n";
    let home = home_with(&["chart-maker", "csv-wrangler"], JSONC, original);
    let iskillo = open(&home);
    let first = turn(&iskillo, "chart-maker", false);
    turn(&iskillo, "csv-wrangler", false);

    iskillo.undo(first).expect("undoes the earlier change");

    let text = read(&home, JSONC);
    assert!(text.contains("\"port\": {env:PORT},"), "{text}");
    assert!(!text.contains('\u{e000}'), "{text}");
    assert_eq!(opencode_state(&iskillo, "chart-maker"), State::On);
    assert_eq!(opencode_state(&iskillo, "csv-wrangler"), State::Off);
}

/// The last line of defence: a JSONC write that would put iskillo's own
/// stand-in for an `{env:…}` value into the file is refused.
#[test]
fn a_write_holding_iskillos_stand_in_is_refused() {
    let home = home_with(&[], JSONC, "{}\n");
    let iskillo = open(&home);
    let plan = iskillo_core::Plan {
        summary: "a write".to_owned(),
        files: vec![iskillo_core::FileWrite {
            file: iskillo_core::ShownPath {
                path: home.join(JSONC),
                shown: format!("~/{JSONC}"),
            },
            format: Format::Jsonc,
            before: Some("{}\n".to_owned()),
            after: Some("{ \"port\": \"\u{e000}0______\" }\n".to_owned()),
            edits: Vec::new(),
        }],
        ..iskillo_core::Plan::default()
    };

    iskillo.apply(&plan).expect_err("refused");

    assert_eq!(read(&home, JSONC), "{}\n");
}

/// An `{env:…}` used as a key is OpenCode's to fill in too, inside a string
/// or not: no edit goes through such a key or makes one, and the file is
/// left byte for byte; switches elsewhere in the file still work.
#[test]
fn a_server_named_by_env_is_never_switched_and_the_rest_still_works() {
    let original = "{\n  \"mcp\": {\n    \"servers\": {\n      {env:DOCS_NAME}: { \"type\": \"local\", \"command\": [\"docs-mcp\"] },\n      \"{env:WIKI_NAME}\": { \"type\": \"local\", \"command\": [\"wiki-mcp\"] },\n      \"s\\ud800\": { \"type\": \"local\", \"command\": [\"s-mcp\"] },\n    },\n  },\n}\n";
    let home = home_with(&["chart-maker"], JSONC, original);
    let iskillo = open(&home);
    let names: Vec<String> = iskillo
        .inventory(Scope::Global)
        .all_mcp_servers()
        .map(|server| server.name.clone())
        .collect();
    // A lone surrogate, which no Rust string holds, reads as U+FFFD.
    assert_eq!(names, ["s\u{fffd}", "{env:DOCS_NAME}", "{env:WIKI_NAME}"]);

    for name in &names {
        for on in [false, true] {
            if let Ok(plan) = iskillo.plan_mcp_turn(name, Harness::OpenCode, Scope::Global, on) {
                let applied = iskillo.apply(&plan);
                assert!(applied.is_err(), "{name} on={on} was written");
            }
            assert_eq!(read(&home, JSONC), original, "{name} on={on}");
        }
    }

    let id = turn(&iskillo, "chart-maker", false);
    let written = read(&home, JSONC);
    assert!(
        written.contains(
            "      {env:DOCS_NAME}: { \"type\": \"local\", \"command\": [\"docs-mcp\"] },"
        ),
        "{written}"
    );
    assert!(!written.contains('\u{e000}'), "{written}");
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, JSONC), original);
}

/// The safety net looks for iskillo's own stand-in, not every private-use
/// character: a Nerd Font icon in a name is switched and undone as usual.
#[test]
fn a_private_use_icon_is_written_and_undone_as_usual() {
    let name = "notes-\u{e0a0}";
    let home = home_with(&[name], JSONC, "{\n  \"theme\": \"\u{f179}\",\n}\n");
    let iskillo = open(&home);

    let id = turn(&iskillo, name, false);

    assert_eq!(opencode_state(&iskillo, name), State::Off);
    iskillo.undo(id).expect("undoes");
    assert_eq!(read(&home, JSONC), "{\n  \"theme\": \"\u{f179}\",\n}\n");
}
