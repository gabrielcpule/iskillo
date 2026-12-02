//! A Plugin or a Skill is on or off, whichever screen says so: the Plugins
//! list, its Skills and MCP Servers in their own lists, an Item's page and
//! Check my setup all give the same answer, Everywhere and in a Project.

use iskillo_core::inventory::{Scope, Source, State};
use iskillo_core::mcp::McpSource;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    Environment, Harness, HarnessChoice, InstallChoices, Iskillo, RowPlace, SetupFindingKind,
};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, names};
use std::fs;

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn edit(home: &FakeHome, rel: &str, from: &str, to: &str) {
    let text = fs::read_to_string(home.join(rel)).unwrap();
    assert!(text.contains(from), "{rel} has {from:?}");
    home.write(rel, &text.replace(from, to));
}

/// Checks every Plugin against its Skills, MCP Servers and their pages.
fn assert_one_state(what: &str, home: &FakeHome) {
    let iskillo = open(home);
    let acme = home.join(names::ACME_WEB);
    for scope in [Scope::Global, Scope::Project(acme)] {
        let inventory = iskillo.inventory(scope.clone());
        let plugins = iskillo.plugins(scope.clone());
        let state_of = |harness: Harness, plugin: &str, marketplace: &str| {
            plugins
                .all()
                .find(|p| p.harness == harness && p.name == plugin && p.marketplace == marketplace)
                .unwrap_or_else(|| panic!("{what}: no {harness} plugin {plugin}"))
                .state
        };
        let mut compared = 0;
        for group in &inventory.skills {
            let Source::Plugin {
                plugin,
                marketplace,
            } = &group.source
            else {
                continue;
            };
            for item in &group.items {
                for entry in &item.harnesses {
                    compared += 1;
                    assert_eq!(
                        entry.state,
                        state_of(entry.harness, plugin, marketplace),
                        "{what}, {scope:?}: {} in {}",
                        item.name,
                        entry.harness
                    );
                }
                let page = iskillo
                    .item_detail(&item.id, scope.clone())
                    .unwrap_or_else(|| panic!("{what}: no page for {}", item.name));
                for row in &page.rows {
                    let at = match &row.place {
                        RowPlace::Everywhere => Scope::Global,
                        RowPlace::Project { folder, .. } => Scope::Project(folder.path.clone()),
                        RowPlace::Worktree { .. } => continue,
                    };
                    let there = iskillo.inventory(at.clone());
                    let listed = there.all_skills().find(|i| i.id == item.id);
                    for cell in &row.cells {
                        assert_eq!(
                            cell.entry.as_ref().map(|e| e.state),
                            listed.and_then(|i| i.entry(cell.harness)).map(|e| e.state),
                            "{what}, page of {} opened from {scope:?}, row {at:?}",
                            item.name
                        );
                    }
                }
            }
        }
        for group in &inventory.mcp_servers {
            let McpSource::Plugin {
                plugin,
                marketplace,
            } = &group.source
            else {
                continue;
            };
            for server in &group.items {
                for entry in &server.harnesses {
                    compared += 1;
                    assert_eq!(
                        entry.state,
                        state_of(entry.harness, plugin, marketplace),
                        "{what}, {scope:?}: server {}",
                        server.name
                    );
                }
            }
        }
        assert!(compared >= 5, "{what}: {compared} compared");
    }
    for finding in iskillo.check_my_setup().findings {
        let SetupFindingKind::Mismatch {
            off_in,
            on_in,
            skills,
        } = finding.kind
        else {
            continue;
        };
        let inventory = iskillo.inventory(Scope::Global);
        for skill in skills {
            let states = |harnesses: &[Harness], state: State| {
                inventory.all_skills().any(|item| {
                    item.name == skill
                        && harnesses
                            .iter()
                            .all(|h| item.entry(*h).is_some_and(|e| e.state == state))
                })
            };
            assert!(states(&off_in, State::Off) && states(&on_in, State::On));
        }
    }
}

#[test]
fn every_screen_gives_a_plugin_one_state() {
    let home = FakeHome::machine();
    assert_one_state("as it is", &home);

    edit(
        &home,
        ".claude/settings.json",
        "\"commit-helper@acme-tools\": true",
        "\"commit-helper@acme-tools\": false",
    );
    assert_one_state("turned off", &home);

    let home = FakeHome::machine();
    edit(
        &home,
        ".claude/settings.json",
        ",\n    \"eng-kit@acme-tools\": true",
        "",
    );
    assert_one_state("with no entry", &home);

    let home = FakeHome::machine();
    home.write(
        "code/acme-web/.claude/settings.local.json",
        "{ \"enabledPlugins\": { \"eng-kit@acme-tools\": false, \"pdf-kit@acme-tools\": true } }\n",
    );
    assert_one_state("set for a Project", &home);

    let home = FakeHome::machine();
    home.write(
        "etc/claude-code/managed-settings.json",
        "{ \"enabledPlugins\": { \"eng-kit@acme-tools\": false, \"pdf-kit@acme-tools\": true } }\n",
    );
    assert_one_state("decided by the organization", &home);

    let home = FakeHome::machine();
    let config = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    home.write(
        ".codex/config.toml",
        &format!("{config}\n[features]\nplugins = false\n"),
    );
    assert_one_state("with Codex's Plugins off", &home);

    let home = FakeHome::machine();
    edit(
        &home,
        ".codex/config.toml",
        "[plugins.\"lint-pack@acme-tools\"]\nenabled = true",
        "[plugins.\"lint-pack@acme-tools\"]\nenabled = false",
    );
    assert_one_state("a Codex Plugin off", &home);
}

// --- A Skill iskillo installed whose folder and SKILL.md names differ --------

const SKILL: &str = "Tidy Up";
const FOLDER: &str = "tidy-up";

/// The machine with "Tidy Up" (in `tidy-up/`) installed on in `harnesses`.
fn installed(harnesses: &[Harness]) -> (FakeHome, Iskillo) {
    let home = FakeHome::machine();
    let repo = FakeRepo::new("someone", "skills").file(
        &format!("skills/{FOLDER}/SKILL.md"),
        &format!("---\nname: {SKILL}\ndescription: Tidies.\n---\n\nTidy.\n"),
    );
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let check = iskillo.check_source(&repo.link()).expect("checks");
    let plan = iskillo
        .plan_install(
            &check.copy,
            &InstallChoices {
                harnesses: Some(
                    harnesses
                        .iter()
                        .map(|&harness| HarnessChoice {
                            harness,
                            sharing: None,
                        })
                        .collect(),
                ),
                turn_on: true,
                ..InstallChoices::default()
            },
        )
        .expect("plans");
    iskillo.install(&check.copy, &plan).expect("installs");
    (home, iskillo)
}

fn states(iskillo: &Iskillo) -> Vec<(Harness, State)> {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.name == SKILL)
        .expect("it's in My setup")
        .harnesses
        .iter()
        .map(|entry| (entry.harness, entry.state))
        .collect()
}

#[test]
fn a_fix_for_an_installed_skill_with_two_names_reaches_it_and_nothing_else() {
    let (_home, iskillo) = installed(&[Harness::ClaudeCode, Harness::OpenCode]);
    assert_eq!(
        states(&iskillo),
        [
            (Harness::ClaudeCode, State::On),
            (Harness::Codex, State::Off),
            (Harness::OpenCode, State::On)
        ]
    );
    let others = |iskillo: &Iskillo| -> Vec<(String, Vec<State>)> {
        iskillo
            .inventory(Scope::Global)
            .all_skills()
            .filter(|item| item.name != SKILL)
            .map(|item| {
                (
                    item.id.clone(),
                    item.harnesses.iter().map(|e| e.state).collect(),
                )
            })
            .collect()
    };
    let before = others(&iskillo);
    let check = iskillo.check_my_setup();
    let finding = check
        .findings
        .iter()
        .find(|f| {
            matches!(&f.kind, SetupFindingKind::Mismatch { skills, .. } if skills.iter().any(|s| s == SKILL))
        })
        .expect("the mismatch is found");
    assert_eq!(finding.fix_blocked, None);

    let plan = iskillo.plan_setup_fix(&finding.id).expect("plans");
    let entry = iskillo.apply(&plan).expect("applies");

    assert!(states(&iskillo).iter().all(|(_, s)| *s == State::Off));
    assert_eq!(others(&iskillo), before);
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(states(&iskillo)[0], (Harness::ClaudeCode, State::On));
}

#[test]
fn a_skill_with_two_names_kept_off_by_the_install_is_off_everywhere_it_shows() {
    let (_home, iskillo) = installed(&[Harness::Codex]);

    for (harness, state) in states(&iskillo) {
        let expected = if harness == Harness::Codex {
            State::On
        } else {
            State::Off
        };
        assert_eq!(state, expected, "{harness}");
    }
}
