//! Bulk Turn on / Turn off (#22): many Skills, in one or more AI tools, in one
//! Plan, so the change has one Activity entry and one Undo. Each Skill goes
//! through the same planner as its own switch, with the files as the Skills
//! before it leave them, so every check a single switch makes still applies;
//! a Skill that can't be switched is listed with its reason, and one already
//! that way isn't counted.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::{BulkTurn, Environment, Harness, Iskillo, Sharing, TurnError, WriteError};
use iskillo_testkit::cpu::cpu_timed;
use iskillo_testkit::{FakeHome, names};
use std::fs;
use std::time::Instant;

const CLAUDE: &str = ".claude/settings.json";
const CODEX: &str = ".codex/config.toml";
const OPENCODE: &str = ".config/opencode/opencode.jsonc";
const ACME_LOCAL: &str = "code/acme-web/.claude/settings.local.json";
const ACME_EXCLUDE: &str = "code/acme-web/.git/info/exclude";
const NOTES_OPENCODE: &str = "code/notes-cli/opencode.jsonc";

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn read(home: &FakeHome, rel: &str) -> String {
    fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("reading {rel}: {e}"))
}

fn turns(skills: &[&str], harness: Harness) -> Vec<(String, Harness)> {
    skills.iter().map(|s| ((*s).to_owned(), harness)).collect()
}

fn state(iskillo: &Iskillo, scope: Scope, skill: &str, harness: Harness) -> State {
    iskillo
        .inventory(scope)
        .all_skills()
        .find(|item| item.name == skill && item.entry(harness).is_some())
        .and_then(|item| item.entry(harness))
        .unwrap_or_else(|| panic!("no {harness} entry for {skill}"))
        .state
}

fn changed(bulk: &BulkTurn) -> Vec<(String, Harness)> {
    bulk.changes
        .iter()
        .map(|c| (c.name.clone(), c.harness))
        .collect()
}

fn acme(home: &FakeHome) -> Scope {
    Scope::Project(home.join(names::ACME_WEB))
}

#[test]
fn many_skills_off_everywhere_in_claude_code_are_one_write_one_entry_and_one_undo() {
    let home = FakeHome::machine();
    let original = read(&home, CLAUDE);
    let iskillo = open(&home);
    let skills = ["csv-wrangler", "flaky-test-hunter", "release-notes"];

    let bulk = iskillo.plan_bulk_turn(&turns(&skills, Harness::ClaudeCode), Scope::Global, false);

    assert_eq!(bulk.changes.len(), 3, "{bulk:?}");
    assert!(bulk.skipped.is_empty(), "{:?}", bulk.skipped);
    assert_eq!(bulk.plan.files.len(), 1, "one file, written once");
    assert_eq!(bulk.plan.steps.len(), 3, "a step per skill");
    assert_eq!(
        bulk.plan.summary,
        "Turn off 3 skills in Claude Code everywhere."
    );
    let entry = iskillo.apply(&bulk.plan).expect("applies");
    assert_eq!(iskillo.activity().expect("reads").len(), 1);
    assert_eq!(
        read(&home, CLAUDE),
        original.replace(
            "    \"chart-maker\": \"off\"\n",
            "    \"chart-maker\": \"off\",\n    \"csv-wrangler\": \"off\",\n    \"flaky-test-hunter\": \"off\",\n    \"release-notes\": \"off\"\n"
        )
    );
    for skill in skills {
        assert_eq!(
            state(&iskillo, Scope::Global, skill, Harness::ClaudeCode),
            State::Off
        );
    }

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(read(&home, CLAUDE), original, "exact bytes back");
}

#[test]
fn a_skill_already_that_way_is_not_counted_and_one_that_cant_be_switched_is_listed_with_why() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let plugin_skill = iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| {
            item.entry(Harness::ClaudeCode).is_some_and(|e| {
                e.placement == iskillo_core::inventory::Placement::ManagedElsewhere
            })
        })
        .map(|item| item.id.clone())
        .expect("a plugin skill in the machine fixture");

    let mut asked = turns(
        &["csv-wrangler", "chart-maker", "no-such-skill"],
        Harness::ClaudeCode,
    );
    asked.push((plugin_skill.clone(), Harness::ClaudeCode));
    // Codex doesn't see Orchestra's folder.
    asked.push(("csv-wrangler".to_owned(), Harness::Codex));
    let bulk = iskillo.plan_bulk_turn(&asked, Scope::Global, false);

    assert_eq!(
        changed(&bulk),
        vec![("csv-wrangler".to_owned(), Harness::ClaudeCode)]
    );
    assert_eq!(
        bulk.unchanged
            .iter()
            .map(|u| u.name.as_str())
            .collect::<Vec<_>>(),
        vec!["chart-maker"]
    );
    let reasons: Vec<(&str, &TurnError)> = bulk
        .skipped
        .iter()
        .map(|s| (s.item.as_str(), &s.reason))
        .collect();
    assert_eq!(reasons.len(), 3, "{reasons:?}");
    assert!(matches!(
        reasons[0],
        ("no-such-skill", TurnError::NotFound(_))
    ));
    assert!(matches!(
        reasons[1],
        (id, TurnError::ManagedElsewhere { .. }) if id == plugin_skill
    ));
    assert!(matches!(
        reasons[2],
        (
            "csv-wrangler",
            TurnError::NotSeenBy {
                harness: Harness::Codex,
                ..
            }
        )
    ));
    assert_eq!(bulk.plan.steps.len(), 1);
}

#[test]
fn skills_in_every_ai_tool_at_once_are_one_entry_whose_undo_puts_every_file_back() {
    let home = FakeHome::machine();
    let before = [CLAUDE, CODEX, OPENCODE].map(|rel| read(&home, rel));
    let iskillo = open(&home);
    let mut asked = turns(&["release-notes", "sql-formatter"], Harness::ClaudeCode);
    asked.extend(turns(&["release-notes", "sql-formatter"], Harness::Codex));
    asked.extend(turns(
        &["release-notes", "sql-formatter"],
        Harness::OpenCode,
    ));

    let bulk = iskillo.plan_bulk_turn(&asked, Scope::Global, false);

    assert_eq!(bulk.changes.len(), 6, "{:?}", bulk.skipped);
    assert_eq!(bulk.plan.files.len(), 3);
    assert_eq!(
        bulk.plan.summary,
        "Turn off 6 skills in Claude Code, Codex and OpenCode everywhere."
    );
    let entry = iskillo.apply(&bulk.plan).expect("applies");
    for harness in [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode] {
        for skill in ["release-notes", "sql-formatter"] {
            assert_eq!(
                state(&iskillo, Scope::Global, skill, harness),
                State::Off,
                "{skill} in {harness}"
            );
        }
    }
    // Nothing else changed state.
    assert_eq!(
        state(&iskillo, Scope::Global, "csv-wrangler", Harness::OpenCode),
        State::On
    );

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(
        [CLAUDE, CODEX, OPENCODE].map(|rel| read(&home, rel)),
        before
    );
}

#[test]
fn turning_many_on_in_codex_and_opencode_follows_their_last_match_rules() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    // Off first, in one change, then back on in another.
    let mut asked = turns(&["release-notes", "sql-formatter"], Harness::Codex);
    asked.extend(turns(&["release-notes", "csv-wrangler"], Harness::OpenCode));
    let off = iskillo.plan_bulk_turn(&asked, Scope::Global, false);
    iskillo.apply(&off.plan).expect("applies");
    asked.extend(turns(&["legacy-deploy"], Harness::Codex));
    asked.extend(turns(&["legacy-deploy"], Harness::OpenCode));

    let on = iskillo.plan_bulk_turn(&asked, Scope::Global, true);

    assert_eq!(on.changes.len(), 6, "{:?}", on.skipped);
    iskillo.apply(&on.plan).expect("applies");
    for (skill, harness) in &asked {
        assert_eq!(
            state(&iskillo, Scope::Global, skill, *harness),
            State::On,
            "{skill} in {harness}"
        );
    }
}

#[test]
fn in_a_project_claude_code_skills_save_just_for_me_with_one_line_keeping_the_file_out_of_git() {
    let home = FakeHome::machine();
    let local = read(&home, ACME_LOCAL);
    let exclude = read(&home, ACME_EXCLUDE);
    let iskillo = open(&home);
    let skills = ["csv-wrangler", "chart-maker", "flaky-test-hunter"];

    let bulk = iskillo.plan_bulk_turn(&turns(&skills, Harness::ClaudeCode), acme(&home), false);

    // chart-maker is already off here: it's off everywhere.
    assert_eq!(bulk.changes.len(), 2, "{bulk:?}");
    assert_eq!(bulk.unchanged.len(), 1);
    assert!(bulk.shared_files().is_empty());
    assert!(
        bulk.plan
            .steps
            .iter()
            .all(|s| s.sharing == Some(Sharing::JustMe))
    );
    assert_eq!(
        bulk.plan.files.len(),
        2,
        "the local file and git's exclude list"
    );
    assert_eq!(
        bulk.plan.summary,
        "Turn off 2 skills in Claude Code in acme-web."
    );
    let entry = iskillo.apply(&bulk.plan).expect("applies");
    let after = read(&home, ACME_EXCLUDE);
    assert_eq!(
        after
            .lines()
            .filter(|l| l.contains("settings.local.json"))
            .count(),
        1,
        "one line, not one per skill: {after}"
    );
    for skill in ["csv-wrangler", "flaky-test-hunter"] {
        assert_eq!(
            state(&iskillo, acme(&home), skill, Harness::ClaudeCode),
            State::Off
        );
        assert_eq!(
            state(&iskillo, Scope::Global, skill, Harness::ClaudeCode),
            State::On,
            "everywhere untouched"
        );
    }

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(read(&home, ACME_LOCAL), local);
    assert_eq!(read(&home, ACME_EXCLUDE), exclude);
}

#[test]
fn in_a_project_codex_skills_it_can_only_switch_everywhere_are_listed_as_skipped() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let bulk = iskillo.plan_bulk_turn(
        &turns(
            &["release-notes", names::ACME_WEB_AGENTS_SKILL],
            Harness::Codex,
        ),
        acme(&home),
        false,
    );

    assert_eq!(
        changed(&bulk),
        vec![(names::ACME_WEB_AGENTS_SKILL.to_owned(), Harness::Codex)]
    );
    assert!(matches!(
        &bulk.skipped[..],
        [skip] if skip.name == "release-notes"
            && matches!(skip.reason, TurnError::NotForOneProject { .. })
    ));
}

#[test]
fn in_a_project_opencode_saves_shared_via_git_and_says_which_file() {
    let home = FakeHome::machine();
    let before = read(&home, NOTES_OPENCODE);
    let iskillo = open(&home);
    let scope = Scope::Project(home.join(names::NOTES_CLI));
    let asked = ["release-notes", "sql-formatter"];

    // Not chosen: each is skipped with its own switch's refusal, naming the
    // shared file (#57, ADR 0006), and nothing is planned.
    let unasked = iskillo.plan_bulk_turn(&turns(&asked, Harness::OpenCode), scope.clone(), false);
    assert!(unasked.plan.files.is_empty(), "{:?}", unasked.plan.files);
    assert!(unasked.changes.is_empty());
    assert_eq!(unasked.skipped.len(), 2);
    assert!(unasked.skipped.iter().all(|s| matches!(
        &s.reason,
        TurnError::SharedNotChosen { harness: Harness::OpenCode, file } if file.ends_with("opencode.jsonc")
    )));

    // Chosen as Shared via git.
    let chosen: Vec<(String, Harness, Option<Sharing>)> = asked
        .iter()
        .map(|s| {
            (
                s.to_string(),
                Harness::OpenCode,
                Some(Sharing::SharedViaGit),
            )
        })
        .collect();
    let bulk = iskillo.plan_bulk_turn_as(&chosen, scope.clone(), false);

    assert_eq!(bulk.changes.len(), 2, "{:?}", bulk.skipped);
    assert_eq!(
        bulk.shared_files()
            .iter()
            .map(|f| f.path.clone())
            .collect::<Vec<_>>(),
        vec![home.join(NOTES_OPENCODE)]
    );
    let entry = iskillo.apply(&bulk.plan).expect("applies");
    for skill in ["release-notes", "sql-formatter"] {
        assert_eq!(
            state(&iskillo, scope.clone(), skill, Harness::OpenCode),
            State::Off
        );
    }
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&home, NOTES_OPENCODE), before);
}

#[test]
fn a_claude_code_value_iskillo_never_writes_is_listed_not_overwritten() {
    let home = FakeHome::empty();
    for folder in ["awq", "plain"] {
        home.write(
            &format!(".claude/skills/{folder}/SKILL.md"),
            &format!("---\nname: {folder}\ndescription: {folder}.\n---\n"),
        );
    }
    home.write(
        CLAUDE,
        "{\n  \"skillOverrides\": {\n    \"awq\": \"name-only\"\n  }\n}\n",
    );
    let before = read(&home, CLAUDE);
    let iskillo = open(&home);

    let bulk = iskillo.plan_bulk_turn(
        &turns(&["awq", "plain"], Harness::ClaudeCode),
        Scope::Global,
        false,
    );

    assert_eq!(
        changed(&bulk),
        vec![("plain".to_owned(), Harness::ClaudeCode)]
    );
    assert!(matches!(
        &bulk.skipped[..],
        [skip] if matches!(skip.reason, TurnError::SetInClaudeCode { .. })
    ));
    iskillo.apply(&bulk.plan).expect("applies");
    assert!(
        read(&home, CLAUDE).contains("\"awq\": \"name-only\""),
        "left as it was: {before}"
    );
}

#[test]
fn a_file_changed_after_planning_refuses_the_whole_change() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let bulk = iskillo.plan_bulk_turn(
        &turns(&["csv-wrangler", "release-notes"], Harness::ClaudeCode),
        Scope::Global,
        false,
    );
    let edited = read(&home, CLAUDE).replace("\"opus\"", "\"sonnet\"");
    home.write(CLAUDE, &edited);

    let refused = iskillo.apply(&bulk.plan);

    assert!(matches!(
        refused,
        Err(WriteError::ChangedSincePlanned { .. })
    ));
    assert_eq!(read(&home, CLAUDE), edited, "nothing written");
    assert!(iskillo.activity().expect("reads").is_empty());
}

#[test]
fn nothing_to_change_is_a_plan_with_no_files() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let bulk = iskillo.plan_bulk_turn(
        &turns(&["chart-maker", "legacy-deploy"], Harness::ClaudeCode),
        Scope::Global,
        false,
    );

    assert!(bulk.changes.is_empty());
    assert_eq!(bulk.unchanged.len(), 2);
    assert!(bulk.plan.files.is_empty());
    assert!(bulk.plan.steps.is_empty());
}

#[test]
fn a_group_of_95_skills_turns_off_in_one_write() {
    let home = FakeHome::machine();
    let names: Vec<String> = (0..95).map(|n| format!("bulk-skill-{n:02}")).collect();
    for name in &names {
        home.write(
            &format!(".claude/skills/{name}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: {name}.\n---\n"),
        );
    }
    let original = read(&home, CLAUDE);
    let iskillo = open(&home);
    let asked: Vec<(String, Harness)> = names
        .iter()
        .map(|n| (n.clone(), Harness::ClaudeCode))
        .collect();

    let started = Instant::now();
    let bulk = iskillo.plan_bulk_turn(&asked, Scope::Global, false);
    let took = started.elapsed();

    assert_eq!(bulk.changes.len(), 95, "{:?}", bulk.skipped);
    assert_eq!(bulk.plan.files.len(), 1);
    eprintln!("planning 95 skills took {took:?}");
    let entry = iskillo.apply(&bulk.plan).expect("applies");
    let inventory = iskillo.inventory(Scope::Global);
    for name in &names {
        let item = inventory.all_skills().find(|i| &i.name == name).unwrap();
        assert_eq!(item.entry(Harness::ClaudeCode).unwrap().state, State::Off);
    }
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(read(&home, CLAUDE), original);
}

/// Three Skills OpenCode knows by one id, `dup`: in its own folder, the
/// Library and Claude Code's folder, all on.
fn three_dups() -> FakeHome {
    let home = FakeHome::empty();
    for (folder, name) in [
        (".claude/skills/dup", "dup-claude"),
        (".config/opencode/skills/dup", "dup-opencode"),
        (".agents/skills/dup", "dup-library"),
    ] {
        home.write(
            &format!("{folder}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: {name}.\n---\n"),
        );
    }
    home.write(OPENCODE, "{}\n");
    home
}

#[test]
fn skills_asked_for_are_counted_from_how_they_started_even_when_an_earlier_one_switches_them() {
    let home = three_dups();
    let iskillo = open(&home);

    let bulk = iskillo.plan_bulk_turn(
        &turns(
            &["dup-claude", "dup-opencode", "dup-library"],
            Harness::OpenCode,
        ),
        Scope::Global,
        false,
    );

    assert_eq!(bulk.changes.len(), 3, "{bulk:?}");
    assert!(bulk.unchanged.is_empty(), "{:?}", bulk.unchanged);
    assert!(bulk.also.is_empty(), "{:?}", bulk.also);
    iskillo.apply(&bulk.plan).expect("applies");
    for skill in ["dup-claude", "dup-opencode", "dup-library"] {
        assert_eq!(
            state(&iskillo, Scope::Global, skill, Harness::OpenCode),
            State::Off
        );
    }
}

#[test]
fn skills_not_asked_for_that_the_change_also_switches_are_named() {
    let home = three_dups();
    let iskillo = open(&home);

    let bulk = iskillo.plan_bulk_turn(
        &turns(&["dup-claude"], Harness::OpenCode),
        Scope::Global,
        false,
    );

    assert_eq!(
        changed(&bulk),
        vec![("dup-claude".to_owned(), Harness::OpenCode)]
    );
    let mut also: Vec<(Harness, Vec<String>, bool, Option<String>)> = bulk
        .also
        .iter()
        .map(|a| (a.harness, a.skills.clone(), a.on, a.project.clone()))
        .collect();
    for (_, skills, _, _) in &mut also {
        skills.sort();
    }
    assert_eq!(
        also,
        vec![(
            Harness::OpenCode,
            vec!["dup-library".to_owned(), "dup-opencode".to_owned()],
            false,
            None
        )]
    );
}

#[test]
fn two_skills_claude_code_knows_by_one_name_change_together_when_both_are_asked_for() {
    let home = FakeHome::empty();
    home.write(
        ".claude/skills/dup/SKILL.md",
        "---\nname: dup-everywhere\n---\n",
    );
    home.write(
        "code/app/.claude/skills/dup/SKILL.md",
        "---\nname: dup-here\n---\n",
    );
    home.write_template(
        ".claude.json",
        "{ \"projects\": { \"{{path:code/app}}\": {} } }\n",
    );
    let iskillo = open(&home);
    let scope = Scope::Project(home.join("code/app"));

    let bulk = iskillo.plan_bulk_turn(
        &turns(&["dup-everywhere", "dup-here"], Harness::ClaudeCode),
        scope.clone(),
        false,
    );

    assert!(bulk.skipped.is_empty(), "{:?}", bulk.skipped);
    assert_eq!(bulk.changes.len(), 2, "{bulk:?}");
    iskillo.apply(&bulk.plan).expect("applies");
    for skill in ["dup-everywhere", "dup-here"] {
        assert_eq!(
            state(&iskillo, scope.clone(), skill, Harness::ClaudeCode),
            State::Off
        );
    }
}

/// `skills` Skills in Claude Code's folder, and ten Projects Claude Code
/// knows, each with a Skill of its own; the last one's folder has the name of
/// the first Skill everywhere, so Claude Code knows both by it.
fn many_with_projects(skills: usize) -> FakeHome {
    let home = FakeHome::empty();
    for n in 0..skills {
        home.write(
            &format!(".claude/skills/skill-{n:03}/SKILL.md"),
            &format!("---\nname: skill-{n:03}\ndescription: Skill {n}.\n---\n"),
        );
    }
    let mut projects = Vec::new();
    for p in 0..10 {
        let folder = if p == 9 {
            "skill-000".to_owned()
        } else {
            format!("own-{p}")
        };
        home.write(
            &format!("code/p{p}/.claude/skills/{folder}/SKILL.md"),
            &format!("---\nname: project-{p}\n---\n"),
        );
        projects.push(format!("\"{{{{path:code/p{p}}}}}\": {{}}"));
    }
    home.write_template(
        ".claude.json",
        &format!("{{ \"projects\": {{ {} }} }}\n", projects.join(", ")),
    );
    home
}

/// Fails when planning eight times as many Skills takes far more than eight
/// times as long; a plan that reads the setup again for each Skill takes
/// about 64 times as long. Timed in this thread's CPU time, not on the wall:
/// on a busy machine the wait for a CPU or the disk grows faster than the
/// work and failed it with nothing wrong in the plan (#76). Quickest of a few
/// runs per size, so a moment the CPU runs slower doesn't fail it.
#[test]
fn planning_takes_time_in_proportion_to_the_skills_even_with_a_name_two_share() {
    let time = |skills: usize| {
        let home = many_with_projects(skills);
        let iskillo = open(&home);
        let asked: Vec<(String, Harness)> = (0..skills)
            .map(|n| (format!("skill-{n:03}"), Harness::ClaudeCode))
            .collect();
        (0..3)
            .map(|_| {
                let (bulk, took) =
                    cpu_timed(|| iskillo.plan_bulk_turn(&asked, Scope::Global, false));
                assert_eq!(bulk.changes.len(), skills - 1, "{:?}", bulk.skipped);
                assert!(
                    matches!(&bulk.skipped[..], [skip] if skip.name == "skill-000"),
                    "{:?}",
                    bulk.skipped
                );
                took
            })
            .min()
            .expect("timed")
    };
    let once = time(20);
    let eight = time(160);
    eprintln!("20 skills: {once:?}; 160 skills: {eight:?}");
    assert!(
        eight < once * 24,
        "not in proportion: {once:?}, then {eight:?} for eight times as many"
    );
}

#[test]
fn a_skill_whose_switch_would_also_switch_one_not_asked_for_is_listed_and_the_rest_still_change() {
    // Everywhere's `dup` and a Project's own `dup`: Claude Code knows both by
    // the folder name, so turning one off everywhere reaches the other there.
    let home = FakeHome::empty();
    for folder in ["dup", "plain"] {
        home.write(
            &format!(".claude/skills/{folder}/SKILL.md"),
            &format!("---\nname: {folder}-everywhere\n---\n"),
        );
    }
    home.write(
        "code/app/.claude/skills/dup/SKILL.md",
        "---\nname: dup-here\n---\n",
    );
    home.write_template(
        ".claude.json",
        "{ \"projects\": { \"{{path:code/app}}\": {} } }\n",
    );
    let iskillo = open(&home);

    let bulk = iskillo.plan_bulk_turn(
        &turns(&["dup-everywhere", "plain-everywhere"], Harness::ClaudeCode),
        Scope::Global,
        false,
    );

    assert_eq!(
        changed(&bulk),
        vec![("plain-everywhere".to_owned(), Harness::ClaudeCode)]
    );
    assert!(matches!(
        &bulk.skipped[..],
        [skip] if skip.name == "dup-everywhere"
            && matches!(&skip.reason, TurnError::SameNameAsOthers { others, .. } if others == &["dup-here".to_owned()])
    ));
    iskillo.apply(&bulk.plan).expect("applies");
    assert_eq!(
        state(
            &iskillo,
            Scope::Global,
            "dup-everywhere",
            Harness::ClaudeCode
        ),
        State::On
    );
}
