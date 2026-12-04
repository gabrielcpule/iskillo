//! Item Updates (#49): iskillo asks each installed Item's Source whether it
//! changed, and says "Update available" when it did. It never applies one.
//!
//! - A Skill from `npx skills`: the lock's `skillFolderHash` (the GitHub tree
//!   SHA of its folder) against the folder's tree SHA now.
//! - A Claude Code Plugin: the version `installed_plugins.json` records
//!   against the version its marketplace gives it now, unless Claude Code
//!   updates that marketplace by itself.
//!
//! Every answer here is canned; nothing reaches the network.

use iskillo_core::inventory::Scope;
use iskillo_core::stand_in::{CannedSources, FixedClock, NOW};
use iskillo_core::{
    ALLOWED_HOSTS, Environment, ITEM_UPDATES_FILE, Iskillo, ItemUpdates, MOST_API_REQUESTS,
    UnknownReason, Updatable, Update, UpdateState,
};
use iskillo_testkit::FakeHome;
use serde_json::json;

const RELEASE_NOTES_HASH: &str = "1f0c9a3be2d4c5e6f708192a3b4c5d6e7f809112";
const SQL_FORMATTER_HASH: &str = "2a1b0c9d8e7f6a5b4c3d2e1f0a9b8c7d6e5f4a3b";
const NEWER_HASH: &str = "9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e9e";

const AGENT_SKILLS_TREE: &str =
    "https://api.github.com/repos/acme-labs/agent-skills/git/trees/HEAD?recursive=1";
const DEPLOY_SKILLS_TREE: &str =
    "https://api.github.com/repos/jordan-example/deploy-skills/git/trees/HEAD?recursive=1";
const ACME_TOOLS_RAW: &str = "https://raw.githubusercontent.com/acme-labs/acme-tools/HEAD";

/// A Trees API answer for a repository whose `skills/<name>` folders have
/// the given tree SHAs.
fn tree(folders: &[(&str, &str)]) -> String {
    let mut entries = vec![json!({ "path": "skills", "type": "tree", "sha": "a".repeat(40) })];
    for (path, sha) in folders {
        entries.push(json!({ "path": path, "type": "tree", "sha": sha }));
        entries.push(json!({
            "path": format!("{path}/SKILL.md"),
            "type": "blob",
            "sha": "b".repeat(40),
        }));
    }
    json!({ "sha": "c".repeat(40), "truncated": false, "tree": entries }).to_string()
}

/// The acme-tools marketplace as it is on GitHub now.
fn marketplace(plugins: serde_json::Value) -> String {
    json!({ "name": "acme-tools", "owner": { "name": "Acme Labs" }, "plugins": plugins })
        .to_string()
}

fn manifest(version: &str) -> String {
    json!({ "name": "x", "version": version }).to_string()
}

fn open(home: &FakeHome, sources: &CannedSources) -> Iskillo {
    Iskillo::new(Environment {
        sources: Box::new(sources.clone()),
        ..Environment::stand_in(home.path())
    })
    .expect("opens")
}

fn skill(updates: &ItemUpdates, name: &str) -> UpdateState {
    updates
        .items
        .iter()
        .find(|u| matches!(&u.item, Updatable::Skill { name: n, .. } if n == name))
        .unwrap_or_else(|| panic!("no result for Skill {name}: {updates:?}"))
        .state
        .clone()
}

fn plugin(updates: &ItemUpdates, key: &str) -> UpdateState {
    updates
        .items
        .iter()
        .find(|u| matches!(&u.item, Updatable::Plugin { key: k } if k == key))
        .unwrap_or_else(|| panic!("no result for Plugin {key}: {updates:?}"))
        .state
        .clone()
}

/// The requests made for Skills (the Plugins' marketplaces left out).
fn skill_requests(sources: &CannedSources) -> Vec<String> {
    sources
        .requested()
        .into_iter()
        .filter(|url| !url.starts_with(ACME_TOOLS_RAW))
        .collect()
}

/// Sources that answer every Skill and Plugin of the machine fixture.
fn everything_answered() -> CannedSources {
    CannedSources::new()
        .answer(
            AGENT_SKILLS_TREE,
            tree(&[
                ("skills/release-notes", NEWER_HASH),
                ("skills/sql-formatter", SQL_FORMATTER_HASH),
            ]),
        )
        .answer(
            DEPLOY_SKILLS_TREE,
            json!({
                "sha": "3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d",
                "truncated": false,
                "tree": [{ "path": "legacy-deploy", "type": "tree", "sha": "3c2d1e0f9a8b7c6d5e4f3a2b1c0d9e8f7a6b5c4d" }],
            })
            .to_string(),
        )
        .answer(
            format!("{ACME_TOOLS_RAW}/.claude-plugin/marketplace.json"),
            marketplace(json!([
                { "name": "commit-helper", "source": "./plugins/commit-helper" },
                { "name": "pdf-kit", "source": "./plugins/pdf-kit" },
                { "name": "eng-kit", "source": "./plugins/eng-kit", "version": "2.1.0" },
                { "name": "release-bot", "source": "./plugins/release-bot" },
            ])),
        )
        .answer(
            format!("{ACME_TOOLS_RAW}/plugins/commit-helper/.claude-plugin/plugin.json"),
            manifest("1.3.0"),
        )
        .answer(
            format!("{ACME_TOOLS_RAW}/plugins/pdf-kit/.claude-plugin/plugin.json"),
            manifest("0.3.1"),
        )
        .not_found(format!(
            "{ACME_TOOLS_RAW}/plugins/eng-kit/.claude-plugin/plugin.json"
        ))
        .answer(
            format!("{ACME_TOOLS_RAW}/plugins/release-bot/.claude-plugin/plugin.json"),
            manifest("0.9.0"),
        )
}

#[test]
fn a_skill_whose_folder_changed_upstream_has_an_update_and_one_unchanged_has_none() {
    let home = FakeHome::machine();
    let sources = everything_answered();

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert_eq!(
        skill(&updates, "release-notes"),
        UpdateState::Available {
            latest: NEWER_HASH.to_owned()
        }
    );
    assert_eq!(skill(&updates, "sql-formatter"), UpdateState::UpToDate);
    assert_eq!(skill(&updates, "legacy-deploy"), UpdateState::UpToDate);
    // One request per repository, however many of its Skills are installed.
    let asked = sources.requested();
    assert_eq!(
        asked.iter().filter(|u| *u == AGENT_SKILLS_TREE).count(),
        1,
        "{asked:?}"
    );
    let release_notes = updates
        .items
        .iter()
        .find(|u| matches!(&u.item, Updatable::Skill { name, .. } if name == "release-notes"))
        .unwrap();
    assert_eq!(release_notes.installed, RELEASE_NOTES_HASH);
    assert_eq!(
        release_notes.link.as_deref(),
        Some("https://github.com/acme-labs/agent-skills/tree/HEAD/skills/release-notes")
    );
}

#[test]
fn a_skill_installed_from_a_branch_is_compared_with_that_branch() {
    let home = FakeHome::machine();
    home.write(
        ".agents/.skill-lock.json",
        &json!({
            "version": 3,
            "skills": {
                "release-notes": {
                    "source": "acme-labs/agent-skills",
                    "sourceType": "github",
                    "ref": "release/2.x",
                    "skillPath": "skills/release-notes/SKILL.md",
                    "skillFolderHash": RELEASE_NOTES_HASH,
                }
            }
        })
        .to_string(),
    );
    let branch_tree =
        "https://api.github.com/repos/acme-labs/agent-skills/git/trees/release%2F2.x?recursive=1";
    let sources = CannedSources::new().answer(
        branch_tree,
        tree(&[("skills/release-notes", RELEASE_NOTES_HASH)]),
    );

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert_eq!(skill(&updates, "release-notes"), UpdateState::UpToDate);
    assert_eq!(skill_requests(&sources), [branch_tree]);
}

#[test]
fn a_plugin_with_a_newer_marketplace_version_has_an_update() {
    let home = FakeHome::machine();
    let sources = everything_answered();

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert_eq!(
        plugin(&updates, "commit-helper@acme-tools"),
        UpdateState::Available {
            latest: "1.3.0".to_owned()
        }
    );
    assert_eq!(
        plugin(&updates, "pdf-kit@acme-tools"),
        UpdateState::UpToDate
    );
    // No manifest version upstream: the marketplace entry's version counts.
    assert_eq!(
        plugin(&updates, "eng-kit@acme-tools"),
        UpdateState::Available {
            latest: "2.1.0".to_owned()
        }
    );
    // Installed for one Project only, it is checked all the same.
    assert_eq!(
        plugin(&updates, "release-bot@acme-tools"),
        UpdateState::UpToDate
    );
    // The marketplace is fetched once for all its Plugins.
    let marketplace = format!("{ACME_TOOLS_RAW}/.claude-plugin/marketplace.json");
    assert_eq!(
        sources
            .requested()
            .iter()
            .filter(|u| **u == marketplace)
            .count(),
        1
    );
}

#[test]
fn a_marketplace_claude_code_updates_by_itself_is_labelled_and_never_asked() {
    let home = FakeHome::machine();
    home.write_template(
        ".claude/plugins/known_marketplaces.json",
        r#"{
  "acme-tools": {
    "source": { "source": "github", "repo": "acme-labs/acme-tools" },
    "installLocation": "{{path:.claude/plugins/marketplaces/acme-tools}}",
    "lastUpdated": "2026-11-20T12:00:00.000Z",
    "autoUpdate": true
  }
}
"#,
    );
    let sources = everything_answered();

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    for key in [
        "commit-helper@acme-tools",
        "pdf-kit@acme-tools",
        "eng-kit@acme-tools",
    ] {
        assert_eq!(plugin(&updates, key), UpdateState::AutoUpdates, "{key}");
    }
    assert!(
        !sources.requested().iter().any(|u| u.contains("acme-tools")),
        "{:?}",
        sources.requested()
    );
}

#[test]
fn a_settings_file_saying_auto_update_is_off_wins_over_the_marketplace_record() {
    let home = FakeHome::machine();
    home.write_template(
        ".claude/plugins/known_marketplaces.json",
        r#"{
  "acme-tools": {
    "source": { "source": "github", "repo": "acme-labs/acme-tools" },
    "installLocation": "{{path:.claude/plugins/marketplaces/acme-tools}}",
    "autoUpdate": true
  }
}
"#,
    );
    home.write(
        ".claude/settings.json",
        &json!({
            "extraKnownMarketplaces": {
                "acme-tools": {
                    "source": { "source": "github", "repo": "acme-labs/acme-tools" },
                    "autoUpdate": false
                }
            }
        })
        .to_string(),
    );
    let sources = everything_answered();

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert_eq!(
        plugin(&updates, "commit-helper@acme-tools"),
        UpdateState::Available {
            latest: "1.3.0".to_owned()
        }
    );
}

#[test]
fn anthropics_official_marketplace_auto_updates_by_default() {
    let home = FakeHome::machine();
    home.write_template(
        ".claude/plugins/installed_plugins.json",
        r#"{
  "version": 2,
  "plugins": {
    "code-review@claude-plugins-official": [
      {
        "scope": "user",
        "installPath": "{{path:.claude/plugins/cache/claude-plugins-official/code-review/1.0.0}}",
        "version": "1.0.0"
      }
    ],
    "lookalike@claude-plugins-official-ish": [
      {
        "scope": "user",
        "installPath": "{{path:.claude/plugins/cache/x/lookalike/1.0.0}}",
        "version": "1.0.0"
      }
    ]
  }
}
"#,
    );
    home.write_template(
        ".claude/plugins/known_marketplaces.json",
        r#"{
  "claude-plugins-official": {
    "source": { "source": "github", "repo": "anthropics/claude-plugins-official" },
    "installLocation": "{{path:.claude/plugins/marketplaces/claude-plugins-official}}"
  },
  "claude-plugins-official-ish": {
    "source": { "source": "github", "repo": "someone/claude-plugins-official" },
    "installLocation": "{{path:.claude/plugins/marketplaces/claude-plugins-official-ish}}"
  }
}
"#,
    );
    let sources = CannedSources::new();

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert_eq!(
        plugin(&updates, "code-review@claude-plugins-official"),
        UpdateState::AutoUpdates
    );
    // Any other marketplace is off by default, so it is asked (and here,
    // offline, can't be told).
    assert_eq!(
        plugin(&updates, "lookalike@claude-plugins-official-ish"),
        UpdateState::Unknown {
            reason: UnknownReason::Unreachable
        }
    );
    assert!(
        !sources.requested().iter().any(|u| u.contains("anthropics")),
        "{:?}",
        sources.requested()
    );
}

#[test]
fn a_plugin_from_its_own_github_repository_without_a_version_follows_its_commits() {
    let home = FakeHome::machine();
    home.write_template(
        ".claude/plugins/installed_plugins.json",
        r#"{
  "version": 2,
  "plugins": {
    "formatter@acme-tools": [
      {
        "scope": "user",
        "installPath": "{{path:.claude/plugins/cache/acme-tools/formatter/4d3c2b1a0f9e}}",
        "version": "4d3c2b1a0f9e",
        "gitCommitSha": "4d3c2b1a0f9e8d7c6b5a4f3e2d1c0b9a8f7e6d5c"
      }
    ]
  }
}
"#,
    );
    // The Skills' trees answer, so the API is still being asked.
    let sources = CannedSources::new()
        .answer(AGENT_SKILLS_TREE, tree(&[]))
        .answer(DEPLOY_SKILLS_TREE, tree(&[]))
        .answer(
            format!("{ACME_TOOLS_RAW}/.claude-plugin/marketplace.json"),
            marketplace(json!([
                { "name": "formatter", "source": { "source": "github", "repo": "acme-labs/formatter" } }
            ])),
        )
        // The repository answered, so a missing manifest at that commit
        // really is missing (not a private repository or a deleted ref).
        .answer(
            "https://api.github.com/repos/acme-labs/formatter/commits/HEAD",
            json!({ "sha": "0123456789abcdef0123456789abcdef01234567" }).to_string(),
        )
        .not_found("https://raw.githubusercontent.com/acme-labs/formatter/0123456789abcdef0123456789abcdef01234567/.claude-plugin/plugin.json");

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert_eq!(
        plugin(&updates, "formatter@acme-tools"),
        UpdateState::Available {
            latest: "0123456789ab".to_owned()
        }
    );
}

#[test]
fn a_missing_manifest_in_a_repository_that_did_not_answer_is_unknown_not_absent() {
    let home = FakeHome::machine();
    home.write_template(
        ".claude/plugins/installed_plugins.json",
        r#"{
  "version": 2,
  "plugins": {
    "formatter@acme-tools": [
      { "scope": "user", "installPath": "{{path:.claude/plugins/cache/acme-tools/formatter/1.0.0}}", "version": "1.0.0" }
    ]
  }
}
"#,
    );
    // A private repository (or a deleted ref) answers 404 everywhere.
    let sources = CannedSources::new()
        .answer(
            format!("{ACME_TOOLS_RAW}/.claude-plugin/marketplace.json"),
            marketplace(json!([
                { "name": "formatter", "version": "2.0.0", "source": { "source": "github", "repo": "acme-labs/formatter" } }
            ])),
        )
        .not_found("https://api.github.com/repos/acme-labs/formatter/commits/HEAD")
        .not_found("https://raw.githubusercontent.com/acme-labs/formatter/HEAD/.claude-plugin/plugin.json");

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert!(
        matches!(
            plugin(&updates, "formatter@acme-tools"),
            UpdateState::Unknown { .. }
        ),
        "{updates:?}"
    );
}

#[test]
fn network_failures_leave_the_state_unknown_and_never_up_to_date() {
    let home = FakeHome::machine();
    // Offline: nothing answers.
    let sources = CannedSources::new();

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert!(!updates.items.is_empty());
    for update in &updates.items {
        assert_eq!(
            update.state,
            UpdateState::Unknown {
                reason: UnknownReason::Unreachable
            },
            "{update:?}"
        );
    }
}

#[test]
fn a_malformed_or_truncated_answer_is_unknown_too() {
    let home = FakeHome::machine();
    let sources = CannedSources::new()
        .answer(AGENT_SKILLS_TREE, "not json")
        .answer(
            DEPLOY_SKILLS_TREE,
            json!({ "sha": "d".repeat(40), "truncated": true, "tree": [] }).to_string(),
        );

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    for name in ["release-notes", "sql-formatter", "legacy-deploy"] {
        assert!(
            matches!(skill(&updates, name), UpdateState::Unknown { .. }),
            "{name}"
        );
    }
}

#[test]
fn a_skill_not_from_github_or_without_a_folder_hash_is_not_compared() {
    let home = FakeHome::machine();
    home.write(
        ".agents/.skill-lock.json",
        &json!({
            "version": 3,
            "skills": {
                "release-notes": {
                    "source": "mintlify/bun.com",
                    "sourceType": "mintlify",
                    "skillPath": "SKILL.md",
                    "skillFolderHash": RELEASE_NOTES_HASH,
                },
                "sql-formatter": {
                    "source": "acme-labs/agent-skills",
                    "sourceType": "github",
                    "skillPath": "skills/sql-formatter/SKILL.md",
                    "skillFolderHash": "",
                },
                "legacy-deploy": {
                    "source": "../../etc/passwd",
                    "sourceType": "github",
                    "skillPath": "legacy-deploy/SKILL.md",
                    "skillFolderHash": RELEASE_NOTES_HASH,
                }
            }
        })
        .to_string(),
    );
    let sources = CannedSources::new();

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    for name in ["release-notes", "sql-formatter", "legacy-deploy"] {
        assert_eq!(
            skill(&updates, name),
            UpdateState::Unknown {
                reason: UnknownReason::NotComparable
            },
            "{name}"
        );
    }
    assert_eq!(skill_requests(&sources), Vec::<String>::new());
}

#[test]
fn only_allowed_hosts_are_asked_and_no_request_names_the_home_folder() {
    let home = FakeHome::machine();
    let sources = everything_answered();

    open(&home, &sources).check_item_updates().expect("checks");

    let home_path = home.path().to_string_lossy().to_string();
    let asked = sources.requested();
    assert!(!asked.is_empty());
    for url in &asked {
        let host = url
            .strip_prefix("https://")
            .and_then(|rest| rest.split('/').next())
            .unwrap_or_else(|| panic!("{url} isn't https"));
        assert!(ALLOWED_HOSTS.contains(&host), "{url}");
        assert!(!url.contains(&home_path), "{url} names the home folder");
    }
}

#[test]
fn results_are_kept_in_the_data_folder_with_a_timestamp_and_no_activity_entry() {
    let home = FakeHome::machine();
    let sources = everything_answered();
    let iskillo = open(&home, &sources);
    assert_eq!(iskillo.item_updates(), None, "nothing checked yet");

    let checked = iskillo.check_item_updates().expect("checks");

    assert_eq!(checked.checked_at, NOW);
    assert!(iskillo.data_dir().join(ITEM_UPDATES_FILE).is_file());
    // Reading them back asks nothing.
    let before = sources.requested().len();
    let kept = open(&home, &sources).item_updates().expect("kept");
    assert_eq!(sources.requested().len(), before);
    assert_eq!(kept.checked_at, checked.checked_at);
    assert_eq!(
        skill(&kept, "release-notes"),
        skill(&checked, "release-notes")
    );
    assert_eq!(iskillo.activity().expect("reads"), Vec::new());
}

#[test]
fn kept_results_name_the_items_they_are_about() {
    let home = FakeHome::machine();
    let iskillo = open(&home, &everything_answered());
    iskillo.check_item_updates().expect("checks");

    let kept = iskillo.item_updates().expect("kept");

    let release_notes = kept
        .items
        .iter()
        .find(|u| matches!(&u.item, Updatable::Skill { name, .. } if name == "release-notes"))
        .unwrap();
    assert_eq!(
        release_notes.item_ids,
        ["npx-skills:acme-labs/agent-skills/release-notes"]
    );
    let commit_helper = kept
        .items
        .iter()
        .find(|u| matches!(&u.item, Updatable::Plugin { key } if key == "commit-helper@acme-tools"))
        .unwrap();
    assert_eq!(
        commit_helper.item_ids,
        [
            "claude:commit-helper@acme-tools",
            "plugin:commit-helper@acme-tools/write-commit"
        ]
    );
}

#[test]
fn a_kept_result_about_another_version_than_the_one_installed_now_is_dropped() {
    let home = FakeHome::machine();
    let iskillo = open(&home, &everything_answered());
    iskillo.check_item_updates().expect("checks");

    // `npx skills update` ran since: the lock has the newer hash now.
    let lock = home.join(".agents/.skill-lock.json");
    let text = std::fs::read_to_string(&lock).unwrap();
    std::fs::write(&lock, text.replace(RELEASE_NOTES_HASH, NEWER_HASH)).unwrap();

    let kept = iskillo.item_updates().expect("kept");
    assert!(
        !kept
            .items
            .iter()
            .any(|u| matches!(&u.item, Updatable::Skill { name, .. } if name == "release-notes")),
        "{kept:?}"
    );
    assert_eq!(skill(&kept, "sql-formatter"), UpdateState::UpToDate);
}

#[test]
fn item_detail_shows_a_known_update_and_the_auto_update_label() {
    let home = FakeHome::machine();
    let iskillo = open(&home, &everything_answered());

    let before = iskillo
        .item_detail(
            "npx-skills:acme-labs/agent-skills/release-notes",
            Scope::Global,
        )
        .unwrap();
    assert_eq!(before.update, None, "nothing checked yet");

    iskillo.check_item_updates().expect("checks");

    let release_notes = iskillo
        .item_detail(
            "npx-skills:acme-labs/agent-skills/release-notes",
            Scope::Global,
        )
        .unwrap();
    assert_eq!(
        release_notes.update,
        Some(Update::Available {
            version: None,
            link: Some(
                "https://github.com/acme-labs/agent-skills/tree/HEAD/skills/release-notes"
                    .to_owned()
            ),
        })
    );
    let sql_formatter = iskillo
        .item_detail(
            "npx-skills:acme-labs/agent-skills/sql-formatter",
            Scope::Global,
        )
        .unwrap();
    assert_eq!(sql_formatter.update, None);
    // A Plugin's Skill shows its Plugin's update.
    let write_commit = iskillo
        .item_detail(
            "plugin:commit-helper@acme-tools/write-commit",
            Scope::Global,
        )
        .unwrap();
    assert_eq!(
        write_commit.update,
        Some(Update::Available {
            version: Some("1.3.0".to_owned()),
            link: Some(
                "https://github.com/acme-labs/acme-tools/tree/HEAD/plugins/commit-helper"
                    .to_owned()
            ),
        })
    );
}

#[test]
fn item_detail_says_when_claude_code_updates_a_plugin_by_itself() {
    let home = FakeHome::machine();
    home.write_template(
        ".claude/plugins/known_marketplaces.json",
        r#"{
  "acme-tools": {
    "source": { "source": "github", "repo": "acme-labs/acme-tools" },
    "installLocation": "{{path:.claude/plugins/marketplaces/acme-tools}}",
    "autoUpdate": true
  }
}
"#,
    );
    let iskillo = open(&home, &CannedSources::new());
    iskillo.check_item_updates().expect("checks");

    let write_commit = iskillo
        .item_detail(
            "plugin:commit-helper@acme-tools/write-commit",
            Scope::Global,
        )
        .unwrap();

    assert_eq!(write_commit.update, Some(Update::AutoUpdates));
}

#[test]
fn claude_codes_auto_update_switched_off_in_its_settings_env_means_no_label() {
    let home = FakeHome::machine();
    home.write_template(
        ".claude/plugins/known_marketplaces.json",
        r#"{
  "acme-tools": {
    "source": { "source": "github", "repo": "acme-labs/acme-tools" },
    "installLocation": "{{path:.claude/plugins/marketplaces/acme-tools}}",
    "autoUpdate": true
  }
}
"#,
    );
    home.write(
        ".claude/settings.json",
        &json!({ "env": { "DISABLE_AUTOUPDATER": "1" } }).to_string(),
    );
    let sources = everything_answered();

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    assert_eq!(
        plugin(&updates, "commit-helper@acme-tools"),
        UpdateState::Available {
            latest: "1.3.0".to_owned()
        }
    );
}

#[test]
fn a_check_asks_the_github_api_at_most_a_bounded_number_of_times() {
    let home = FakeHome::empty();
    let mut skills = serde_json::Map::new();
    for n in 0..(MOST_API_REQUESTS + 5) {
        let name = format!("skill-{n}");
        home.write(
            &format!(".agents/skills/{name}/SKILL.md"),
            &format!("---\nname: {name}\ndescription: x\n---\n"),
        );
        skills.insert(
            name,
            json!({
                "source": format!("owner-{n}/repo"),
                "sourceType": "github",
                "skillPath": "SKILL.md",
                "skillFolderHash": RELEASE_NOTES_HASH,
            }),
        );
    }
    home.write(
        ".agents/.skill-lock.json",
        &json!({ "version": 3, "skills": skills }).to_string(),
    );
    let sources = (0..(MOST_API_REQUESTS + 5)).fold(CannedSources::new(), |sources, n| {
        sources.answer(
            format!("https://api.github.com/repos/owner-{n}/repo/git/trees/HEAD?recursive=1"),
            json!({ "sha": RELEASE_NOTES_HASH, "truncated": false, "tree": [] }).to_string(),
        )
    });

    let updates = open(&home, &sources).check_item_updates().expect("checks");

    const { assert!(MOST_API_REQUESTS <= 20, "well under GitHub's 60 an hour") };
    assert_eq!(sources.requested().len(), MOST_API_REQUESTS);
    assert_eq!(updates.items.len(), MOST_API_REQUESTS + 5);
    let up_to_date = updates
        .items
        .iter()
        .filter(|u| u.state == UpdateState::UpToDate)
        .count();
    assert_eq!(up_to_date, MOST_API_REQUESTS);
    // Those past the cap weren't asked: unknown, never up to date.
    let unknown = updates
        .items
        .iter()
        .filter(|u| matches!(u.state, UpdateState::Unknown { .. }))
        .count();
    assert_eq!(unknown, 5);
}

#[test]
fn after_the_github_api_fails_once_a_check_stops_asking_it() {
    let home = FakeHome::machine();
    // Offline (or the hourly limit reached): the first API request fails.
    let sources = CannedSources::new();

    open(&home, &sources).check_item_updates().expect("checks");

    let api: Vec<String> = sources
        .requested()
        .into_iter()
        .filter(|u| u.starts_with("https://api.github.com/"))
        .collect();
    assert_eq!(api.len(), 1, "{api:?}");
}

/// The machine's Plugins with commit-helper's manifest version set to `version` upstream.
fn commit_helper_at(version: &str) -> CannedSources {
    everything_answered().answer(
        format!("{ACME_TOOLS_RAW}/plugins/commit-helper/.claude-plugin/plugin.json"),
        json!({ "name": "commit-helper", "version": version }).to_string(),
    )
}

#[test]
fn a_huge_version_upstream_is_not_comparable_and_does_not_spoil_the_kept_results() {
    let home = FakeHome::machine();
    let iskillo = open(&home, &commit_helper_at(&"9".repeat(1_100_000)));

    let updates = iskillo.check_item_updates().expect("checks");

    assert_eq!(
        plugin(&updates, "commit-helper@acme-tools"),
        UpdateState::Unknown {
            reason: UnknownReason::NotComparable
        }
    );
    let kept = iskillo.item_updates().expect("still readable");
    assert_eq!(
        skill(&kept, "release-notes"),
        UpdateState::Available {
            latest: NEWER_HASH.to_owned()
        }
    );
}

#[test]
fn a_version_with_hidden_direction_or_control_characters_is_not_comparable() {
    for version in ["1.3.0\u{202e}0.1", "1.3.0\n", "1.3.0\u{2066}"] {
        let home = FakeHome::machine();
        let updates = open(&home, &commit_helper_at(version))
            .check_item_updates()
            .expect("checks");

        assert_eq!(
            plugin(&updates, "commit-helper@acme-tools"),
            UpdateState::Unknown {
                reason: UnknownReason::NotComparable
            },
            "{version:?}"
        );
    }
}

#[test]
fn a_check_that_cannot_reach_github_keeps_what_was_known_with_when_it_was_found() {
    let home = FakeHome::machine();
    open(&home, &everything_answered())
        .check_item_updates()
        .expect("checks");

    let later = Iskillo::new(Environment {
        sources: Box::new(CannedSources::new()),
        clock: Box::new(FixedClock::at("2026-11-26T08:00:00Z")),
        ..Environment::stand_in(home.path())
    })
    .unwrap();
    let offline = later.check_item_updates().expect("checks");

    assert_eq!(offline.checked_at, "2026-11-26T08:00:00Z");
    let release_notes = offline
        .items
        .iter()
        .find(|u| matches!(&u.item, Updatable::Skill { name, .. } if name == "release-notes"))
        .unwrap();
    assert_eq!(
        release_notes.state,
        UpdateState::Available {
            latest: NEWER_HASH.to_owned()
        }
    );
    assert_eq!(release_notes.found_at.as_deref(), Some(NOW));
    assert_eq!(
        later
            .item_updates()
            .map(|kept| skill(&kept, "release-notes")),
        Some(release_notes.state.clone())
    );
}

#[test]
fn a_launch_check_is_due_only_when_the_last_one_is_old() {
    let home = FakeHome::machine();
    let at = |time: &str| {
        Iskillo::new(Environment {
            clock: Box::new(FixedClock::at(time)),
            ..Environment::stand_in(home.path())
        })
        .unwrap()
    };
    assert!(at(NOW).item_updates_due(), "never checked");

    at(NOW).check_item_updates().expect("checks");

    assert!(!at(NOW).item_updates_due());
    assert!(!at("2026-11-25T11:59:00Z").item_updates_due());
    assert!(at("2026-11-25T12:00:00Z").item_updates_due());
}

#[test]
fn a_plugin_whose_entry_needs_a_headers_helper_is_not_labelled_as_auto_updating() {
    let home = FakeHome::machine();
    home.write_template(
        ".claude/plugins/known_marketplaces.json",
        r#"{
  "acme-tools": {
    "source": { "source": "github", "repo": "acme-labs/acme-tools" },
    "installLocation": "{{path:.claude/plugins/marketplaces/acme-tools}}",
    "autoUpdate": true
  }
}
"#,
    );
    // Claude Code's own copy of the marketplace: auto-update skips an entry
    // with a headersHelper.
    home.write(
        ".claude/plugins/marketplaces/acme-tools/.claude-plugin/marketplace.json",
        &marketplace(json!([
            { "name": "commit-helper", "strict": false, "headersHelper": "/opt/bin/token.sh",
              "source": { "source": "archive", "url": "https://example.com/c.zip" } },
            { "name": "pdf-kit", "source": "./plugins/pdf-kit" },
        ])),
    );

    let updates = open(&home, &CannedSources::new())
        .check_item_updates()
        .expect("checks");

    assert!(
        matches!(
            plugin(&updates, "commit-helper@acme-tools"),
            UpdateState::Unknown { .. }
        ),
        "{updates:?}"
    );
    assert_eq!(
        plugin(&updates, "pdf-kit@acme-tools"),
        UpdateState::AutoUpdates
    );
}
