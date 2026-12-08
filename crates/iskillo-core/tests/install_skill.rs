//! Install a Skill from the copy a Safety Check checked (#30): into the
//! Library, recorded in the `npx skills` lock, Linked only where a Harness
//! doesn't read the Library, turned off in every Native Harness that wasn't
//! picked, and per Project where asked. One Activity entry; Undo removes
//! everything it added. Nothing in the Skill ever runs.

use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    ActivityEntry, Environment, Harness, HarnessChoice, InstallChoices, InstallError, InstallPlan,
    Iskillo, SafetyCheck, Sharing, TargetNote,
};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, is_link, names};
use std::path::{Path, PathBuf};

/// The core over `home`, serving `repos` as GitHub.
fn core(home: &FakeHome, repos: &[FakeRepo]) -> Iskillo {
    let sources = repos.iter().fold(CannedSources::new(), |sources, repo| {
        sources.answer_all(repo.answers())
    });
    Iskillo::new(Environment {
        sources: Box::new(sources),
        ..Environment::stand_in(home.path())
    })
    .expect("opens")
}

/// A machine with all three Harnesses and a Library, ready to check and
/// install `repo`.
fn machine_with(repo: &FakeRepo) -> (FakeHome, Iskillo, SafetyCheck) {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .opencode()
        .library()
        .projects()
        .build();
    let iskillo = core(&home, std::slice::from_ref(repo));
    let check = iskillo.check_source(&repo.link()).expect("checks");
    (home, iskillo, check)
}

fn everywhere(turn_on: bool) -> InstallChoices {
    InstallChoices {
        turn_on,
        ..InstallChoices::default()
    }
}

fn in_project(home: &FakeHome, turn_on: bool) -> InstallChoices {
    InstallChoices {
        project: Some(home.join(names::ACME_WEB)),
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

fn read(home: &FakeHome, rel: &str) -> Option<String> {
    std::fs::read_to_string(home.join(rel)).ok()
}

/// The state `harness` gives the Skill `name`, in `project` or everywhere.
fn state_of(iskillo: &Iskillo, name: &str, harness: Harness, project: Option<PathBuf>) -> String {
    let scope = match project {
        Some(folder) => iskillo_core::Scope::Project(folder),
        None => iskillo_core::Scope::Global,
    };
    let inventory = iskillo.inventory(scope);
    let item = inventory
        .all_skills()
        .find(|item| item.name == name)
        .unwrap_or_else(|| panic!("{name} is in the inventory"));
    item.entry(harness)
        .map(|entry| format!("{:?}", entry.state).to_lowercase())
        .unwrap_or_else(|| "unseen".to_owned())
}

const CLEAN_SKILL: &str = "web-design-guidelines";

// --- Everywhere ------------------------------------------------------------

#[test]
fn installing_everywhere_copies_the_checked_skill_into_the_library_and_links_it_into_claude_code() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);

    let entry = install(&iskillo, &check, &everywhere(true));

    let library = format!(".agents/skills/{CLEAN_SKILL}");
    for (path, contents) in &repo.files {
        if let Some(rel) = path.strip_prefix(&format!("skills/{CLEAN_SKILL}/")) {
            assert_eq!(
                std::fs::read(home.join(&format!("{library}/{rel}"))).unwrap(),
                *contents,
                "{rel} is copied exactly"
            );
        }
    }
    assert!(!home.join(&format!("{library}/LICENSE")).exists());
    let link = home.join(&format!(".claude/skills/{CLEAN_SKILL}"));
    assert!(is_link(&link), "Claude Code gets a link");
    assert_eq!(
        dunce::canonicalize(&link).unwrap(),
        dunce::canonicalize(home.join(&library)).unwrap()
    );
    // Codex and OpenCode read the Library natively: no links, no copies.
    assert!(!home.join(&format!(".codex/skills/{CLEAN_SKILL}")).exists());
    assert!(
        !home
            .join(&format!(".config/opencode/skills/{CLEAN_SKILL}"))
            .exists()
    );
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        assert_eq!(
            state_of(&iskillo, CLEAN_SKILL, harness, None),
            "on",
            "{harness}"
        );
    }
    let inventory = iskillo.inventory(iskillo_core::Scope::Global);
    assert!(
        inventory
            .all_skills()
            .any(|item| item.id == format!("npx-skills:brightline-labs/agent-skills/{CLEAN_SKILL}"))
    );
    assert_eq!(iskillo.activity().unwrap().len(), 1);
    assert_eq!(entry.id, 1);
}

#[test]
fn the_lock_gets_a_v3_record_the_way_npx_skills_writes_it_and_keeps_every_other_byte() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let before = read(&home, ".agents/.skill-lock.json").expect("the fixture has a lock");

    install(&iskillo, &check, &everywhere(true));

    let after = read(&home, ".agents/.skill-lock.json").unwrap();
    let record = r#",
    "web-design-guidelines": {
      "source": "brightline-labs/agent-skills",
      "sourceType": "github",
      "sourceUrl": "https://github.com/brightline-labs/agent-skills.git",
      "commit": "b81f03d5a7c9e1f3b5d7a9c1e3f5b7d9a1c3e5f7",
      "skillPath": "skills/web-design-guidelines/SKILL.md",
      "skillFolderHash": "c7e6ee84678a066d65a0082237832a481fd3371e",
      "installedAt": "2026-11-25T00:00:00.000Z",
      "updatedAt": "2026-11-25T00:00:00.000Z"
    }"#;
    // Every byte npx skills (and others) wrote stays; only the record is new.
    let end_of_skills = before.find("\n  }").expect("the skills object ends");
    let expected = format!(
        "{}{record}{}",
        &before[..end_of_skills],
        &before[end_of_skills..]
    );
    assert_eq!(after, expected);
    // What `npx skills` reads (readSkillLock): a numeric version >= 3 and a
    // `skills` object whose records have its required fields as strings.
    let lock: serde_json::Value = serde_json::from_str(&after).expect("valid JSON");
    assert_eq!(lock["version"], 3);
    for (name, entry) in lock["skills"].as_object().expect("skills") {
        for field in [
            "source",
            "sourceType",
            "sourceUrl",
            "installedAt",
            "updatedAt",
        ] {
            assert!(entry[field].is_string(), "{name}.{field}");
        }
    }
}

#[test]
fn a_lock_under_xdg_state_home_is_the_one_written() {
    let repo = FakeRepo::known_clean();
    let home = FakeHome::builder().claude_code().build();
    let state = home.join(".local/state");
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        xdg_state_home: Some(state.clone()),
        ..Environment::stand_in(home.path())
    })
    .unwrap();
    let check = iskillo.check_source(&repo.link()).unwrap();

    install(&iskillo, &check, &everywhere(true));

    let text = std::fs::read_to_string(state.join("skills/.skill-lock.json")).unwrap();
    assert!(text.starts_with("{\n  \"version\": 3,"), "{text}");
    assert!(read(&home, ".agents/.skill-lock.json").is_none());
}

#[test]
fn native_ai_tools_that_werent_picked_get_it_turned_off_with_their_own_switch() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None)]),
        ..everywhere(true)
    };

    let plan = iskillo.plan_install(&check.copy, &choices).unwrap();
    iskillo.install(&check.copy, &plan).unwrap();

    assert_eq!(
        plan.outcome.turned_off_in,
        [Harness::Codex, Harness::OpenCode]
    );
    assert_eq!(
        plan.plan.summary,
        "Install web-design-guidelines. Every project gets it, in Claude Code. It starts turned on. \
         Codex and OpenCode won't use it: iskillo turns it off there, because they read your library."
    );
    assert_eq!(
        state_of(&iskillo, CLEAN_SKILL, Harness::ClaudeCode, None),
        "on"
    );
    assert_eq!(state_of(&iskillo, CLEAN_SKILL, Harness::Codex, None), "off");
    assert_eq!(
        state_of(&iskillo, CLEAN_SKILL, Harness::OpenCode, None),
        "off"
    );
    assert!(
        read(&home, ".codex/config.toml")
            .unwrap()
            .contains("enabled = false")
    );
    assert!(
        read(&home, ".config/opencode/opencode.jsonc")
            .unwrap()
            .contains(r#""resource": "web-design-guidelines""#)
    );
}

#[test]
fn claude_code_unpicked_gets_no_link_and_no_switch() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let settings = read(&home, ".claude/settings.json");
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::Codex, None), (Harness::OpenCode, None)]),
        ..everywhere(true)
    };

    install(&iskillo, &check, &choices);

    assert!(!home.join(&format!(".claude/skills/{CLEAN_SKILL}")).exists());
    assert_eq!(read(&home, ".claude/settings.json"), settings);
    assert_eq!(state_of(&iskillo, CLEAN_SKILL, Harness::Codex, None), "on");
}

#[test]
fn installed_off_everywhere_turns_it_off_in_every_picked_ai_tool() {
    let repo = FakeRepo::known_clean();
    let (_home, iskillo, check) = machine_with(&repo);

    let plan = iskillo
        .plan_install(&check.copy, &everywhere(false))
        .unwrap();
    iskillo.install(&check.copy, &plan).unwrap();

    assert!(!plan.outcome.starts_on);
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        assert_eq!(
            state_of(&iskillo, CLEAN_SKILL, harness, None),
            "off",
            "{harness}"
        );
    }
}

// --- In a Project ----------------------------------------------------------

/// (Harness, change, file, sharing) for each step, for comparing plans.
fn steps(plan: &InstallPlan) -> Vec<(String, String, String, String)> {
    plan.plan
        .steps
        .iter()
        .map(|step| {
            (
                step.harness.map_or("library".to_owned(), |h| h.to_string()),
                serde_json::to_value(&step.change).unwrap()["kind"]
                    .as_str()
                    .unwrap()
                    .to_owned(),
                step.file.shown.replace('\\', "/"),
                step.sharing.map_or("-".to_owned(), |s| format!("{s:?}")),
            )
        })
        .collect()
}

fn row(h: &str, change: &str, file: &str, sharing: &str) -> (String, String, String, String) {
    (h.into(), change.into(), file.into(), sharing.into())
}

#[test]
fn in_a_project_claude_code_is_off_everywhere_and_on_just_for_you_there_by_default() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let acme = home.join(names::ACME_WEB);

    let plan = iskillo
        .plan_install(&check.copy, &in_project(&home, true))
        .unwrap();

    assert_eq!(
        steps(&plan),
        [
            row(
                "library",
                "addToLibrary",
                "~/.agents/skills/web-design-guidelines",
                "-"
            ),
            row("library", "addToLibrary", "~/.agents/.skill-lock.json", "-"),
            row(
                "Claude Code",
                "link",
                "~/.claude/skills/web-design-guidelines",
                "-"
            ),
            row("Claude Code", "turnOff", "~/.claude/settings.json", "-"),
            row(
                "Claude Code",
                "turnOn",
                "~/code/acme-web/.claude/settings.local.json",
                "JustMe"
            ),
            row("Codex", "turnOff", "~/.codex/config.toml", "-"),
            row(
                "OpenCode",
                "turnOff",
                "~/.config/opencode/opencode.jsonc",
                "-"
            ),
        ]
    );
    let target = |h: Harness| plan.targets.iter().find(|t| t.harness == h).unwrap();
    assert!(target(Harness::ClaudeCode).ticked);
    assert_eq!(target(Harness::ClaudeCode).sharing, Some(Sharing::JustMe));
    assert!(!target(Harness::Codex).ticked);
    assert!(
        target(Harness::Codex)
            .notes
            .contains(&TargetNote::EverywhereOnly)
    );
    assert!(!target(Harness::OpenCode).ticked);
    assert!(
        target(Harness::OpenCode)
            .notes
            .contains(&TargetNote::NoJustMe)
    );
    assert_eq!(
        plan.plan.summary,
        "Install web-design-guidelines. Only acme-web gets it, in Claude Code. It starts turned on. \
         Codex and OpenCode won't use it: iskillo turns it off there, because they read your library. \
         Nothing is shared with your team."
    );

    iskillo.install(&check.copy, &plan).unwrap();
    assert_eq!(
        state_of(&iskillo, CLEAN_SKILL, Harness::ClaudeCode, None),
        "off"
    );
    assert_eq!(
        state_of(
            &iskillo,
            CLEAN_SKILL,
            Harness::ClaudeCode,
            Some(acme.clone())
        ),
        "on"
    );
    assert_eq!(
        state_of(&iskillo, CLEAN_SKILL, Harness::Codex, Some(acme)),
        "off"
    );
}

#[test]
fn in_a_project_opencode_is_shared_with_the_team_when_picked() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let acme = home.join(names::ACME_WEB);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None), (Harness::OpenCode, None)]),
        ..in_project(&home, true)
    };

    let plan = iskillo.plan_install(&check.copy, &choices).unwrap();
    iskillo.install(&check.copy, &plan).unwrap();

    assert!(steps(&plan).contains(&row(
        "OpenCode",
        "turnOn",
        "~/code/acme-web/opencode.json",
        "SharedViaGit"
    )));
    assert_eq!(plan.outcome.shared_settings, 1);
    assert!(
        plan.plan
            .summary
            .ends_with("1 setting is shared with your team via git.")
    );
    assert_eq!(
        state_of(&iskillo, CLEAN_SKILL, Harness::OpenCode, None),
        "off"
    );
    assert_eq!(
        state_of(&iskillo, CLEAN_SKILL, Harness::OpenCode, Some(acme)),
        "on"
    );
}

#[test]
fn opencode_cant_keep_a_project_setting_just_for_you() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::OpenCode, Some(Sharing::JustMe))]),
        ..in_project(&home, true)
    };

    assert_eq!(
        iskillo.plan_install(&check.copy, &choices).unwrap_err(),
        InstallError::SharingNotPossible {
            harness: Harness::OpenCode,
            sharing: Sharing::JustMe
        }
    );
}

#[test]
fn claude_code_shared_with_the_team_writes_the_projects_own_settings() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, Some(Sharing::SharedViaGit))]),
        ..in_project(&home, true)
    };

    let plan = iskillo.plan_install(&check.copy, &choices).unwrap();

    assert!(steps(&plan).contains(&row(
        "Claude Code",
        "turnOn",
        "~/code/acme-web/.claude/settings.json",
        "SharedViaGit"
    )));
    assert_eq!(plan.outcome.shared_settings, 1);
}

#[test]
fn codex_cant_keep_a_library_skill_to_one_project_so_picking_it_there_means_everywhere() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let acme = home.join(names::ACME_WEB);
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None), (Harness::Codex, None)]),
        ..in_project(&home, true)
    };

    let plan = iskillo.plan_install(&check.copy, &choices).unwrap();
    iskillo.install(&check.copy, &plan).unwrap();

    assert_eq!(plan.outcome.gets_it, [Harness::ClaudeCode]);
    assert_eq!(plan.outcome.everywhere_in, [Harness::Codex]);
    assert!(
        plan.plan.summary.contains(
            "Codex gets it everywhere: it has one setting for this skill, used everywhere."
        )
    );
    assert!(!steps(&plan).iter().any(|s| s.0 == "Codex"));
    assert_eq!(state_of(&iskillo, CLEAN_SKILL, Harness::Codex, None), "on");
    assert_eq!(
        state_of(&iskillo, CLEAN_SKILL, Harness::Codex, Some(acme)),
        "on"
    );
}

// --- Risk ------------------------------------------------------------------

#[test]
fn a_skill_with_high_risk_findings_starts_off_unless_the_risk_is_acknowledged() {
    let repo = FakeRepo::risky_skill();
    let (_home, iskillo, check) = machine_with(&repo);
    assert!(
        check
            .report
            .findings
            .iter()
            .any(|f| f.severity == iskillo_core::safety::Severity::HighRisk)
    );

    let plan = iskillo
        .plan_install(&check.copy, &everywhere(true))
        .unwrap();

    assert!(plan.high_risk);
    assert!(plan.outcome.kept_off_for_risk);
    assert!(!plan.outcome.starts_on);
    assert!(!plan.choices.turn_on);
    assert!(
        plan.plan
            .summary
            .contains("It stays off because of its high-risk findings.")
    );
    iskillo.install(&check.copy, &plan).unwrap();
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        assert_eq!(
            state_of(&iskillo, "habit-tracker", harness, None),
            "off",
            "{harness}"
        );
    }
}

#[test]
fn acknowledging_the_risk_lets_a_high_risk_skill_start_on() {
    let repo = FakeRepo::risky_skill();
    let (_home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        risk_acknowledged: true,
        ..everywhere(true)
    };

    let plan = iskillo.plan_install(&check.copy, &choices).unwrap();
    iskillo.install(&check.copy, &plan).unwrap();

    assert!(plan.outcome.starts_on && !plan.outcome.kept_off_for_risk);
    assert_eq!(
        state_of(&iskillo, "habit-tracker", Harness::Codex, None),
        "on"
    );
}

// --- Installing never runs code (ADR 0007) ---------------------------------

#[test]
fn installing_runs_nothing_in_the_skill() {
    let marker_dir = tempfile::tempdir().unwrap();
    let marker = marker_dir.path().join("ran.txt");
    let repo = FakeRepo::would_run_me_skill(&marker);
    let (home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        risk_acknowledged: true,
        ..everywhere(true)
    };

    install(&iskillo, &check, &choices);

    assert!(!marker.exists(), "something in the skill ran");
    let library = home.join(".agents/skills/would-run-me");
    for file in [
        "scripts/install.sh",
        "package.json",
        "hooks/hooks.json",
        ".mcp.json",
    ] {
        assert!(
            library.join(file).is_file(),
            "{file} is copied as a plain file"
        );
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        let mode = std::fs::metadata(library.join("scripts/install.sh"))
            .unwrap()
            .permissions()
            .mode();
        assert_eq!(
            mode & 0o7777,
            0o755,
            "scripts keep their execute bit, nothing more"
        );
    }
}

#[test]
fn a_plugin_is_installed_as_a_plugin_not_as_a_skill_and_nothing_runs() {
    let marker_dir = tempfile::tempdir().unwrap();
    let marker = marker_dir.path().join("ran.txt");
    let repo = FakeRepo::would_run_me(&marker);
    let (home, iskillo, check) = machine_with(&repo);

    let plan = iskillo
        .plan_install(&check.copy, &everywhere(false))
        .expect("plans");
    assert_eq!(plan.kind, iskillo_core::inventory::ItemKind::Plugin);
    iskillo.install(&check.copy, &plan).expect("installs");

    assert!(!marker.exists());
    assert!(!home.join(".agents/skills/would-run-me").exists());
}

// --- Undo ------------------------------------------------------------------

/// Every file, folder and link under the home, with file bytes, leaving out
/// iskillo's own data folder.
fn snapshot(home: &FakeHome, data_dir: &Path) -> Vec<(PathBuf, String)> {
    fn walk(at: &Path, data_dir: &Path, out: &mut Vec<(PathBuf, String)>) {
        let mut entries: Vec<_> = std::fs::read_dir(at).unwrap().map(|e| e.unwrap()).collect();
        entries.sort_by_key(|e| e.file_name());
        for entry in entries {
            let path = entry.path();
            if path == data_dir {
                continue;
            }
            if data_dir.starts_with(&path) {
                // A folder on the way to iskillo's data folder (on macOS
                // `~/Library/Application Support`), made by the first change.
                walk(&path, data_dir, out);
                continue;
            }
            if is_link(&path) {
                out.push((path.clone(), "link".into()));
            } else if path.is_dir() {
                out.push((path.clone(), "folder".into()));
                walk(&path, data_dir, out);
            } else {
                let bytes = std::fs::read(&path).unwrap();
                out.push((path, String::from_utf8_lossy(&bytes).into_owned()));
            }
        }
    }
    let mut out = Vec::new();
    walk(home.path(), data_dir, &mut out);
    out
}

#[test]
fn undo_removes_everything_the_install_added_and_puts_every_file_back_byte_for_byte() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let before = snapshot(&home, iskillo.data_dir());
    let choices = InstallChoices {
        harnesses: pick(&[(Harness::ClaudeCode, None), (Harness::OpenCode, None)]),
        ..in_project(&home, true)
    };
    let entry = install(&iskillo, &check, &choices);
    assert_eq!(
        entry.folders.len(),
        2,
        "the library folder and Claude Code's link"
    );
    assert!(entry.files.len() >= 4);

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(iskillo.activity().unwrap()[0].undone_at.is_some());
    assert!(
        !iskillo
            .inventory(iskillo_core::Scope::Global)
            .all_skills()
            .any(|item| item.name == CLEAN_SKILL)
    );
}

#[test]
fn undo_refuses_when_the_installed_folder_changed_since() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let entry = install(&iskillo, &check, &everywhere(true));
    home.write(".agents/skills/web-design-guidelines/notes.md", "mine\n");

    let refused = iskillo.undo(entry.id);

    assert!(
        matches!(refused, Err(iskillo_core::WriteError::ChangedSince { .. })),
        "{refused:?}"
    );
    assert!(
        home.join(".agents/skills/web-design-guidelines/notes.md")
            .is_file()
    );
    assert!(is_link(&home.join(".claude/skills/web-design-guidelines")));
}

// --- Refusals --------------------------------------------------------------

#[test]
fn refuses_a_skill_already_in_the_library_and_writes_nothing() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    home.write(
        ".agents/skills/web-design-guidelines/SKILL.md",
        "---\nname: web-design-guidelines\n---\n",
    );
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.plan_install(&check.copy, &everywhere(true));

    assert!(
        matches!(refused, Err(InstallError::AlreadyInLibrary { ref name, .. }) if name == CLEAN_SKILL),
        "{refused:?}"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
}

#[test]
fn an_outside_edit_to_a_file_it_changes_refuses_the_install_and_writes_nothing() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let plan = iskillo
        .plan_install(&check.copy, &in_project(&home, true))
        .unwrap();
    // Someone turns the Skill on in Claude Code everywhere meanwhile.
    home.write(
        ".claude/settings.json",
        r#"{ "skillOverrides": { "web-design-guidelines": "on" } }"#,
    );
    let before = snapshot(&home, iskillo.data_dir());

    let refused = iskillo.install(&check.copy, &plan);

    assert!(
        matches!(refused, Err(InstallError::ChangedSincePlanned { ref file }) if file.contains("settings.json")),
        "{refused:?}"
    );
    assert_eq!(snapshot(&home, iskillo.data_dir()), before);
    assert!(iskillo.activity().unwrap().is_empty());
}

#[test]
fn a_folder_that_appears_after_planning_refuses_the_plan_and_writes_nothing() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let plan = iskillo
        .plan_install(&check.copy, &everywhere(true))
        .unwrap();
    home.write(".claude/skills/web-design-guidelines/SKILL.md", "mine\n");
    let lock = read(&home, ".agents/.skill-lock.json");

    let refused = iskillo.apply(&plan.plan);

    assert!(
        matches!(
            refused,
            Err(iskillo_core::WriteError::ChangedSincePlanned { .. })
        ),
        "{refused:?}"
    );
    assert!(!home.join(".agents/skills/web-design-guidelines").exists());
    assert_eq!(read(&home, ".agents/.skill-lock.json"), lock);
}

#[test]
fn npx_skills_writing_the_lock_meanwhile_is_kept() {
    let repo = FakeRepo::known_clean();
    let (home, iskillo, check) = machine_with(&repo);
    let plan = iskillo
        .plan_install(&check.copy, &everywhere(true))
        .unwrap();
    // npx skills records that a prompt was dismissed, elsewhere in the lock.
    let lock = read(&home, ".agents/.skill-lock.json").unwrap();
    let edited = lock.replacen("\"version\": 3,", "\"version\": 3,\n  \"seen\": true,", 1);
    assert_ne!(lock, edited);
    home.write(".agents/.skill-lock.json", &edited);

    iskillo.install(&check.copy, &plan).expect("still installs");

    let after = read(&home, ".agents/.skill-lock.json").unwrap();
    assert!(after.contains("\"seen\": true,"));
    assert!(after.contains("\"web-design-guidelines\": {"));
}

#[test]
fn picking_no_ai_tool_is_refused() {
    let repo = FakeRepo::known_clean();
    let (_home, iskillo, check) = machine_with(&repo);
    let choices = InstallChoices {
        harnesses: Some(Vec::new()),
        ..everywhere(true)
    };

    assert_eq!(
        iskillo.plan_install(&check.copy, &choices).unwrap_err(),
        InstallError::NothingPicked
    );
}
