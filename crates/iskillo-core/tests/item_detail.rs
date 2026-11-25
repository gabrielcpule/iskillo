//! Item detail: one Item's switches per Harness × Scope (Everywhere, then
//! each Project, its worktrees following it), its Compatibility per Harness,
//! how it gets to each Harness, and who else manages it.

use iskillo_core::inventory::{
    HarnessEntry, NotPossible, Placement, ProjectSwitch, Scope, State, UnseenReason,
};
use iskillo_core::{
    Cell, Compatibility, Environment, Harness, Installer, Iskillo, ItemDetail, ManagedElsewhere,
    PartialReason, Reach, RowPlace, Sharing,
};
use iskillo_testkit::{FakeHome, names};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn detail(home: &FakeHome, item_id: &str) -> ItemDetail {
    open(home)
        .item_detail(item_id, Scope::Global)
        .unwrap_or_else(|| panic!("no item {item_id}"))
}

/// What each row is, in order: "everywhere", a Project's name, or
/// "<worktree> follows <project>".
fn row_names(detail: &ItemDetail) -> Vec<String> {
    detail
        .rows
        .iter()
        .map(|row| match &row.place {
            RowPlace::Everywhere => "everywhere".to_owned(),
            RowPlace::Project { name, .. } => name.clone(),
            RowPlace::Worktree { name, follows, .. } => format!("{name} follows {follows}"),
        })
        .collect()
}

const RELEASE_NOTES: &str = "npx-skills:acme-labs/agent-skills/release-notes";

#[test]
fn a_library_skill_has_a_row_for_everywhere_and_one_per_project_with_worktrees_following() {
    let home = FakeHome::machine();

    let detail = detail(&home, RELEASE_NOTES);

    assert_eq!(detail.item.name, "release-notes");
    assert_eq!(
        detail.harnesses,
        [Harness::ClaudeCode, Harness::Codex, Harness::OpenCode]
    );
    assert_eq!(
        row_names(&detail),
        // Projects in My setup's order: the most recently used first.
        [
            "everywhere",
            "notes-cli",
            "acme-web",
            "fix-login follows acme-web"
        ]
    );
    for row in &detail.rows {
        let harnesses: Vec<Harness> = row.cells.iter().map(|c| c.harness).collect();
        assert_eq!(harnesses, detail.harnesses, "one cell per AI tool");
    }
}

/// The cell for `harness` in the row for `place` ("everywhere" or a
/// Project's name).
fn cell<'a>(detail: &'a ItemDetail, place: &str, harness: Harness) -> &'a Cell {
    detail
        .rows
        .iter()
        .find(|row| match &row.place {
            RowPlace::Everywhere => place == "everywhere",
            RowPlace::Project { name, .. } => name == place,
            RowPlace::Worktree { .. } => false,
        })
        .unwrap_or_else(|| panic!("no row {place}"))
        .cells
        .iter()
        .find(|cell| cell.harness == harness)
        .expect("a cell per AI tool")
}

fn entry<'a>(detail: &'a ItemDetail, place: &str, harness: Harness) -> &'a HarnessEntry {
    cell(detail, place, harness)
        .entry
        .as_ref()
        .unwrap_or_else(|| panic!("{harness} doesn't see it in {place}"))
}

fn compatibility(detail: &ItemDetail, harness: Harness) -> Compatibility {
    detail
        .compatibility
        .iter()
        .find(|c| c.harness == harness)
        .unwrap()
        .compatibility
        .clone()
}

fn reach(detail: &ItemDetail, harness: Harness) -> Reach {
    detail
        .reach
        .iter()
        .find(|r| r.harness == harness)
        .unwrap()
        .reach
        .clone()
}

#[test]
fn project_cells_say_whether_they_follow_everywhere_or_are_the_projects_own_setting() {
    let home = FakeHome::machine();

    // acme-web turns release-notes off just for me in Claude Code.
    let notes = detail(&home, RELEASE_NOTES);
    let everywhere = entry(&notes, "everywhere", Harness::ClaudeCode);
    assert_eq!(everywhere.state, State::On);
    assert_eq!(
        everywhere.project, None,
        "Everywhere has no project setting"
    );
    let here = entry(&notes, "acme-web", Harness::ClaudeCode);
    assert_eq!(here.state, State::Off);
    let setting = here.project.as_ref().unwrap();
    assert_eq!(setting.everywhere, State::On);
    assert_eq!(setting.set_here, Some(Sharing::JustMe));
    assert_eq!(
        setting.switch,
        ProjectSwitch::Saves {
            sharing: Sharing::JustMe,
            choices: vec![Sharing::JustMe, Sharing::SharedViaGit],
        }
    );
    // notes-cli says nothing about it: it follows Everywhere.
    let elsewhere = entry(&notes, "notes-cli", Harness::ClaudeCode);
    assert_eq!(elsewhere.state, State::On);
    assert_eq!(elsewhere.project.as_ref().unwrap().set_here, None);

    // acme-web's shared settings turn sql-formatter on for the team.
    let sql = detail(&home, "npx-skills:acme-labs/agent-skills/sql-formatter");
    let shared = entry(&sql, "acme-web", Harness::ClaudeCode);
    assert_eq!(
        shared.project.as_ref().unwrap().set_here,
        Some(Sharing::SharedViaGit)
    );
}

#[test]
fn a_worktree_row_follows_its_projects_cells() {
    let home = FakeHome::machine();

    let detail = detail(&home, RELEASE_NOTES);

    let project = detail
        .rows
        .iter()
        .find(|row| matches!(&row.place, RowPlace::Project { name, .. } if name == "acme-web"))
        .unwrap();
    let worktree = detail
        .rows
        .iter()
        .find(|row| matches!(row.place, RowPlace::Worktree { .. }))
        .unwrap();
    let RowPlace::Worktree { folder, .. } = &worktree.place else {
        unreachable!()
    };
    assert!(folder.path.ends_with("fix-login"));
    assert_eq!(worktree.cells, project.cells);
}

#[test]
fn codex_cells_in_a_project_cant_be_switched_for_a_skill_codex_sees_everywhere() {
    let home = FakeHome::machine();

    let detail = detail(&home, RELEASE_NOTES);

    for project in ["acme-web", "notes-cli"] {
        let codex = entry(&detail, project, Harness::Codex);
        assert_eq!(
            codex.project.as_ref().unwrap().switch,
            ProjectSwitch::NotPossible {
                reason: NotPossible::CodexSwitchesAreEverywhere
            },
            "{project}"
        );
    }
    let everywhere = entry(&detail, "everywhere", Harness::Codex);
    assert_eq!(everywhere.state, State::On);
    assert_eq!(everywhere.project, None, "Everywhere, Codex's switch works");
}

#[test]
fn an_orchestra_skill_is_managed_by_orchestra_and_codex_cant_use_it() {
    let home = FakeHome::machine();

    let detail = detail(&home, "orchestra/chart-maker");

    assert_eq!(
        detail.managed_elsewhere,
        Some(ManagedElsewhere::Installer {
            installer: Installer::Orchestra
        })
    );
    // Orchestra owns it, but its switches still work here.
    assert_eq!(
        entry(&detail, "everywhere", Harness::ClaudeCode).placement,
        Placement::Linked
    );
    // Codex doesn't read Orchestra's folder: a dash with the reason in every row.
    for row in &detail.rows {
        let codex = row
            .cells
            .iter()
            .find(|c| c.harness == Harness::Codex)
            .unwrap();
        assert_eq!(codex.entry, None);
        assert_eq!(codex.unseen, Some(UnseenReason::OrchestraFolder));
    }
    assert_eq!(
        compatibility(&detail, Harness::Codex),
        Compatibility::Unsupported {
            reason: UnseenReason::OrchestraFolder
        }
    );
    assert_eq!(
        compatibility(&detail, Harness::ClaudeCode),
        Compatibility::Works
    );
}

#[test]
fn a_plugins_skill_is_managed_by_its_plugin_with_the_plugins_version() {
    let home = FakeHome::machine();

    let detail = detail(&home, "plugin:commit-helper@acme-tools/write-commit");

    assert_eq!(
        detail.managed_elsewhere,
        Some(ManagedElsewhere::Plugin {
            plugin: "commit-helper".to_owned(),
            marketplace: "acme-tools".to_owned(),
        })
    );
    let version = detail.version.clone().expect("the plugin's version");
    assert_eq!(version.version.as_deref(), Some("1.2.0"));
    assert_eq!(
        version.commit.as_deref(),
        Some("4d3c2b1a0f9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c")
    );
    assert_eq!(
        reach(&detail, Harness::ClaudeCode),
        Reach::Plugin {
            plugin: "commit-helper".to_owned()
        }
    );
    // A Claude Code Plugin: the other AI tools can't load it.
    assert_eq!(
        compatibility(&detail, Harness::Codex),
        Compatibility::Unsupported {
            reason: UnseenReason::Plugin {
                harness: Harness::ClaudeCode
            }
        }
    );
    assert_eq!(detail.update, None, "nothing looks for Updates yet");
}

#[test]
fn a_library_skill_says_when_the_lock_last_updated_it_and_how_it_gets_to_each_ai_tool() {
    let home = FakeHome::machine();

    let detail = detail(&home, RELEASE_NOTES);

    assert_eq!(detail.managed_elsewhere, None);
    assert_eq!(
        detail.version.clone().and_then(|v| v.updated_at).as_deref(),
        Some("2026-10-28T16:40:11.004Z")
    );
    // Claude Code: a link in its own folder into the Library.
    let Reach::Linked { through, folder } = reach(&detail, Harness::ClaudeCode) else {
        panic!("Claude Code reaches it through a link");
    };
    assert_eq!(through[0].path, home.join(".claude/skills/release-notes"));
    assert_eq!(folder.path, home.join(".agents/skills/release-notes"));
    // Codex reads the Library itself.
    assert!(matches!(
        reach(&detail, Harness::Codex),
        Reach::Native { .. }
    ));
}

#[test]
fn opencode_only_partly_supports_a_skill_that_asks_for_limited_tools() {
    let home = FakeHome::empty();
    home.write(
        ".agents/skills/careful/SKILL.md",
        "---\nname: careful\ndescription: Read only.\nallowed-tools: Read, Grep\n---\n",
    );
    home.write(".claude/skills/plain/SKILL.md", "---\nname: plain\n---\n");
    home.write(".config/opencode/opencode.jsonc", "{}\n");

    let careful = detail(&home, "library/careful");
    let plain = detail(&home, "folder/plain");

    assert_eq!(
        compatibility(&careful, Harness::OpenCode),
        Compatibility::Partial {
            reasons: vec![PartialReason::AllowedToolsIgnored]
        }
    );
    assert_eq!(
        compatibility(&plain, Harness::OpenCode),
        Compatibility::Works
    );
    // Claude Code doesn't read the Library folder itself, and nothing linked it in.
    assert!(matches!(
        compatibility(&careful, Harness::ClaudeCode),
        Compatibility::Unsupported {
            reason: UnseenReason::OnlyIn { .. }
        }
    ));
}

#[test]
fn a_projects_own_skill_opens_from_that_project_with_rows_for_it_alone() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let id = format!("project:.claude/skills/{}", names::ACME_WEB_CLAUDE_SKILL);

    assert_eq!(iskillo.item_detail(&id, Scope::Global), None);
    let detail = iskillo
        .item_detail(&id, Scope::Project(home.join(names::ACME_WEB)))
        .expect("found from its project");

    assert_eq!(detail.item.name, names::ACME_WEB_CLAUDE_SKILL);
    assert_eq!(
        row_names(&detail),
        ["acme-web", "fix-login follows acme-web"]
    );
}

#[test]
fn theres_no_detail_for_an_item_that_isnt_there() {
    let home = FakeHome::machine();

    assert_eq!(
        open(&home).item_detail("orchestra/gone", Scope::Global),
        None
    );
}
