//! Install, hardened after an independent review of #30: each test reproduces
//! one of its findings.

use iskillo_core::inventory::State;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    Environment, Harness, HarnessChoice, InstallChoices, InstallError, Iskillo, SafetyCheck, Scope,
    Sharing,
};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, LinkTarget, is_link, names};

fn core(home: &FakeHome, repos: &[&FakeRepo]) -> Iskillo {
    let sources = repos.iter().fold(CannedSources::new(), |sources, repo| {
        sources.answer_all(repo.answers())
    });
    Iskillo::new(Environment {
        sources: Box::new(sources),
        ..Environment::stand_in(home.path())
    })
    .expect("opens")
}

fn check(iskillo: &Iskillo, link: &str) -> SafetyCheck {
    iskillo.check_source(link).expect("checks")
}

/// All three AI tools and a Library, as [`FakeHome::machine`] has them.
fn machine() -> FakeHome {
    FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .projects()
        .build()
}

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: A test skill.\n---\n\nHello.\n")
}

/// A repository with one plain Skill at `skills/<name>`.
fn one_skill(owner: &str, name: &str) -> FakeRepo {
    FakeRepo::new(owner, name).file(&format!("skills/{name}/SKILL.md"), &skill_md(name))
}

fn picking(harnesses: &[Harness], turn_on: bool) -> InstallChoices {
    InstallChoices {
        harnesses: Some(
            harnesses
                .iter()
                .map(|&harness| HarnessChoice {
                    harness,
                    sharing: None,
                })
                .collect(),
        ),
        turn_on,
        ..InstallChoices::default()
    }
}

fn everywhere(turn_on: bool) -> InstallChoices {
    InstallChoices {
        turn_on,
        ..InstallChoices::default()
    }
}

fn install(iskillo: &Iskillo, check: &SafetyCheck, choices: &InstallChoices) -> u64 {
    let plan = iskillo.plan_install(&check.copy, choices).expect("plans");
    iskillo.install(&check.copy, &plan).expect("installs").id
}

fn state(iskillo: &Iskillo, name: &str, harness: Harness) -> String {
    let inventory = iskillo.inventory(Scope::Global);
    let item = inventory
        .all_skills()
        .find(|item| item.name == name)
        .unwrap_or_else(|| panic!("{name} is in the inventory"));
    item.entry(harness).map_or("unseen".to_owned(), |entry| {
        format!("{:?}", entry.state).to_lowercase()
    })
}

fn json(home: &FakeHome, rel: &str) -> serde_json::Value {
    let text = std::fs::read_to_string(home.join(rel)).expect("reads");
    serde_json::from_str(&text).expect("valid JSON")
}

// --- 2: a SKILL.md inside the Skill, which Codex would load on its own -----

#[test]
fn a_skill_that_holds_other_skills_is_refused_and_nothing_is_written() {
    for nested in [
        "skills/hidden/SKILL.md",
        "references/deep/er/SKILL.md",
        ".hidden/SKILL.md",
        "other/skill.md",
    ] {
        let repo = FakeRepo::new("acme", "bundle")
            .file("SKILL.md", &skill_md("bundle"))
            .file(nested, &skill_md("hidden"));
        let home = machine();
        let iskillo = core(&home, &[&repo]);
        let checked = check(&iskillo, &repo.link());
        let choices = InstallChoices {
            skill: Some("bundle".into()),
            ..everywhere(false)
        };

        let refused = iskillo
            .plan_install(&checked.copy, &choices)
            .map(|plan| plan.plan.summary)
            .expect_err(nested);

        assert!(
            refused.to_string().contains(nested),
            "{nested}: says which: {refused}"
        );
        assert!(!home.join(".agents/skills/bundle").exists());
    }
}

// --- 3: Undo and the npx skills lock ----------------------------------------

#[test]
fn undoing_the_first_of_two_installs_leaves_a_lock_that_npx_skills_still_reads() {
    let (a, b, c) = (
        one_skill("acme", "first"),
        one_skill("acme", "second"),
        one_skill("acme", "third"),
    );
    let home = FakeHome::builder().claude_code().build();
    let iskillo = core(&home, &[&a, &b, &c]);
    let first = install(&iskillo, &check(&iskillo, &a.link()), &everywhere(true));
    let second = install(&iskillo, &check(&iskillo, &b.link()), &everywhere(true));

    iskillo.undo(first).expect("undoes the first");

    let lock = json(&home, ".agents/.skill-lock.json");
    assert_eq!(lock["version"], 3);
    assert!(lock["skills"].get("first").is_none());
    assert_eq!(lock["skills"]["second"]["source"], "acme/second");
    install(&iskillo, &check(&iskillo, &c.link()), &everywhere(true));

    // The lock stays a lock even with nothing of ours left in it.
    let third = iskillo.activity().unwrap()[0].id;
    iskillo.undo(second).expect("undoes the second");
    iskillo.undo(third).expect("undoes the third");
    let lock = json(&home, ".agents/.skill-lock.json");
    assert_eq!(lock["version"], 3);
    assert_eq!(lock["skills"], serde_json::json!({}));
}

#[test]
fn undoing_the_only_install_removes_the_lock_it_created() {
    let repo = one_skill("acme", "first");
    let home = FakeHome::builder().claude_code().build();
    let iskillo = core(&home, &[&repo]);
    let id = install(&iskillo, &check(&iskillo, &repo.link()), &everywhere(true));

    iskillo.undo(id).expect("undoes");

    assert!(!home.join(".agents/.skill-lock.json").exists());
}

// --- 4: ~/.claude/skills is the Library itself ------------------------------

/// Claude Code's Skills folder linked to the Library, which exists or not.
fn claude_reads_the_library(library_exists: bool) -> FakeHome {
    let home = FakeHome::empty();
    home.write(".claude/settings.json", "{}\n");
    home.write(".codex/config.toml", "");
    if library_exists {
        home.write(".agents/skills/mine/SKILL.md", &skill_md("mine"));
    }
    home.link_dir(".claude/skills", LinkTarget::InHome(".agents/skills"));
    home
}

#[test]
fn when_claude_code_reads_the_library_through_a_link_an_unpicked_skill_is_turned_off_there() {
    for library_exists in [true, false] {
        let repo = one_skill("acme", "first");
        let home = claude_reads_the_library(library_exists);
        let iskillo = core(&home, &[&repo]);
        let checked = check(&iskillo, &repo.link());
        let choices = picking(&[Harness::Codex], true);

        let plan = iskillo.plan_install(&checked.copy, &choices).unwrap();
        iskillo.install(&checked.copy, &plan).unwrap();

        assert_eq!(plan.outcome.turned_off_in, [Harness::ClaudeCode]);
        assert_eq!(state(&iskillo, "first", Harness::ClaudeCode), "off");
        assert_eq!(state(&iskillo, "first", Harness::Codex), "on");
    }
}

#[test]
fn when_claude_code_reads_the_library_through_a_link_picking_it_needs_no_link_of_its_own() {
    for library_exists in [true, false] {
        let repo = one_skill("acme", "first");
        let home = claude_reads_the_library(library_exists);
        let iskillo = core(&home, &[&repo]);
        let checked = check(&iskillo, &repo.link());

        let id = install(&iskillo, &checked, &picking(&[Harness::ClaudeCode], true));

        assert_eq!(state(&iskillo, "first", Harness::ClaudeCode), "on");
        assert!(!is_link(&home.join(".agents/skills/first")));
        iskillo.undo(id).expect("undoes");
        assert!(!home.join(".agents/skills/first").exists());
        assert!(is_link(&home.join(".claude/skills")));
    }
}

#[test]
fn a_link_to_the_library_made_after_planning_refuses_the_install() {
    let repo = one_skill("acme", "first");
    let home = FakeHome::builder().library().build();
    let iskillo = core(&home, &[&repo]);
    let checked = check(&iskillo, &repo.link());
    let plan = iskillo
        .plan_install(&checked.copy, &picking(&[Harness::ClaudeCode], true))
        .unwrap();
    std::fs::rename(home.join(".claude/skills"), home.join(".claude/old")).unwrap();
    home.link_dir(".claude/skills", LinkTarget::InHome(".agents/skills"));

    let refused = iskillo.apply(&plan.plan);

    assert!(
        matches!(
            refused,
            Err(iskillo_core::WriteError::ChangedSincePlanned { .. })
        ),
        "{refused:?}"
    );
    assert!(!home.join(".agents/skills/first").exists());
}

// --- 7: the hash is from the check, not from the plan -----------------------

#[test]
fn a_checked_copy_that_changed_after_the_check_is_refused() {
    let repo = one_skill("acme", "first");
    let home = machine();
    let iskillo = core(&home, &[&repo]);
    let checked = check(&iskillo, &repo.link());
    std::fs::write(
        checked.copy.path().join("skills/first/SKILL.md"),
        "---\nname: first\n---\n\nSomething nobody checked.\n",
    )
    .unwrap();

    let refused = iskillo.plan_install(&checked.copy, &everywhere(true));

    let refused = refused.expect_err("refused").to_string();
    assert!(refused.contains("since they were checked"), "{refused}");
}

#[test]
fn a_checked_copy_that_changed_after_planning_is_refused_and_nothing_is_written() {
    let repo = one_skill("acme", "first");
    let home = machine();
    let iskillo = core(&home, &[&repo]);
    let checked = check(&iskillo, &repo.link());
    let plan = iskillo
        .plan_install(&checked.copy, &everywhere(true))
        .unwrap();
    std::fs::write(checked.copy.path().join("skills/first/extra.sh"), "x\n").unwrap();

    assert!(iskillo.install(&checked.copy, &plan).is_err());
    assert!(iskillo.apply(&plan.plan).is_err());

    assert!(!home.join(".agents/skills/first").exists());
    assert!(iskillo.activity().unwrap().is_empty());
}

// --- 8 and 9: names ----------------------------------------------------------

#[test]
fn a_skill_named_differently_from_its_folder_is_off_in_claude_code_under_its_folder_name() {
    // Claude Code honours the folder name only (#55).
    let repo = FakeRepo::new("acme", "kit").file("skills/foo-bar/SKILL.md", &skill_md("Foo Bar"));
    let home = machine();
    let iskillo = core(&home, &[&repo]);

    install(&iskillo, &check(&iskillo, &repo.link()), &everywhere(false));

    let overrides = &json(&home, ".claude/settings.json")["skillOverrides"];
    assert_eq!(overrides["foo-bar"], "off");
    assert_eq!(overrides.get("Foo Bar"), None);
    let state = iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.name == "Foo Bar")
        .and_then(|item| item.entry(Harness::ClaudeCode))
        .map(|entry| entry.state);
    assert_eq!(state, Some(State::Off));
}

#[test]
fn a_skill_named_differently_from_its_folder_is_on_in_its_project_under_its_folder_name() {
    for sharing in [Sharing::JustMe, Sharing::SharedViaGit] {
        let repo =
            FakeRepo::new("acme", "kit").file("skills/foo-bar/SKILL.md", &skill_md("Foo Bar"));
        let home = machine();
        let iskillo = core(&home, &[&repo]);
        let choices = InstallChoices {
            project: Some(home.join(names::ACME_WEB)),
            harnesses: Some(vec![HarnessChoice {
                harness: Harness::ClaudeCode,
                sharing: Some(sharing),
            }]),
            ..everywhere(true)
        };

        install(&iskillo, &check(&iskillo, &repo.link()), &choices);

        let file = match sharing {
            Sharing::JustMe => "settings.local.json",
            Sharing::SharedViaGit => "settings.json",
        };
        let project = json(&home, &format!("{}/.claude/{file}", names::ACME_WEB));
        assert_eq!(project["skillOverrides"]["foo-bar"], "on");
        assert_eq!(project["skillOverrides"].get("Foo Bar"), None);
        let user = json(&home, ".claude/settings.json");
        assert_eq!(user["skillOverrides"]["foo-bar"], "off");
    }
}

#[test]
fn a_claude_code_value_already_under_the_new_folders_name_is_refused_in_plain_words() {
    // A "name only" left under `foo-bar` (from a Skill since removed) would
    // be overwritten by the install's own switch.
    let repo = FakeRepo::new("acme", "kit").file("skills/foo-bar/SKILL.md", &skill_md("Foo Bar"));
    let home = machine();
    let settings = "{\n  \"skillOverrides\": {\n    \"foo-bar\": \"name-only\"\n  }\n}\n";
    home.write(".claude/settings.json", settings);
    let iskillo = core(&home, &[&repo]);

    let refused = iskillo
        .plan_install(&check(&iskillo, &repo.link()).copy, &everywhere(false))
        .expect_err("refused");

    assert!(
        matches!(&refused, InstallError::ClaudeCodeListsTheName { name, .. } if name == "foo-bar"),
        "{refused:?}"
    );
    let sep = std::path::MAIN_SEPARATOR;
    assert_eq!(
        refused.to_string(),
        format!(
            "Claude Code's settings already list a skill called foo-bar as \u{201c}name only\u{201d} \
             (~{sep}.claude{sep}settings.json), a setting iskillo leaves as it is, so nothing was \
             installed. Remove that entry with /skills in Claude Code, or install without Claude Code"
        )
    );
    assert_eq!(
        std::fs::read_to_string(home.join(".claude/settings.json")).unwrap(),
        settings
    );
}

#[test]
fn a_nested_name_field_is_not_the_skills_name() {
    let repo = FakeRepo::new("acme", "kit").file(
        "skills/real-name/SKILL.md",
        "---\nmetadata:\n  name: decoy\nname: real-name\ndescription: A test skill.\n---\n",
    );
    let home = machine();
    let iskillo = core(&home, &[&repo]);
    let checked = check(&iskillo, &repo.link());

    let plan = iskillo
        .plan_install(&checked.copy, &everywhere(true))
        .unwrap();

    assert_eq!(checked.report.inventory.skills[0].name, "real-name");
    assert_eq!(plan.skill, "real-name");
    assert!(plan.item_id.ends_with("/real-name"), "{}", plan.item_id);
}

#[test]
fn a_skill_at_the_top_of_a_repository_without_a_usable_name_takes_the_repositorys() {
    for front in ["description: No name.", "name: Not A Folder!"] {
        let repo = FakeRepo::new("acme", "habit-log")
            .file("SKILL.md", &format!("---\n{front}\n---\n\nHello.\n"));
        let home = machine();
        let iskillo = core(&home, &[&repo]);

        install(&iskillo, &check(&iskillo, &repo.link()), &everywhere(true));

        assert!(home.join(".agents/skills/habit-log/SKILL.md").is_file());
        let lock = json(&home, ".agents/.skill-lock.json");
        assert_eq!(lock["skills"]["habit-log"]["skillPath"], "SKILL.md");
    }
}

#[test]
fn a_skill_at_the_top_of_a_linked_folder_without_a_name_takes_that_folders() {
    let repo = FakeRepo::new("acme", "kit").file(
        "tools/habit-log/SKILL.md",
        "---\ndescription: No name.\n---\n",
    );
    let home = machine();
    let iskillo = core(&home, &[&repo]);
    let link = format!("{}/tree/main/tools/habit-log", repo.link());

    install(&iskillo, &check(&iskillo, &link), &everywhere(true));

    assert!(home.join(".agents/skills/habit-log/SKILL.md").is_file());
}

#[test]
fn names_windows_cant_use_as_folders_are_refused_everywhere() {
    for name in ["CON", "nul.txt", "dot.", "com1"] {
        let repo = FakeRepo::new("acme", name).file("SKILL.md", &skill_md(name));
        let home = machine();
        let iskillo = core(&home, &[&repo]);
        let checked = check(&iskillo, &repo.link());

        let refused = iskillo.plan_install(&checked.copy, &everywhere(true));

        assert!(
            matches!(refused, Err(iskillo_core::InstallError::UnsafeName(_))),
            "{name}: {refused:?}"
        );
    }
}

// --- 10: Undo never deletes what the user put in the Skill --------------------

#[test]
fn undo_keeps_a_link_or_an_empty_folder_the_user_added_inside_the_skill() {
    for what in ["link", "folder"] {
        let repo = one_skill("acme", "first");
        let home = machine();
        let iskillo = core(&home, &[&repo]);
        let id = install(&iskillo, &check(&iskillo, &repo.link()), &everywhere(true));
        let added = home.join(".agents/skills/first/added");
        match what {
            "link" => {
                home.link_dir(
                    ".agents/skills/first/added",
                    LinkTarget::InHome(names::ACME_WEB),
                );
            }
            _ => std::fs::create_dir(&added).unwrap(),
        }

        let refused = iskillo.undo(id);

        assert!(
            matches!(refused, Err(iskillo_core::WriteError::ChangedSince { .. })),
            "{what}: {refused:?}"
        );
        assert!(added.exists(), "{what} is still there");
    }
}

// --- 12: two Skills with one name ---------------------------------------------

#[test]
fn each_of_two_skills_with_one_name_can_be_picked_by_its_path() {
    let repo = FakeRepo::new("acme", "kit")
        .file("a/twin/SKILL.md", &format!("{}From a.\n", skill_md("twin")))
        .file("b/twin/SKILL.md", &format!("{}From b.\n", skill_md("twin")));
    for (path, words) in [
        ("a/twin/SKILL.md", "From a."),
        ("b/twin/SKILL.md", "From b."),
    ] {
        let home = machine();
        let iskillo = core(&home, &[&repo]);
        let checked = check(&iskillo, &repo.link());
        let choices = InstallChoices {
            skill: Some(path.into()),
            ..everywhere(true)
        };

        install(&iskillo, &checked, &choices);

        let text = std::fs::read_to_string(home.join(".agents/skills/twin/SKILL.md")).unwrap();
        assert!(text.contains(words), "{path}: {text}");
    }
    let home = machine();
    let iskillo = core(&home, &[&repo]);
    let checked = check(&iskillo, &repo.link());
    let by_name = InstallChoices {
        skill: Some("twin".into()),
        ..everywhere(true)
    };
    let refused = iskillo.plan_install(&checked.copy, &by_name);
    assert!(
        matches!(
            refused,
            Err(iskillo_core::InstallError::ChooseASkill { .. })
        ),
        "a name two skills share picks neither: {refused:?}"
    );
}

// --- 13: one file can't hold both the Everywhere and the Project setting ------

#[test]
fn a_project_whose_settings_file_is_the_everywhere_one_is_refused_for_shared_via_git() {
    let repo = one_skill("acme", "first");
    let home = machine();
    let iskillo = core(&home, &[&repo]);
    let checked = check(&iskillo, &repo.link());
    let choices = InstallChoices {
        project: Some(home.path().to_path_buf()),
        harnesses: Some(vec![HarnessChoice {
            harness: Harness::ClaudeCode,
            sharing: Some(Sharing::SharedViaGit),
        }]),
        ..everywhere(true)
    };

    let refused = iskillo
        .plan_install(&checked.copy, &choices)
        .expect_err("refused")
        .to_string();

    assert!(refused.contains("settings.json"), "{refused}");
    assert!(refused.contains("everywhere"), "{refused}");
}

// --- 14: why Undo was refused ---------------------------------------------------

#[test]
fn undo_refused_because_the_skill_was_turned_on_says_so_and_how_to_go_on() {
    let repo = one_skill("acme", "first");
    let home = machine();
    let iskillo = core(&home, &[&repo]);
    let id = install(&iskillo, &check(&iskillo, &repo.link()), &everywhere(false));
    let on = iskillo
        .plan_turn("first", Harness::ClaudeCode, Scope::Global, true)
        .unwrap();
    let on = iskillo.apply(&on).unwrap();

    let refused = iskillo.undo(id).expect_err("refused").to_string();

    assert!(refused.contains("first"), "{refused}");
    assert!(refused.contains("Claude Code"), "{refused}");
    assert!(refused.contains("turned on or off"), "{refused}");
    assert!(refused.contains("Nothing was changed"), "{refused}");
    // And what it says to do works.
    iskillo.undo(on.id).expect("undoes turning it on");
    iskillo.undo(id).expect("then undoes the install");
    assert!(!home.join(".agents/skills/first").exists());
}
