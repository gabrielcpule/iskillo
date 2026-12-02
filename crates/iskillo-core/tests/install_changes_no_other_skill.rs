//! An install never changes the state of a Skill it doesn't install: where a
//! switch it would write reaches another Skill (AI tools key switches by
//! names two Skills can share), planning refuses, naming that Skill and the
//! AI tool, and nothing is written. When nothing else would change, it
//! installs.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    Environment, Harness, HarnessChoice, InstallChoices, InstallConflict, InstallError,
    InstallPlan, Iskillo, SafetyCheck, Sharing,
};
use iskillo_testkit::github::FakeRepo;
use iskillo_testkit::{FakeHome, is_link, names};
use std::fs;
use std::path::{Path, PathBuf};

const CLAUDE: Harness = Harness::ClaudeCode;
const CODEX: Harness = Harness::Codex;
const OPENCODE: Harness = Harness::OpenCode;

const CLAUDE_SETTINGS: &str = ".claude/settings.json";

/// The Skill installed: "Tidy Up", which comes in the folder `tidy-up`.
const NAME: &str = "Tidy Up";
const FOLDER: &str = "tidy-up";

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: A skill.\n---\n\nDo it.\n")
}

/// A place, a Skill's id, and its state in each AI tool that sees it.
type States = (String, String, Vec<(Harness, State)>);

/// The machine, the core over it, and a Safety Check of a repo with the
/// Skill `name` in `folder`.
struct Setup {
    home: FakeHome,
    iskillo: Iskillo,
    check: SafetyCheck,
}

fn setup_for(name: &str, folder: &str) -> Setup {
    let home = FakeHome::machine();
    let repo = FakeRepo::new("someone", "skills")
        .file(&format!("skills/{folder}/SKILL.md"), &skill_md(name));
    let iskillo = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new().answer_all(repo.answers())),
        ..Environment::stand_in(home.path())
    })
    .expect("opens");
    let check = iskillo.check_source(&repo.link()).expect("checks");
    Setup {
        home,
        iskillo,
        check,
    }
}

fn setup() -> Setup {
    setup_for(NAME, FOLDER)
}

impl Setup {
    /// Adds a Skill of the user's own, named `name`, at `at`.
    fn other(&self, at: &str, name: &str) {
        self.home.write(&format!("{at}/SKILL.md"), &skill_md(name));
    }

    fn edit(&self, rel: &str, from: &str, to: &str) {
        let text = fs::read_to_string(self.home.join(rel)).unwrap();
        assert!(text.contains(from), "{rel} has {from:?}: {text}");
        self.home.write(rel, &text.replacen(from, to, 1));
    }

    /// Turns the Skills keyed `key` off in Claude Code everywhere.
    fn claude_off(&self, key: &str) {
        self.edit(
            CLAUDE_SETTINGS,
            "\"skillOverrides\": {",
            &format!("\"skillOverrides\": {{\n    \"{key}\": \"off\","),
        );
    }

    /// Denies the Skill id `id` in OpenCode everywhere.
    fn opencode_deny(&self, id: &str) {
        self.edit(
            ".config/opencode/opencode.jsonc",
            "\"permissions\": [",
            &format!(
                "\"permissions\": [\n    {{ \"action\": \"skill\", \"resource\": \"{id}\", \"effect\": \"deny\" }},"
            ),
        );
    }

    fn plan(&self, choices: &InstallChoices) -> Result<InstallPlan, InstallError> {
        self.iskillo.plan_install(&self.check.copy, choices)
    }

    /// The conflicts the install is refused for; nothing was written.
    fn refused(&self, choices: &InstallChoices) -> Vec<InstallConflict> {
        let before = self.snapshot();
        let refused = self.plan(choices).expect_err("refused");
        assert_eq!(self.snapshot(), before, "nothing is written");
        match refused {
            InstallError::WouldChangeOthers {
                skill,
                conflicts,
                targets,
            } => {
                assert_eq!(skill, self.check.report.inventory.skills[0].name);
                assert!(!targets.is_empty(), "the AI tools, so one can be left out");
                conflicts
            }
            other => panic!("{other:?}"),
        }
    }

    /// Installs, and checks no other Skill changed anywhere.
    fn installs(&self, choices: &InstallChoices) {
        let before = self.states();
        let plan = self.plan(choices).expect("plans");
        let entry = self
            .iskillo
            .install(&self.check.copy, &plan)
            .expect("installs");
        let name = &plan.skill;
        let after: Vec<_> = self
            .states()
            .into_iter()
            .filter(|(_, id, _)| *id != plan.item_id)
            .collect();
        assert_eq!(after, before, "only {name} is new");
        self.iskillo.undo(entry.id).expect("undoes");
        assert_eq!(self.states(), before);
    }

    /// Every Skill's state in every AI tool, Everywhere and in each Project.
    fn states(&self) -> Vec<States> {
        let mut scopes = vec![Scope::Global];
        scopes.extend(
            self.iskillo
                .projects()
                .projects
                .into_iter()
                .map(|p| Scope::Project(p.folder.path)),
        );
        scopes
            .into_iter()
            .flat_map(|scope| {
                let place = format!("{scope:?}");
                self.iskillo
                    .inventory(scope)
                    .all_skills()
                    .map(|item| {
                        let states = item.harnesses.iter().map(|e| (e.harness, e.state));
                        (place.clone(), item.id.clone(), states.collect())
                    })
                    .collect::<Vec<_>>()
            })
            .collect()
    }

    fn snapshot(&self) -> Vec<(PathBuf, String)> {
        fn walk(at: &Path, skip: &Path, out: &mut Vec<(PathBuf, String)>) {
            let mut paths: Vec<PathBuf> = fs::read_dir(at)
                .unwrap()
                .map(|e| e.unwrap().path())
                .collect();
            paths.sort();
            for path in paths {
                if path == skip {
                    continue;
                }
                if is_link(&path) {
                    out.push((path, "link".to_owned()));
                } else if path.is_dir() {
                    walk(&path, skip, out);
                } else {
                    let bytes = fs::read(&path).unwrap();
                    out.push((path, String::from_utf8_lossy(&bytes).into_owned()));
                }
            }
        }
        let mut out = Vec::new();
        walk(self.home.path(), self.iskillo.data_dir(), &mut out);
        out
    }

    fn acme(&self) -> PathBuf {
        self.home.join(names::ACME_WEB)
    }

    /// notes-cli's own Skill [`OURS`], in a folder named like the installed
    /// one's: Claude Code (and OpenCode) know both by that name there.
    fn ours(&self) {
        self.other(
            &format!("{}/.claude/skills/{FOLDER}", names::NOTES_CLI),
            OURS,
        );
    }
}

/// The name of a Project's own Skill in the way (see [`Setup::ours`]).
const OURS: &str = "Ours";

fn off() -> InstallChoices {
    InstallChoices::default()
}

fn on() -> InstallChoices {
    InstallChoices {
        turn_on: true,
        ..InstallChoices::default()
    }
}

fn picking(harnesses: &[Harness], choices: InstallChoices) -> InstallChoices {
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
        ..choices
    }
}

fn conflict(harness: Harness, skill: &str, on: bool, project: Option<&str>) -> InstallConflict {
    InstallConflict {
        harness,
        skills: vec![skill.to_owned()],
        on,
        project: project.map(str::to_owned),
    }
}

// --- Claude Code: keys are folder names (#55) -----------------------------------

#[test]
fn skills_that_share_only_a_skill_md_name_with_it_arent_in_the_way() {
    // Claude Code honours folder names alone, so none of these share a key.
    for (at, name) in [
        (".claude/skills/other".to_owned(), FOLDER),
        (format!(".claude/skills/{NAME}"), "Something Else"),
        (".claude/skills/other".to_owned(), NAME),
    ] {
        let s = setup();
        s.other(&at, name);
        s.claude_off(name);

        s.installs(&off());
        s.installs(&on());
    }
}

#[test]
fn turning_on_a_skill_that_shares_a_switched_off_key_is_refused() {
    let s = setup();
    s.ours();
    s.claude_off(FOLDER);

    assert_eq!(
        s.refused(&on()),
        [conflict(CLAUDE, OURS, true, Some("notes-cli"))]
    );
}

#[test]
fn it_isnt_refused_when_the_other_skill_is_in_that_state_already() {
    let s = setup();
    s.ours();
    s.installs(&on());

    // Off in both AI tools that see it, as the install would leave it.
    s.claude_off(FOLDER);
    s.opencode_deny(FOLDER);
    s.installs(&off());
}

#[test]
fn leaving_out_the_ai_tool_in_the_way_installs() {
    let s = setup();
    s.ours();
    s.claude_off(FOLDER);

    s.installs(&picking(&[CODEX, OPENCODE], on()));
}

// --- OpenCode: ids are folder names -----------------------------------------

#[test]
fn an_opencode_skill_in_a_folder_of_the_same_name_refuses_it() {
    let s = setup();
    s.other(&format!(".config/opencode/skills/{FOLDER}"), "Mine");

    let both = [conflict(OPENCODE, "Mine", false, None)];
    assert_eq!(s.refused(&off()), both);
    // Left out, it's turned off there, which reaches the other one as well.
    assert_eq!(s.refused(&picking(&[CLAUDE, CODEX], on())), both);
    s.installs(&on());

    s.opencode_deny(FOLDER);
    assert_eq!(s.refused(&on()), [conflict(OPENCODE, "Mine", true, None)]);
    s.installs(&off());
}

#[test]
fn an_opencode_skill_deeper_in_its_folder_counts_too() {
    let s = setup();
    s.other(&format!(".config/opencode/skills/group/{FOLDER}"), "Mine");

    assert_eq!(s.refused(&off()), [conflict(OPENCODE, FOLDER, false, None)]);
    s.installs(&on());
}

// --- Codex: rules by path, and by name ---------------------------------------

#[test]
fn codexs_path_rules_reach_only_the_installed_skill() {
    for (other, enabled) in [(true, false), (false, true), (false, false)] {
        let s = setup();
        s.other(".codex/skills/other", NAME);
        let config = fs::read_to_string(s.home.join(".codex/config.toml")).unwrap();
        if !other {
            s.home.write(
                ".codex/config.toml",
                &format!("{config}\n[[skills.config]]\nname = \"{NAME}\"\nenabled = {enabled}\n"),
            );
        }

        s.installs(&picking(&[CODEX], on()));
        s.installs(&picking(&[CODEX], off()));
    }
}

// --- In a Project --------------------------------------------------------------

#[test]
fn a_project_key_alone_can_be_the_one_in_the_way() {
    let s = setup();
    s.other(
        &format!("{}/.claude/skills/{FOLDER}", names::ACME_WEB),
        OURS,
    );
    s.claude_off(FOLDER);
    s.opencode_deny(FOLDER);
    let here = |choices| InstallChoices {
        project: Some(s.acme()),
        ..choices
    };

    // Everywhere it's off already; in the Project it would be turned on.
    for sharing in [Sharing::JustMe, Sharing::SharedViaGit] {
        let mut choices = here(picking(&[CLAUDE], on()));
        choices.harnesses.as_mut().unwrap()[0].sharing = Some(sharing);
        let conflicts = s.refused(&choices);
        assert!(
            conflicts.contains(&conflict(CLAUDE, OURS, true, Some("acme-web"))),
            "{conflicts:?}"
        );
        assert!(
            conflicts.iter().all(|c| c.harness == CLAUDE && c.on),
            "{conflicts:?}"
        );
    }
    s.installs(&here(picking(&[CLAUDE], off())));
}

#[test]
fn opencodes_project_rule_can_be_the_one_in_the_way() {
    let s = setup();
    s.other(&format!(".config/opencode/skills/{FOLDER}"), "Mine");
    s.opencode_deny(FOLDER);
    let here = |choices| InstallChoices {
        project: Some(s.acme()),
        ..choices
    };

    assert_eq!(
        s.refused(&here(picking(&[OPENCODE], on()))),
        [conflict(OPENCODE, "Mine", true, Some("acme-web"))]
    );
    s.installs(&here(picking(&[OPENCODE], off())));
}

#[test]
fn a_projects_own_skill_is_never_changed_by_an_install_everywhere() {
    for (at, harnesses) in [
        (".claude/skills/tidy-up", &[CLAUDE, OPENCODE][..]),
        (".opencode/skills/tidy-up", &[OPENCODE][..]),
    ] {
        let s = setup();
        s.other(&format!("{}/{at}", names::NOTES_CLI), OURS);

        let expected: Vec<InstallConflict> = harnesses
            .iter()
            .map(|&harness| conflict(harness, OURS, false, Some("notes-cli")))
            .collect();
        assert_eq!(s.refused(&off()), expected, "{at}");
        s.installs(&on());
    }
}

#[test]
fn a_skill_named_like_a_plugins_skill_is_never_in_its_way() {
    // `skillOverrides` doesn't reach a Plugin's Skills (#55).
    for plugins_skill in ["commit-helper:write-commit", "release-bot:cut-release"] {
        let s = setup_for(plugins_skill, FOLDER);

        s.installs(&off());
        s.installs(&on());
    }
}

// --- Wording, races and Undo --------------------------------------------------

#[test]
fn the_refusal_names_the_skill_in_the_way_and_the_ai_tool() {
    let s = setup();
    s.ours();
    s.claude_off(FOLDER);

    let refused = s.plan(&on()).expect_err("refused");

    assert_eq!(
        refused.to_string(),
        "installing Tidy Up would also turn on Ours in Claude Code in notes-cli, which knows them \
         by the same name, so nothing was installed. Pick different AI tools, or rename one of the \
         skills first"
    );
}

#[test]
fn a_skill_that_gets_in_the_way_after_planning_refuses_the_install_and_writes_nothing() {
    let s = setup();
    let plan = s.plan(&off()).expect("plans");
    s.ours();
    let before = s.snapshot();

    let refused = s.iskillo.install(&s.check.copy, &plan);

    assert!(
        matches!(refused, Err(InstallError::WouldChangeOthers { .. })),
        "{refused:?}"
    );
    assert_eq!(s.snapshot(), before);
    assert!(s.iskillo.activity().unwrap().is_empty());
}

#[test]
fn undo_of_earlier_changes_still_works_after_a_refusal() {
    let s = setup();
    let before = s.snapshot();
    let earlier = s
        .iskillo
        .plan_turn("meeting-notes", CLAUDE, Scope::Global, false)
        .expect("plans");
    let earlier = s.iskillo.apply(&earlier).expect("applies");
    s.ours();
    s.refused(&off());
    fs::remove_dir_all(
        s.home
            .join(&format!("{}/.claude/skills/{FOLDER}", names::NOTES_CLI)),
    )
    .unwrap();

    s.iskillo.undo(earlier.id).expect("undoes");

    assert_eq!(s.snapshot(), before);
}
