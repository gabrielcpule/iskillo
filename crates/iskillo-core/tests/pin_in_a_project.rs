//! Pin is Everywhere-only in v0.1 (#82, option C): a Project's view says
//! when a Skill it shows is pinned Everywhere, so nobody takes the pin for a
//! setting of that Project. Its inventory carries the fact: the pinned
//! copy's entry is `Placement::Pinned`, the Library Skill's reason for not
//! being loaded there is `UnseenReason::Pinned`, and the copy keeps the
//! state and switch every Skill has in a Project.

use iskillo_core::inventory::{Item, NotPossible, Placement, ProjectSwitch, State, UnseenReason};
use iskillo_core::{Environment, Harness, Inventory, Iskillo, Scope, Sharing};
use iskillo_testkit::{FakeHome, names};

const LIBRARY_ID: &str = "npx-skills:acme-labs/agent-skills/release-notes";
const CLAUDE_COPY_ID: &str = "folder/release-notes";
const CODEX_COPY_ID: &str = "folder:codex/release-notes";

fn pinned_in_both() -> (FakeHome, Iskillo) {
    let home = FakeHome::builder()
        .claude_code()
        .codex()
        .library()
        .projects()
        .build();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");
    for harness in [Harness::ClaudeCode, Harness::Codex] {
        let plan = iskillo
            .plan_pin("release-notes", harness)
            .expect("plans the pin");
        iskillo.apply(&plan).expect("pins");
    }
    (home, iskillo)
}

fn item<'a>(inventory: &'a Inventory, id: &str) -> &'a Item {
    inventory
        .all_skills()
        .find(|item| item.id == id)
        .unwrap_or_else(|| panic!("{id} is listed"))
}

#[test]
fn a_projects_inventory_says_a_skill_is_pinned_everywhere_for_each_ai_tool() {
    let (home, iskillo) = pinned_in_both();

    let inventory = iskillo.inventory(Scope::Project(home.join(names::ACME_WEB)));

    for (copy, harness) in [
        (CLAUDE_COPY_ID, Harness::ClaudeCode),
        (CODEX_COPY_ID, Harness::Codex),
    ] {
        let entry = item(&inventory, copy)
            .entry(harness)
            .unwrap_or_else(|| panic!("{harness} loads the copy"));
        assert_eq!(entry.placement, Placement::Pinned, "{copy} in {harness}");
        let setting = entry.project.as_ref().expect("a Project's setting");
        assert_eq!(setting.everywhere, State::On, "{copy} in {harness}");
    }
    // The copy keeps the state and switch a Skill of that name has in the
    // Project: acme-web turns release-notes off just for me in Claude Code
    // (`skillOverrides` is keyed by name, so it reaches the copy too) ...
    let claude = item(&inventory, CLAUDE_COPY_ID)
        .entry(Harness::ClaudeCode)
        .unwrap();
    let setting = claude.project.as_ref().unwrap();
    assert_eq!(claude.state, State::Off);
    assert_eq!(setting.set_here, Some(Sharing::JustMe));
    assert!(
        matches!(setting.switch, ProjectSwitch::Saves { .. }),
        "{claude:?}"
    );
    // ... and Codex switches it Everywhere only (ADR 0008).
    let codex = item(&inventory, CODEX_COPY_ID)
        .entry(Harness::Codex)
        .unwrap();
    let setting = codex.project.as_ref().unwrap();
    assert_eq!(codex.state, State::On);
    assert_eq!(setting.set_here, None);
    assert_eq!(
        setting.switch,
        ProjectSwitch::NotPossible {
            reason: NotPossible::CodexSwitchesAreEverywhere
        }
    );

    let library = item(&inventory, LIBRARY_ID);
    for harness in [Harness::ClaudeCode, Harness::Codex] {
        assert!(library.entry(harness).is_none(), "{harness}: {library:?}");
        assert!(
            library
                .unseen
                .iter()
                .any(|u| u.harness == harness && matches!(u.reason, UnseenReason::Pinned { .. })),
            "{harness}: {:?}",
            library.unseen
        );
    }
}

#[test]
fn a_projects_inventory_says_the_same_as_everywhere_about_pins() {
    let (home, iskillo) = pinned_in_both();
    let everywhere = iskillo.inventory(Scope::Global);
    let project = iskillo.inventory(Scope::Project(home.join(names::ACME_WEB)));

    let pinned = |inventory: &Inventory| -> Vec<(String, Harness)> {
        inventory
            .all_skills()
            .flat_map(|item| {
                item.harnesses
                    .iter()
                    .filter(|e| e.placement == Placement::Pinned)
                    .map(|e| (item.id.clone(), e.harness))
                    .chain(
                        item.unseen
                            .iter()
                            .filter(|u| matches!(u.reason, UnseenReason::Pinned { .. }))
                            .map(|u| (item.id.clone(), u.harness)),
                    )
            })
            .collect()
    };

    assert_eq!(pinned(&project), pinned(&everywhere));
    assert_eq!(pinned(&project).len(), 4, "{:?}", pinned(&project));
}

#[test]
fn a_copy_whose_library_skill_is_gone_says_so_in_a_projects_inventory() {
    let (home, iskillo) = pinned_in_both();
    let acme = Scope::Project(home.join(names::ACME_WEB));
    let library_gone = |inventory: &Inventory, id: &str, harness: Harness| {
        item(inventory, id)
            .entry(harness)
            .expect("the copy is loaded")
            .library_gone
    };
    let before = iskillo.inventory(acme.clone());
    assert!(!library_gone(&before, CLAUDE_COPY_ID, Harness::ClaudeCode));
    assert!(!library_gone(&before, CODEX_COPY_ID, Harness::Codex));

    let plan = iskillo.plan_uninstall(LIBRARY_ID).expect("plans");
    iskillo.uninstall(&plan).expect("uninstalls");

    let after = iskillo.inventory(acme);
    for (copy, harness) in [
        (CLAUDE_COPY_ID, Harness::ClaudeCode),
        (CODEX_COPY_ID, Harness::Codex),
    ] {
        let entry = item(&after, copy).entry(harness).unwrap();
        assert_eq!(entry.placement, Placement::Pinned, "{copy}");
        assert!(entry.library_gone, "{copy}");
        let sent = serde_json::to_value(entry).unwrap();
        assert_eq!(sent["libraryGone"], true, "{sent}");
    }
    let sent = serde_json::to_value(
        before
            .all_skills()
            .find(|i| i.id == CLAUDE_COPY_ID)
            .unwrap()
            .entry(Harness::ClaudeCode)
            .unwrap(),
    )
    .unwrap();
    assert!(sent.get("libraryGone").is_none(), "{sent}");
}
