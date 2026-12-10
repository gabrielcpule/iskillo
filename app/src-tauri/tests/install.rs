//! The Install commands' side: they work from a kept check's copy, a check
//! that's no longer kept fails as `unknown-check` (so the UI asks to check
//! again), and plans, entries and refusals reach the UI in the shape
//! `app/ui/src/bridge/install.ts` expects.

use iskillo_app_lib::checks::{Checks, KEPT_CHECKS};
use iskillo_app_lib::install::{self, InstallFailure};
use iskillo_app_lib::shown::ShownPlans;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{Environment, InstallChoices, Iskillo};
use iskillo_testkit::FakeHome;
use iskillo_testkit::github::FakeRepo;
use serde_json::json;

struct App {
    home: FakeHome,
    iskillo: Iskillo,
    checks: Checks,
    shown: ShownPlans,
}

fn app_serving(repos: &[FakeRepo]) -> App {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .build();
    let sources = repos
        .iter()
        .fold(CannedSources::new(), |s, r| s.answer_all(r.answers()));
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(sources),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    App {
        home,
        iskillo,
        checks: Checks::default(),
        shown: ShownPlans::default(),
    }
}

fn on() -> InstallChoices {
    InstallChoices {
        turn_on: true,
        ..InstallChoices::default()
    }
}

#[test]
fn installs_from_a_kept_check_and_the_entry_reaches_the_ui_with_its_folders() {
    let repo = FakeRepo::known_clean();
    let app = app_serving(std::slice::from_ref(&repo));
    let id = app.checks.run(&app.iskillo, &repo.link()).unwrap().id;

    let plan =
        install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, &on()).expect("plans");
    let sent = serde_json::to_value(&plan).unwrap();
    assert_eq!(
        sent["itemId"],
        "npx-skills:brightline-labs/agent-skills/web-design-guidelines"
    );
    assert_eq!(sent["choices"]["turnOn"], true);
    assert_eq!(
        sent["choices"]["harnesses"][0],
        json!({ "harness": "claude", "sharing": null })
    );
    assert_eq!(
        sent["outcome"]["getsIt"],
        json!(["claude", "codex", "opencode"])
    );
    assert_eq!(sent["plan"]["steps"][0]["harness"], json!(null));
    assert_eq!(sent["plan"]["steps"][0]["change"]["kind"], "addToLibrary");
    assert_eq!(sent["plan"]["folders"][0]["kind"], "addFolder");
    assert_eq!(sent["targets"][0]["readsLibrary"], false);
    // Each file by name only, never its text (#79).
    for file in sent["plan"]["files"].as_array().expect("files") {
        let mut keys: Vec<&str> = file
            .as_object()
            .unwrap()
            .keys()
            .map(String::as_str)
            .collect();
        keys.sort_unstable();
        assert_eq!(keys, ["file", "format", "writes"]);
    }
    // The UI sends back only the plan's number.
    let shown = sent["shown"].as_u64().expect("a number");

    let entry =
        install::install(&app.iskillo, &app.checks, &app.shown, &id, shown).expect("installs");

    let sent = serde_json::to_value(&entry).unwrap();
    assert_eq!(sent["folders"][1]["kind"], "addLink");
    assert!(
        app.home
            .join(".agents/skills/web-design-guidelines/SKILL.md")
            .is_file()
    );
    app.iskillo.undo(entry.id).expect("undoes");
    assert!(
        !app.home
            .join(".agents/skills/web-design-guidelines")
            .exists()
    );
}

#[test]
fn a_check_that_is_no_longer_kept_fails_as_unknown_check() {
    let clean = FakeRepo::known_clean();
    let others: Vec<FakeRepo> = (0..KEPT_CHECKS)
        .map(|n| FakeRepo::new("someone", &format!("repo-{n}")).file("README.md", "hi\n"))
        .collect();
    let mut repos = others.clone();
    repos.push(clean.clone());
    let app = app_serving(&repos);
    let id = app.checks.run(&app.iskillo, &clean.link()).unwrap().id;
    let plan = install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, &on()).unwrap();
    for repo in &others {
        app.checks.run(&app.iskillo, &repo.link()).unwrap();
    }

    let planned = install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, &on());
    let installed = install::install(&app.iskillo, &app.checks, &app.shown, &id, plan.shown);

    assert_eq!(planned.unwrap_err(), InstallFailure::UnknownCheck);
    let failure = installed.unwrap_err();
    assert_eq!(
        serde_json::to_value(&failure).unwrap(),
        json!({ "kind": "unknown-check" })
    );
    assert!(
        !app.home
            .join(".agents/skills/web-design-guidelines")
            .exists()
    );
}

#[test]
fn an_outside_edit_reaches_the_ui_as_changed_outside_naming_the_ai_tool() {
    let repo = FakeRepo::known_clean();
    let app = app_serving(std::slice::from_ref(&repo));
    let id = app.checks.run(&app.iskillo, &repo.link()).unwrap().id;
    let choices = InstallChoices {
        harnesses: Some(vec![iskillo_core::HarnessChoice {
            harness: iskillo_core::Harness::ClaudeCode,
            sharing: None,
        }]),
        ..on()
    };
    let plan = install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, &choices).unwrap();
    // Someone turns it off in OpenCode meanwhile, so the plan no longer fits.
    app.home.write(
        ".config/opencode/opencode.jsonc",
        r#"{ "permissions": [{ "action": "skill", "resource": "web-design-guidelines", "effect": "deny" }] }"#,
    );

    let failure =
        install::install(&app.iskillo, &app.checks, &app.shown, &id, plan.shown).unwrap_err();

    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(
        serde_json::to_value(&failure).unwrap(),
        json!({
            "kind": "changed-outside",
            "harness": "opencode",
            "file": format!("~{sep}.config{sep}opencode{sep}opencode.jsonc"),
        })
    );
}

#[test]
fn a_just_me_install_into_a_tracked_settings_file_reaches_the_ui_as_shared_through_git() {
    let repo = FakeRepo::known_clean();
    let app = app_serving(std::slice::from_ref(&repo));
    let dir = app.home.join("code/team-app");
    app.home
        .write("code/team-app/.claude/settings.local.json", "{}\n");
    for args in [&["init", "-q"][..], &["add", "-f", "."]] {
        let status = app.home.git(&dir, args).status().expect("git runs");
        assert!(status.success(), "git {args:?}");
    }
    let id = app.checks.run(&app.iskillo, &repo.link()).unwrap().id;
    let here = |sharing| InstallChoices {
        project: Some(dir.clone()),
        harnesses: Some(vec![iskillo_core::HarnessChoice {
            harness: iskillo_core::Harness::ClaudeCode,
            sharing,
        }]),
        ..on()
    };

    let refused =
        install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, &here(None)).unwrap_err();

    let sent = serde_json::to_value(&refused).unwrap();
    assert_eq!(sent["kind"], "shared-through-git");
    let file = sent["file"].as_str().unwrap();
    assert!(file.ends_with("settings.local.json"), "{file}");
    // The dialog's way out asks again, Shared via git.
    install::plan_install(
        &app.iskillo,
        &app.checks,
        &app.shown,
        &id,
        &here(Some(iskillo_core::Sharing::SharedViaGit)),
    )
    .expect("plans shared via git");
}

#[test]
fn a_skill_in_the_way_reaches_the_ui_with_the_ai_tools_so_one_can_be_left_out() {
    let repo = FakeRepo::known_clean();
    let app = app_serving(std::slice::from_ref(&repo));
    app.home.write(
        ".config/opencode/skills/web-design-guidelines/SKILL.md",
        "---\nname: My guidelines\n---\n",
    );
    let id = app.checks.run(&app.iskillo, &repo.link()).unwrap().id;
    let off = InstallChoices::default();

    let refused =
        install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, &off).unwrap_err();

    let sent = serde_json::to_value(&refused).unwrap();
    assert_eq!(sent["kind"], "would-change-others");
    assert_eq!(sent["skill"], "web-design-guidelines");
    assert_eq!(
        sent["conflicts"],
        json!([{ "harness": "opencode", "skills": ["My guidelines"], "on": false, "project": null }])
    );
    assert_eq!(sent["targets"][2]["harness"], "opencode");
    assert_eq!(sent["targets"][2]["ticked"], true);
    // Asked for on, nothing else changes.
    install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, &on()).expect("plans");
}

#[test]
fn refusals_reach_the_ui_as_kinds_it_can_word() {
    let (clean, plugin) = (FakeRepo::known_clean(), FakeRepo::known_risky());
    let nested = FakeRepo::new("acme", "bundle")
        .file("SKILL.md", "---\nname: bundle\n---\n")
        .file("skills/hidden/SKILL.md", "---\nname: hidden\n---\n");
    let plain = FakeRepo::new("acme", "plain").file("SKILL.md", "---\nname: plain\n---\n");
    let app = app_serving(&[clean.clone(), plugin.clone(), nested.clone(), plain.clone()]);
    let clean_id = app.checks.run(&app.iskillo, &clean.link()).unwrap().id;
    let plugin_id = app.checks.run(&app.iskillo, &plugin.link()).unwrap().id;
    app.home
        .write(".agents/skills/web-design-guidelines/SKILL.md", "mine\n");

    let failure = |id: &str| {
        serde_json::to_value(
            install::plan_install(&app.iskillo, &app.checks, &app.shown, id, &on()).unwrap_err(),
        )
        .unwrap()
    };

    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(
        failure(&clean_id),
        json!({
            "kind": "already-installed",
            "name": "web-design-guidelines",
            "folder": format!("~{sep}.agents{sep}skills{sep}web-design-guidelines"),
        })
    );
    let plugin = install::plan_install(&app.iskillo, &app.checks, &app.shown, &plugin_id, &on())
        .expect("a Plugin is planned as a Plugin");
    assert_eq!(serde_json::to_value(&plugin).unwrap()["kind"], "plugin");

    let nested_id = app.checks.run(&app.iskillo, &nested.link()).unwrap().id;
    let refused = |id: &str, choices: &InstallChoices| {
        let plan = install::plan_install(&app.iskillo, &app.checks, &app.shown, id, choices);
        serde_json::to_value(plan.unwrap_err()).unwrap()
    };
    let top = InstallChoices {
        skill: Some("SKILL.md".into()),
        ..on()
    };
    assert_eq!(
        refused(&nested_id, &top),
        json!({ "kind": "nested-skills", "skill": "bundle", "nested": ["skills/hidden/SKILL.md"] })
    );

    let plain_id = app.checks.run(&app.iskillo, &plain.link()).unwrap().id;
    let home_shared = InstallChoices {
        project: Some(app.home.path().to_path_buf()),
        harnesses: Some(vec![iskillo_core::HarnessChoice {
            harness: iskillo_core::Harness::ClaudeCode,
            sharing: Some(iskillo_core::Sharing::SharedViaGit),
        }]),
        ..on()
    };
    let same = refused(&plain_id, &home_shared);
    assert_eq!(same["kind"], "same-file-everywhere");
    assert_eq!(same["harness"], "claude");

    let copy = app.checks.copy(&plain_id).unwrap();
    std::fs::write(copy.path().join("SKILL.md"), "changed").unwrap();
    assert_eq!(refused(&plain_id, &on()), json!({ "kind": "copy-changed" }));
}

#[test]
fn a_plan_the_app_no_longer_keeps_or_from_another_check_fails_as_changed_since_shown() {
    let (clean, other) = (FakeRepo::known_clean(), FakeRepo::risky_skill());
    let app = app_serving(&[clean.clone(), other.clone()]);
    let id = app.checks.run(&app.iskillo, &clean.link()).unwrap().id;
    let other_id = app.checks.run(&app.iskillo, &other.link()).unwrap().id;
    let plan = install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, &on()).unwrap();

    let unknown = install::install(&app.iskillo, &app.checks, &app.shown, &id, plan.shown + 1);
    let elsewhere = install::install(&app.iskillo, &app.checks, &app.shown, &other_id, plan.shown);

    for failure in [unknown.unwrap_err(), elsewhere.unwrap_err()] {
        assert_eq!(
            serde_json::to_value(&failure).unwrap(),
            json!({ "kind": "changed-since-shown" })
        );
    }
    assert!(
        !app.home
            .join(".agents/skills/web-design-guidelines")
            .exists()
    );
    assert!(!app.home.join(".agents/skills/habit-tracker").exists());
    // The plan shown still installs, once.
    install::install(&app.iskillo, &app.checks, &app.shown, &id, plan.shown).expect("installs");
    let again = install::install(&app.iskillo, &app.checks, &app.shown, &id, plan.shown);
    assert_eq!(again.unwrap_err(), InstallFailure::ChangedSinceShown);
}

#[test]
fn each_new_choice_plans_again_and_the_plan_shown_last_installs() {
    let repo = FakeRepo::known_clean();
    let app = app_serving(std::slice::from_ref(&repo));
    let id = app.checks.run(&app.iskillo, &repo.link()).unwrap().id;
    let off = InstallChoices::default();

    // The dialog plans again on each change of choice: on, off, on, off.
    let plans: Vec<u64> = [on(), off.clone(), on(), off]
        .iter()
        .map(|choices| {
            install::plan_install(&app.iskillo, &app.checks, &app.shown, &id, choices)
                .expect("plans")
                .shown
        })
        .collect();

    // Only the last two are kept for this check: an older one is refused.
    let replaced = install::install(&app.iskillo, &app.checks, &app.shown, &id, plans[0]);
    assert_eq!(replaced.unwrap_err(), InstallFailure::ChangedSinceShown);
    let entry = install::install(&app.iskillo, &app.checks, &app.shown, &id, plans[3])
        .expect("the plan shown last installs");
    assert!(entry.summary.contains("web-design-guidelines"));
}
