//! Fix duplicates (#36): on Check my setup's Seen twice Finding for OpenCode,
//! one undoable change that removes the extra links in OpenCode's own folder
//! to Library Skills of the same name, and links in the Skills OpenCode only
//! finds in Claude Code's folder. Stopping OpenCode reading Claude Code's
//! folder is the user's own step (OpenCode's service settings, which iskillo
//! only reads); once it's done, each Skill shows up once.

use iskillo_core::inventory::{Scope, State};
use iskillo_core::{Environment, Harness, Iskillo, SetupFinding, SetupFindingKind, SetupFixError};
use iskillo_testkit::{FakeHome, LinkTarget};
use std::fs;
use std::path::{Path, PathBuf};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn skill_md(name: &str) -> String {
    format!("---\nname: {name}\ndescription: {name}.\n---\n")
}

/// OpenCode is on the machine (its settings folder is there).
fn with_opencode() -> FakeHome {
    let home = FakeHome::empty();
    home.write(".config/opencode/opencode.jsonc", "{}\n");
    home
}

fn library_skill(home: &FakeHome, name: &str) {
    home.write(&format!(".agents/skills/{name}/SKILL.md"), &skill_md(name));
}

fn seen_twice(iskillo: &Iskillo) -> usize {
    iskillo
        .inventory(Scope::Global)
        .seen_twice(Harness::OpenCode)
}

fn finding(iskillo: &Iskillo) -> Option<SetupFinding> {
    iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| matches!(f.kind, SetupFindingKind::SeenTwice { .. }))
}

fn opencode_seen_at(iskillo: &Iskillo, name: &str) -> Vec<String> {
    iskillo
        .inventory(Scope::Global)
        .all_skills()
        .find(|item| item.name == name)
        .and_then(|item| item.entry(Harness::OpenCode))
        .map(|entry| {
            entry
                .seen_at
                .iter()
                .map(|p| p.shown.replace('\\', "/"))
                .collect()
        })
        .unwrap_or_default()
}

fn is_link(path: &Path) -> bool {
    iskillo_testkit::is_link(path)
}

fn exists(path: impl AsRef<Path>) -> bool {
    fs::symlink_metadata(path).is_ok()
}

fn written(path: &Path) -> PathBuf {
    fs::read_link(path).unwrap_or_else(|e| panic!("{path:?} isn't a link: {e}"))
}

#[test]
fn extra_links_to_library_skills_of_the_same_name_go_in_one_change_and_undo_puts_them_back_exactly()
{
    let home = with_opencode();
    for name in ["alpha", "beta"] {
        library_skill(&home, name);
    }
    // alpha: OpenCode's folder, the Library and Claude Code's folder (the 126
    // on the owner's machine); beta: OpenCode's folder and the Library.
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::Relative("../../../.agents/skills/alpha"),
    );
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::Relative("../../.agents/skills/alpha"),
    );
    home.link_dir(
        ".config/opencode/skills/beta",
        LinkTarget::InHome(".agents/skills/beta"),
    );
    let iskillo = open(&home);
    let alpha = home.join(".config/opencode/skills/alpha");
    let beta = home.join(".config/opencode/skills/beta");
    let alpha_before = written(&alpha);
    let beta_before = written(&beta);
    assert_eq!(seen_twice(&iskillo), 2);

    let found = finding(&iskillo).expect("the seen twice finding");
    let SetupFindingKind::SeenTwice {
        extra_links,
        linked_in,
        reads_claude_folder,
        ..
    } = &found.kind
    else {
        unreachable!()
    };
    assert_eq!(extra_links, &["alpha", "beta"]);
    assert!(linked_in.is_empty());
    assert!(reads_claude_folder);
    let fix = found.fix.as_ref().expect("a fix");
    assert_eq!(fix.label, "Fix duplicates");
    assert!(
        fix.outcome.ends_with("Nothing gets turned off."),
        "{}",
        fix.outcome
    );

    let plan = iskillo.plan_setup_fix(&found.id).expect("plans");
    assert!(plan.files.is_empty(), "no settings file is written");
    let entry = iskillo.apply(&plan).expect("applies");

    assert!(!exists(&alpha), "alpha's extra link is gone");
    assert!(!exists(&beta), "beta's extra link is gone");
    for name in ["alpha", "beta"] {
        assert!(
            home.join(&format!(".agents/skills/{name}/SKILL.md"))
                .is_file()
        );
    }
    assert!(
        is_link(&home.join(".claude/skills/alpha")),
        "Claude Code's link stays"
    );
    assert_eq!(
        opencode_seen_at(&iskillo, "alpha"),
        ["~/.agents/skills/alpha", "~/.claude/skills/alpha"]
    );
    assert_eq!(
        opencode_seen_at(&iskillo, "beta"),
        ["~/.agents/skills/beta"]
    );
    assert_eq!(
        seen_twice(&iskillo),
        1,
        "alpha waits for the user's own step"
    );
    let after = finding(&iskillo).expect("alpha is still seen twice");
    assert!(after.fix.is_none(), "nothing more iskillo can do");
    assert!(
        after
            .explanation
            .contains("opencode service set env OPENCODE_DISABLE_CLAUDE_CODE_SKILLS 1")
    );

    iskillo.undo(entry.id).expect("undoes");

    assert_eq!(written(&alpha), alpha_before, "the same relative link");
    assert_eq!(written(&beta), beta_before, "the same absolute link");
    assert_eq!(seen_twice(&iskillo), 2);
}

#[test]
fn a_link_under_another_name_is_left_alone_and_named_in_the_finding() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".config/opencode/skills/alias",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    let iskillo = open(&home);

    let found = finding(&iskillo).expect("seen twice");
    let SetupFindingKind::SeenTwice {
        extra_links,
        other_names,
        ..
    } = &found.kind
    else {
        unreachable!()
    };
    assert!(extra_links.is_empty());
    assert_eq!(other_names, &["alpha"]);
    assert!(found.fix.is_none());
    assert_eq!(iskillo.plan_setup_fix(&found.id), Err(SetupFixError::Gone));
    assert!(is_link(&home.join(".config/opencode/skills/alias")));
}

#[cfg(unix)]
#[test]
fn when_opencodes_folder_is_a_link_to_the_library_nothing_in_it_is_removed() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.write("elsewhere/beta/SKILL.md", &skill_md("beta"));
    // A Library entry that is itself a link.
    home.link_dir(".agents/skills/beta", LinkTarget::InHome("elsewhere/beta"));
    for name in ["alpha", "beta"] {
        home.link_dir(
            &format!(".claude/skills/{name}"),
            LinkTarget::InHome(&format!(".agents/skills/{name}")),
        );
    }
    // Dotfiles: OpenCode's whole Skills folder is the Library.
    home.link_dir(
        ".config/opencode/skills",
        LinkTarget::InHome(".agents/skills"),
    );
    let iskillo = open(&home);

    let found = finding(&iskillo).expect("seen twice through Claude Code's folder");
    if let Some(fix) = &found.fix {
        panic!("{fix:?}");
    }
    assert!(is_link(&home.join(".agents/skills/beta")));
    assert!(home.join(".agents/skills/alpha/SKILL.md").is_file());
}

#[cfg(unix)]
#[test]
fn an_extra_link_in_opencodes_folder_kept_in_dotfiles_is_removed_there() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        "dotfiles/opencode-skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.link_dir(
        ".config/opencode/skills",
        LinkTarget::InHome("dotfiles/opencode-skills"),
    );
    let iskillo = open(&home);
    let link = home.join("dotfiles/opencode-skills/alpha");
    let before = written(&link);

    let found = finding(&iskillo).expect("seen twice");
    let entry = iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans"))
        .expect("applies");

    assert!(!exists(&link));
    assert!(
        is_link(&home.join(".config/opencode/skills")),
        "the folder link stays"
    );
    iskillo.undo(entry.id).expect("undoes");
    assert_eq!(written(&link), before);
}

#[test]
fn skills_opencode_only_finds_in_claude_codes_folder_are_linked_in_under_the_same_name() {
    let home = with_opencode();
    // A duplicate, so there's a Finding.
    library_skill(&home, "alpha");
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    // Only in Claude Code's folder, one of them off in OpenCode.
    home.write(".claude/skills/solo/SKILL.md", &skill_md("solo"));
    home.write(".claude/skills/hidden/SKILL.md", &skill_md("hidden"));
    home.write(
        ".config/opencode/opencode.jsonc",
        r#"{ "permissions": [{ "action": "skill", "resource": "hidden", "effect": "deny" }] }"#,
    );
    // Another Skill already has this name in the Library, which OpenCode
    // prefers: this copy is never loaded, and nothing is linked for it.
    library_skill(&home, "shadow");
    home.write("elsewhere/shadow/SKILL.md", &skill_md("shadow-claude"));
    home.link_dir(
        ".claude/skills/shadow",
        LinkTarget::InHome("elsewhere/shadow"),
    );
    let iskillo = open(&home);
    let before = iskillo.inventory(Scope::Global);

    let found = finding(&iskillo).expect("seen twice");
    let SetupFindingKind::SeenTwice { linked_in, .. } = &found.kind else {
        unreachable!()
    };
    assert_eq!(linked_in, &["hidden", "solo"]);
    let entry = iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans"))
        .expect("applies");

    let solo = home.join(".config/opencode/skills/solo");
    assert!(is_link(&solo));
    assert_eq!(
        fs::canonicalize(&solo).unwrap(),
        fs::canonicalize(home.join(".claude/skills/solo")).unwrap()
    );
    assert!(!exists(home.join(".config/opencode/skills/shadow")));
    assert_eq!(
        opencode_seen_at(&iskillo, "solo"),
        ["~/.config/opencode/skills/solo", "~/.claude/skills/solo"]
    );
    // Nothing is turned on or off anywhere.
    let after = iskillo.inventory(Scope::Global);
    for item in before.all_skills() {
        let now = after
            .all_skills()
            .find(|i| i.id == item.id)
            .unwrap_or_else(|| panic!("{} is still there", item.name));
        for e in &item.harnesses {
            assert_eq!(
                now.entry(e.harness).map(|n| n.state),
                Some(e.state),
                "{} in {}",
                item.name,
                e.harness
            );
        }
    }
    assert_eq!(
        after
            .all_skills()
            .find(|i| i.name == "hidden")
            .and_then(|i| i.entry(Harness::OpenCode))
            .map(|e| e.state),
        Some(State::Off)
    );

    iskillo.undo(entry.id).expect("undoes");
    assert!(!exists(&solo), "the link it made is gone");
    assert!(home.join(".claude/skills/solo/SKILL.md").is_file());
}

#[test]
fn once_opencodes_service_skips_claude_codes_folder_each_skill_shows_up_once() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::Relative("../../.agents/skills/alpha"),
    );
    home.write(".claude/skills/solo/SKILL.md", &skill_md("solo"));
    let iskillo = open(&home);
    assert_eq!(seen_twice(&iskillo), 1);

    // What `opencode service set env OPENCODE_DISABLE_CLAUDE_CODE_SKILLS 1`
    // saves, beside the service's password.
    home.write(
        ".config/opencode/service.json",
        "{\n  \"password\": \"s3cret-pass\",\n  \"env\": {\n    \"OPENCODE_DISABLE_CLAUDE_CODE_SKILLS\": \"1\"\n  }\n}\n",
    );

    assert_eq!(seen_twice(&iskillo), 0, "the table's note is gone");
    assert!(finding(&iskillo).is_none());
    assert_eq!(
        opencode_seen_at(&iskillo, "alpha"),
        ["~/.agents/skills/alpha"]
    );
    assert!(
        opencode_seen_at(&iskillo, "solo").is_empty(),
        "OpenCode doesn't read it now"
    );
    let everything = serde_json::to_string(&iskillo.check_my_setup()).unwrap();
    assert!(!everything.contains("s3cret-pass"));

    // `true` counts too, as does the wider variable; `0` doesn't.
    for (env, skips) in [
        (r#""OPENCODE_DISABLE_CLAUDE_CODE_SKILLS": "TRUE""#, true),
        (r#""OPENCODE_DISABLE_CLAUDE_CODE": "1""#, true),
        (r#""OPENCODE_DISABLE_CLAUDE_CODE_SKILLS": "0""#, false),
    ] {
        home.write(
            ".config/opencode/service.json",
            &format!("{{ \"env\": {{ {env} }} }}"),
        );
        assert_eq!(seen_twice(&iskillo), usize::from(!skips), "{env}");
    }
}

#[test]
fn a_service_file_that_isnt_valid_is_reported_by_name_and_opencode_reads_claude_codes_folder() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.write(
        ".config/opencode/service.json",
        "{ \"password\": \"s3cret-pass\", ",
    );
    let iskillo = open(&home);

    let inventory = iskillo.inventory(Scope::Global);
    assert_eq!(inventory.seen_twice(Harness::OpenCode), 1);
    let problems = serde_json::to_string(&inventory.problems).unwrap();
    assert!(problems.contains("service.json"), "{problems}");
    assert!(!problems.contains("s3cret"), "{problems}");
}

#[test]
fn the_fix_is_refused_once_the_skills_it_would_touch_changed() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    let iskillo = open(&home);
    let id = finding(&iskillo).expect("seen twice").id;
    library_skill(&home, "beta");
    home.link_dir(
        ".config/opencode/skills/beta",
        LinkTarget::InHome(".agents/skills/beta"),
    );

    assert_eq!(iskillo.plan_setup_fix(&id), Err(SetupFixError::Gone));
    assert!(is_link(&home.join(".config/opencode/skills/alpha")));
}

#[test]
fn undo_refuses_when_a_link_is_back_by_then_and_changes_nothing() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    library_skill(&home, "beta");
    for name in ["alpha", "beta"] {
        home.link_dir(
            &format!(".config/opencode/skills/{name}"),
            LinkTarget::InHome(&format!(".agents/skills/{name}")),
        );
    }
    let iskillo = open(&home);
    let id = finding(&iskillo).expect("seen twice").id;
    let entry = iskillo
        .apply(&iskillo.plan_setup_fix(&id).expect("plans"))
        .expect("applies");
    // The user put alpha back themselves, somewhere else.
    home.write("elsewhere/alpha/SKILL.md", &skill_md("alpha"));
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome("elsewhere/alpha"),
    );

    assert!(iskillo.undo(entry.id).is_err());
    assert!(
        !exists(home.join(".config/opencode/skills/beta")),
        "beta wasn't put back alone"
    );
    assert_eq!(
        fs::canonicalize(home.join(".config/opencode/skills/alpha")).unwrap(),
        fs::canonicalize(home.join("elsewhere/alpha")).unwrap()
    );
}

#[test]
fn the_machine_offers_linking_in_the_skill_only_claude_code_has() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let found = finding(&iskillo).expect("seen twice");
    assert_eq!(found.title, "5 skills show up more than once in OpenCode");
    let SetupFindingKind::SeenTwice {
        extra_links,
        linked_in,
        ..
    } = &found.kind
    else {
        unreachable!()
    };
    assert!(
        extra_links.is_empty(),
        "Orchestra links into OpenCode's folder, not to the Library"
    );
    assert!(
        linked_in.contains(&"meeting-notes".to_owned()),
        "{linked_in:?}"
    );
}

#[test]
fn the_service_setting_also_hides_a_projects_claude_skills_from_opencode() {
    let home = with_opencode();
    home.write("code/app/.git/HEAD", "ref: refs/heads/main\n");
    home.write("code/app/.claude/skills/local/SKILL.md", &skill_md("local"));
    let iskillo = open(&home);
    let opencode_sees = |iskillo: &Iskillo| {
        iskillo
            .inventory(Scope::Project(home.join("code/app")))
            .all_skills()
            .find(|item| item.name == "local")
            .and_then(|item| item.entry(Harness::OpenCode))
            .is_some()
    };
    assert!(opencode_sees(&iskillo));

    home.write(
        ".config/opencode/service.json",
        r#"{ "env": { "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS": "1" } }"#,
    );

    assert!(!opencode_sees(&iskillo), "as the Finding warns");
}

/// Check my setup's Seen twice Finding, fixed if it has a fix.
#[cfg(unix)]
fn fix_if_offered(home: &FakeHome) -> Iskillo {
    let iskillo = open(home);
    let found = finding(&iskillo).expect("seen twice");
    if let Ok(plan) = iskillo.plan_setup_fix(&found.id) {
        iskillo.apply(&plan).expect("applies");
    }
    iskillo
}

// From the independent review: a link another entry's chain runs through
// isn't extra, whatever it resolves to.
#[cfg(unix)]
#[test]
fn library_entry_linking_through_opencodes_link_keeps_working() {
    let home = with_opencode();
    home.write("elsewhere/alpha/SKILL.md", &skill_md("alpha"));
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome("elsewhere/alpha"),
    );
    home.link_dir(
        ".agents/skills/alpha",
        LinkTarget::InHome(".config/opencode/skills/alpha"),
    );
    fix_if_offered(&home);
    assert!(
        home.join(".agents/skills/alpha/SKILL.md").is_file(),
        "the Library's own entry now dangles"
    );
}

#[cfg(unix)]
#[test]
fn claude_entry_linking_through_opencodes_link_keeps_working() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::Relative("../../.config/opencode/skills/alpha"),
    );
    let iskillo = fix_if_offered(&home);
    let claude_has = iskillo
        .inventory(Scope::Global)
        .all_skills()
        .any(|i| i.name == "alpha" && i.entry(Harness::ClaudeCode).is_some());
    assert!(
        home.join(".claude/skills/alpha/SKILL.md").is_file() && claude_has,
        "Claude Code lost alpha"
    );
}

#[test]
fn service_file_password_never_reaches_problems() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.write(
        ".config/opencode/service.json",
        "{\"password\": \"hunter2-SECRET\", \"env\": {\"X\": \"y\"} oops",
    );
    let iskillo = open(&home);
    let all = format!(
        "{:?} {:?}",
        iskillo.inventory(Scope::Global).problems,
        iskillo.check_my_setup()
    );
    assert!(!all.contains("hunter2"), "{all}");
}

#[test]
fn a_disabled_service_doesnt_apply_its_settings_so_opencode_reads_claude_codes_folder() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    // OpenCode then starts its own server without the service's variables.
    home.write(
        ".config/opencode/service.json",
        r#"{ "disabled": true, "env": { "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS": "1" } }"#,
    );
    let iskillo = open(&home);

    assert_eq!(seen_twice(&iskillo), 1);
}

// Unix only: the testkit makes Windows links as junctions, which hold an
// absolute target, so a link "said another way" is the same junction there,
// and by design (`holds_exactly` in `folders.rs`) a junction leading to the
// same folder counts as unchanged. The test below holds on every OS.
#[cfg(not(windows))]
#[test]
fn a_link_rewritten_since_planning_is_left_alone_even_to_the_same_folder() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    let link = home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    let iskillo = open(&home);
    let plan = iskillo
        .plan_setup_fix(&finding(&iskillo).expect("seen twice").id)
        .expect("plans");
    // Rewritten to say the same folder another way.
    fs::remove_file(&link)
        .or_else(|_| fs::remove_dir(&link))
        .unwrap();
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::Relative("../../../.agents/skills/alpha"),
    );
    let rewritten = written(&link);

    assert!(iskillo.apply(&plan).is_err());
    assert_eq!(written(&link), rewritten);
}

#[test]
fn a_link_rewritten_since_planning_to_another_folder_is_left_alone() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.write("elsewhere/alpha/SKILL.md", &skill_md("alpha"));
    let link = home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    let iskillo = open(&home);
    let plan = iskillo
        .plan_setup_fix(&finding(&iskillo).expect("seen twice").id)
        .expect("plans");
    fs::remove_file(&link)
        .or_else(|_| fs::remove_dir(&link))
        .unwrap();
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome("elsewhere/alpha"),
    );
    let rewritten = written(&link);

    assert!(iskillo.apply(&plan).is_err());
    assert_eq!(written(&link), rewritten);
    assert!(home.join("elsewhere/alpha/SKILL.md").is_file());
}

#[test]
fn opencodes_skills_folder_made_by_the_fix_goes_again_with_its_undo() {
    let home = with_opencode();
    // Seen twice through the Library and Claude Code's folder; solo only in
    // Claude Code's. OpenCode has no skills folder of its own yet.
    library_skill(&home, "alpha");
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.write(".claude/skills/solo/SKILL.md", &skill_md("solo"));
    let iskillo = open(&home);
    let found = finding(&iskillo).expect("seen twice");
    let entry = iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans"))
        .expect("applies");
    assert!(is_link(&home.join(".config/opencode/skills/solo")));

    iskillo.undo(entry.id).expect("undoes");

    assert!(!exists(home.join(".config/opencode/skills")));
}

#[test]
fn the_explanation_says_to_fix_first_when_the_fix_links_skills_in() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.write(".claude/skills/solo/SKILL.md", &skill_md("solo"));
    let iskillo = open(&home);

    let found = finding(&iskillo).expect("seen twice");
    assert!(
        found.explanation.contains("Run Fix duplicates first"),
        "{}",
        found.explanation
    );
}

#[test]
fn once_opencode_skips_claude_codes_folder_a_leftover_there_isnt_opencodes() {
    let home = with_opencode();
    home.write(".claude/skills/synced/notes.txt", "left over\n");
    home.write(
        ".config/opencode/service.json",
        r#"{ "env": { "OPENCODE_DISABLE_CLAUDE_CODE_SKILLS": "1" } }"#,
    );
    let iskillo = open(&home);

    let leftover = iskillo
        .check_my_setup()
        .findings
        .into_iter()
        .find(|f| matches!(f.kind, SetupFindingKind::LeftoverFolder { .. }))
        .expect("a leftover");
    assert_eq!(leftover.harnesses, vec![Harness::ClaudeCode]);
}

#[test]
fn a_folder_the_fix_made_stays_with_its_undo_once_it_holds_something_else() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".claude/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.write(".claude/skills/solo/SKILL.md", &skill_md("solo"));
    let iskillo = open(&home);
    let found = finding(&iskillo).expect("seen twice");
    let entry = iskillo
        .apply(&iskillo.plan_setup_fix(&found.id).expect("plans"))
        .expect("applies");
    home.write(".config/opencode/skills/mine/SKILL.md", &skill_md("mine"));

    iskillo.undo(entry.id).expect("undoes");

    assert!(!exists(home.join(".config/opencode/skills/solo")));
    assert!(home.join(".config/opencode/skills/mine/SKILL.md").is_file());
}

// From the review's re-check.
#[cfg(unix)]
#[test]
fn a_known_projects_link_through_opencodes_link_keeps_working() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.write("code/app/.git/HEAD", "ref: refs/heads/main\n");
    home.link_dir(
        "code/app/.claude/skills/alpha",
        LinkTarget::InHome(".config/opencode/skills/alpha"),
    );
    open(&home)
        .add_project(&home.join("code/app"))
        .expect("adds the project");

    let iskillo = fix_if_offered(&home);

    assert!(
        home.join("code/app/.claude/skills/alpha/SKILL.md")
            .is_file(),
        "the Project's skill broke"
    );
    let found = finding(&iskillo).expect("still seen twice");
    let SetupFindingKind::SeenTwice { kept_links, .. } = &found.kind else {
        unreachable!()
    };
    assert_eq!(kept_links, &["alpha"], "the Finding says why it stays");
}

#[cfg(unix)]
#[test]
fn a_library_entry_through_dot_dot_segments_keeps_working() {
    let home = with_opencode();
    home.write("elsewhere/alpha/SKILL.md", &skill_md("alpha"));
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome("elsewhere/alpha"),
    );
    fs::create_dir_all(home.join(".config/opencode/skills/x")).unwrap();
    home.link_dir(
        ".agents/skills/alpha",
        LinkTarget::Relative("../../.agents/../.config/opencode/skills/x/../alpha"),
    );
    fix_if_offered(&home);
    assert!(home.join(".agents/skills/alpha/SKILL.md").is_file());
}

#[cfg(unix)]
#[test]
fn a_claude_entry_through_a_link_to_opencodes_whole_folder_keeps_working() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.link_dir("oc", LinkTarget::InHome(".config/opencode/skills"));
    home.link_dir(".claude/skills/alpha", LinkTarget::InHome("oc/alpha"));
    fix_if_offered(&home);
    assert!(home.join(".claude/skills/alpha/SKILL.md").is_file());
}

#[cfg(unix)]
#[test]
fn a_loop_of_links_elsewhere_doesnt_stop_the_fix() {
    let home = with_opencode();
    library_skill(&home, "alpha");
    home.link_dir(
        ".config/opencode/skills/alpha",
        LinkTarget::InHome(".agents/skills/alpha"),
    );
    home.link_dir("loop1", LinkTarget::InHome("loop2"));
    home.link_dir("loop2", LinkTarget::InHome("loop1"));
    home.link_dir(".claude/skills/loopy", LinkTarget::InHome("loop1"));
    fix_if_offered(&home);
    assert!(!exists(home.join(".config/opencode/skills/alpha")));
}
