//! Where batch 4's tickets meet Uninstall (#33): a Skill with a kept "Update
//! available" (#49) loses it when it's uninstalled and gets it back with
//! Undo, and a Bundle card (#27) stops listing a Skill that's uninstalled and
//! lists it again after Undo.

use iskillo_core::bundles::{Bundle, BundlePart, Bundles};
use iskillo_core::inventory::Scope;
use iskillo_core::stand_in::CannedSources;
use iskillo_core::{
    Environment, Iskillo, ItemUpdates, UninstallError, Updatable, Update, UpdateState,
};
use iskillo_testkit::{FakeHome, bundles as fixture};
use serde_json::json;

const RELEASE_NOTES: &str = "release-notes";
const RELEASE_NOTES_ID: &str = "npx-skills:acme-labs/agent-skills/release-notes";
const NEWER_HASH: &str = "9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e";
const AGENT_SKILLS_TREE: &str =
    "https://api.github.com/repos/acme-labs/agent-skills/git/trees/HEAD?recursive=1";
const DEPLOY_SKILLS_TREE: &str =
    "https://api.github.com/repos/jordan-example/deploy-skills/git/trees/HEAD?recursive=1";
const LEGACY_DEPLOY_HASH: &str = "3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d";

/// The fixture's Skill repositories on GitHub now: release-notes' folder
/// changed, sql-formatter's and legacy-deploy's didn't. (A check stops asking
/// GitHub after the first request that fails, so both are answered.)
fn agent_skills_changed() -> CannedSources {
    let tree = json!({
        "sha": "c".repeat(40),
        "truncated": false,
        "tree": [
            { "path": "skills", "type": "tree", "sha": "a".repeat(40) },
            { "path": "skills/release-notes", "type": "tree", "sha": NEWER_HASH },
            { "path": "skills/release-notes/SKILL.md", "type": "blob", "sha": "b".repeat(40) },
            {
                "path": "skills/sql-formatter",
                "type": "tree",
                "sha": "2a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b"
            },
            { "path": "skills/sql-formatter/SKILL.md", "type": "blob", "sha": "b".repeat(40) },
        ],
    });
    let deploy = json!({
        "sha": LEGACY_DEPLOY_HASH,
        "truncated": false,
        "tree": [{ "path": "legacy-deploy", "type": "tree", "sha": LEGACY_DEPLOY_HASH }],
    });
    CannedSources::new()
        .answer(AGENT_SKILLS_TREE, tree.to_string())
        .answer(DEPLOY_SKILLS_TREE, deploy.to_string())
}

fn open_with(home: &FakeHome, sources: &CannedSources) -> Iskillo {
    Iskillo::new(Environment {
        sources: Box::new(sources.clone()),
        program_folders: vec![home.join(fixture::PATH_FOLDER)],
        ..Environment::stand_in(home.path())
    })
    .expect("opens")
}

fn open(home: &FakeHome) -> Iskillo {
    open_with(home, &CannedSources::new())
}

fn release_notes_state(updates: &ItemUpdates) -> Option<UpdateState> {
    updates
        .items
        .iter()
        .find(|u| matches!(&u.item, Updatable::Skill { name, .. } if name == RELEASE_NOTES))
        .map(|u| u.state.clone())
}

fn uninstall(iskillo: &Iskillo, item: &str) -> u64 {
    let plan = iskillo.plan_uninstall(item).expect("plans the uninstall");
    iskillo.uninstall(&plan).expect("uninstalls").id
}

// --- Item Updates (#49) ------------------------------------------------------

#[test]
fn an_uninstalled_skill_loses_its_kept_update_and_undo_brings_it_back() {
    let home = FakeHome::machine();
    let sources = agent_skills_changed();
    let iskillo = open_with(&home, &sources);
    let checked = iskillo.check_item_updates().expect("checks");
    assert_eq!(
        release_notes_state(&checked),
        Some(UpdateState::Available {
            latest: NEWER_HASH.to_owned()
        })
    );

    let id = uninstall(&iskillo, RELEASE_NOTES_ID);

    let kept = iskillo.item_updates().expect("still kept");
    assert_eq!(
        release_notes_state(&kept),
        None,
        "no update is shown for a Skill that isn't installed: {kept:?}"
    );
    assert!(
        !kept
            .items
            .iter()
            .any(|u| u.item_ids.iter().any(|i| i == RELEASE_NOTES_ID)),
        "{kept:?}"
    );
    assert!(
        iskillo
            .item_detail(RELEASE_NOTES_ID, Scope::Global)
            .is_none()
    );
    // Its neighbour from the same repository keeps its result.
    assert!(kept.items.iter().any(
        |u| matches!(&u.item, Updatable::Skill { name, .. } if name == "sql-formatter")
            && u.state == UpdateState::UpToDate
    ));

    iskillo.undo(id).expect("undoes");

    // The same version is installed again, so the earlier result is about it.
    let kept = iskillo.item_updates().expect("still kept");
    assert_eq!(
        release_notes_state(&kept),
        Some(UpdateState::Available {
            latest: NEWER_HASH.to_owned()
        })
    );
    let detail = iskillo
        .item_detail(RELEASE_NOTES_ID, Scope::Global)
        .expect("installed again");
    assert!(
        matches!(detail.update, Some(Update::Available { .. })),
        "{:?}",
        detail.update
    );
}

#[test]
fn a_check_after_an_uninstall_no_longer_asks_about_the_skill() {
    let home = FakeHome::machine();
    let sources = agent_skills_changed();
    let iskillo = open_with(&home, &sources);
    iskillo.check_item_updates().expect("checks");

    uninstall(&iskillo, RELEASE_NOTES_ID);
    let checked = iskillo.check_item_updates().expect("checks again");

    assert_eq!(release_notes_state(&checked), None, "{checked:?}");
    assert_eq!(release_notes_state(&iskillo.item_updates().unwrap()), None);
}

// --- Bundles (#27) -----------------------------------------------------------

fn bundle<'a>(bundles: &'a Bundles, id: &str) -> &'a Bundle {
    bundles
        .bundles
        .iter()
        .find(|b| b.id == id)
        .unwrap_or_else(|| panic!("no bundle {id}"))
}

fn skills(bundle: &Bundle) -> Vec<String> {
    bundle
        .parts
        .iter()
        .filter_map(|part| match part {
            BundlePart::Skill { item } => Some(item.name.clone()),
            _ => None,
        })
        .collect()
}

#[test]
fn a_bundle_card_stops_listing_an_uninstalled_skill_and_lists_it_again_after_undo() {
    let home = fixture::with_bundles();
    let iskillo = open(&home);
    let before = iskillo.bundles(Scope::Global);
    assert_eq!(
        skills(bundle(&before, "caveman")),
        ["caveman", "caveman-commit"]
    );

    let id = uninstall(&iskillo, "caveman-commit");

    let after = iskillo.bundles(Scope::Global);
    let caveman = bundle(&after, "caveman");
    assert_eq!(skills(caveman), ["caveman"]);
    // Its other parts are still there.
    assert_eq!(
        caveman.parts.len(),
        bundle(&before, "caveman").parts.len() - 1
    );

    iskillo.undo(id).expect("undoes");

    assert_eq!(iskillo.bundles(Scope::Global), before);
}

#[test]
fn a_bundle_whose_skills_are_all_uninstalled_still_shows_its_other_parts() {
    let home = fixture::with_bundles();
    let iskillo = open(&home);
    let before = iskillo.bundles(Scope::Global);

    uninstall(&iskillo, "caveman-commit");
    uninstall(&iskillo, "caveman");

    let after = iskillo.bundles(Scope::Global);
    let caveman = bundle(&after, "caveman");
    assert_eq!(skills(caveman), Vec::<String>::new());
    assert_eq!(
        caveman.parts.len(),
        bundle(&before, "caveman").parts.len() - 2
    );
}

#[test]
fn a_bundle_skill_that_comes_with_a_plugin_is_refused_and_the_card_is_unchanged() {
    let home = fixture::with_bundles();
    let iskillo = open(&home);
    let before = iskillo.bundles(Scope::Global);
    let headroom_skill = bundle(&before, "headroom")
        .parts
        .iter()
        .find_map(|part| match part {
            BundlePart::Skill { item } => Some(item.id.clone()),
            _ => None,
        })
        .expect("headroom's Skill");

    let refused = iskillo.plan_uninstall(&headroom_skill);

    assert!(
        matches!(refused, Err(UninstallError::ComesWithPlugin { .. })),
        "{refused:?}"
    );
    assert_eq!(iskillo.bundles(Scope::Global), before);
}
