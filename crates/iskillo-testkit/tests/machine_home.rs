//! The machine-shaped fake home mirrors the layouts iskillo meets on real
//! machines. These tests pin down that shape so every core test can rely on it.

use iskillo_testkit::{FakeHome, names};
use std::fs;
use std::path::Path;

fn read_json(home: &FakeHome, rel: &str) -> serde_json::Value {
    let text = fs::read_to_string(home.join(rel)).unwrap_or_else(|e| panic!("{rel}: {e}"));
    serde_json::from_str(&text).unwrap_or_else(|e| panic!("{rel} is not JSON: {e}"))
}

#[test]
fn claude_code_settings_turn_skills_off_with_skill_overrides() {
    let home = FakeHome::machine();

    let settings = read_json(&home, ".claude/settings.json");

    assert_eq!(settings["skillOverrides"]["legacy-deploy"], "off");
}

#[test]
fn the_library_holds_real_skill_folders_recorded_in_a_v3_lock_file() {
    let home = FakeHome::machine();

    let lock = read_json(&home, ".agents/.skill-lock.json");

    assert_eq!(lock["version"], 3);
    for skill in names::LIBRARY_SKILLS {
        let folder = home.join(&format!(".agents/skills/{skill}"));
        assert!(folder.join("SKILL.md").is_file(), "{skill} has a SKILL.md");
        assert!(
            !iskillo_testkit::is_link(&folder),
            "{skill} is a real folder"
        );
        assert_eq!(
            lock["skills"][skill]["sourceType"], "github",
            "{skill} is locked"
        );
    }
    // Fields iskillo doesn't understand, which it must preserve.
    assert!(lock["dismissed"].is_object());
    assert!(lock["lastSelectedAgents"].is_array());
}

#[test]
fn claude_code_reaches_library_skills_through_relative_links() {
    let home = FakeHome::machine();

    for skill in names::LIBRARY_SKILLS {
        let link = home.join(&format!(".claude/skills/{skill}"));
        assert!(iskillo_testkit::is_link(&link), "{skill} is linked");
        assert!(link.join("SKILL.md").is_file(), "{skill}'s link resolves");
        #[cfg(unix)]
        assert_eq!(
            fs::read_link(&link).unwrap(),
            Path::new(&format!("../../.agents/skills/{skill}"))
        );
    }
}

#[test]
fn orchestra_skills_sit_in_numbered_category_folders_and_are_linked_with_absolute_links() {
    let home = FakeHome::machine();

    let lock = read_json(&home, ".orchestra/.lock.json");
    let locked = lock["skills"].as_array().expect("skills is a list");

    for (category, skill) in names::ORCHESTRA_SKILLS {
        let stored = home.join(&format!(".orchestra/skills/{category}/{skill}"));
        assert!(
            stored.join("SKILL.md").is_file(),
            "{skill} is in its category folder"
        );
        assert!(
            locked
                .iter()
                .any(|e| e["category"] == category && e["skill"] == skill),
            "{skill} is in Orchestra's lock file"
        );
        for harness_folder in [".claude/skills", ".config/opencode/skills"] {
            let link = home.join(&format!("{harness_folder}/{skill}"));
            assert!(iskillo_testkit::is_link(&link), "{link:?} is a link");
            assert!(link.join("SKILL.md").is_file(), "{link:?} resolves");
            #[cfg(unix)]
            assert_eq!(fs::read_link(&link).unwrap(), stored);
        }
    }
}

#[test]
fn some_skills_are_real_folders_inside_a_harness_folder() {
    let home = FakeHome::machine();

    for folder in names::REAL_FOLDER_SKILLS {
        let folder = home.join(folder);
        assert!(
            folder.join("SKILL.md").is_file(),
            "{folder:?} has a SKILL.md"
        );
        assert!(
            !iskillo_testkit::is_link(&folder),
            "{folder:?} is a real folder"
        );
    }
}

#[test]
fn installed_claude_code_plugins_point_into_the_plugin_cache() {
    let home = FakeHome::machine();

    let installed = read_json(&home, ".claude/plugins/installed_plugins.json");

    assert_eq!(installed["version"], 2);
    let plugins = installed["plugins"]
        .as_object()
        .expect("plugins is an object");
    assert_eq!(plugins.len(), 4);
    for (id, installs) in plugins {
        let install_path = installs[0]["installPath"].as_str().expect("an installPath");
        let manifest = Path::new(install_path).join(".claude-plugin/plugin.json");
        assert!(manifest.is_file(), "{id} has a manifest in the cache");
    }
    let marketplaces = read_json(&home, ".claude/plugins/known_marketplaces.json");
    assert_eq!(marketplaces["acme-tools"]["source"]["source"], "github");
}

#[test]
fn codex_config_is_commented_toml_with_trusted_projects_an_mcp_server_and_a_skill_off_switch() {
    let home = FakeHome::machine();

    let text = fs::read_to_string(home.join(".codex/config.toml")).unwrap();
    let config: toml::Table = toml::from_str(&text).expect("valid TOML");

    assert!(
        text.lines().any(|l| l.trim_start().starts_with('#')),
        "has comments"
    );
    for project in [names::ACME_WEB, names::NOTES_CLI] {
        let key = home.join(project).display().to_string();
        assert_eq!(
            config["projects"][&key]["trust_level"].as_str(),
            Some("trusted")
        );
    }
    assert_eq!(
        config["mcp_servers"]["weather"]["command"].as_str(),
        Some("npx")
    );
    let skill_switch = &config["skills"]["config"][0];
    assert_eq!(skill_switch["enabled"].as_bool(), Some(false));
    let path = Path::new(skill_switch["path"].as_str().unwrap());
    assert_eq!(path, home.join(".agents/skills/legacy-deploy/SKILL.md"));
    assert!(path.is_file());
}

#[test]
fn opencode_config_is_jsonc_with_comments_trailing_commas_an_mcp_server_and_a_skill_denied() {
    let home = FakeHome::machine();

    let text = fs::read_to_string(home.join(".config/opencode/opencode.jsonc")).unwrap();
    let config: serde_json::Value =
        jsonc_parser::parse_to_serde_value(&text, &Default::default()).expect("valid JSONC");

    assert!(
        text.contains("//") && text.contains("/*"),
        "has line and block comments"
    );
    assert!(
        serde_json::from_str::<serde_json::Value>(&text).is_err(),
        "is not plain JSON"
    );
    assert_eq!(config["mcp"]["servers"]["weather"]["type"], "local");
    // OpenCode's current shape: ordered rules under `permissions`, last match
    // wins (https://opencode.ai/docs/permissions/).
    assert_eq!(
        config["permissions"][0],
        serde_json::json!({ "action": "skill", "resource": "legacy-deploy", "effect": "deny" })
    );
}

#[test]
fn claude_json_lists_mcp_servers_and_projects_including_a_worktree_and_a_missing_one() {
    let home = FakeHome::machine();

    let state = read_json(&home, ".claude.json");

    assert_eq!(state["mcpServers"]["weather"]["command"], "npx");
    let projects = state["projects"]
        .as_object()
        .expect("projects is an object");
    for project in [
        names::ACME_WEB,
        names::ACME_WEB_WORKTREE,
        names::MISSING_PROJECT,
    ] {
        let key = home.join(project).display().to_string();
        assert!(projects.contains_key(&key), "missing project entry {key}");
    }
    let acme_web = &projects[&home.join(names::ACME_WEB).display().to_string()];
    assert_eq!(acme_web["mcpServers"]["acme-db"]["type"], "stdio");
}

#[test]
fn the_missing_project_is_listed_but_its_folder_does_not_exist() {
    let home = FakeHome::machine();

    assert!(home.join(names::ACME_WEB).is_dir());
    assert!(!home.join(names::MISSING_PROJECT).exists());
}

#[test]
fn the_worktree_is_a_git_worktree_of_its_main_project() {
    let home = FakeHome::machine();

    let dot_git = fs::read_to_string(home.join(names::ACME_WEB_WORKTREE).join(".git"))
        .expect("a worktree has a .git file");
    let gitdir = Path::new(
        dot_git
            .trim()
            .strip_prefix("gitdir: ")
            .expect("a gitdir line"),
    );

    let main_git = home.join(&format!("{}/.git", names::ACME_WEB));
    assert_eq!(
        gitdir,
        home.join(&format!("{}/.git/worktrees/fix-login", names::ACME_WEB))
    );
    assert_eq!(
        dunce::canonicalize(
            gitdir.join(fs::read_to_string(gitdir.join("commondir")).unwrap().trim())
        )
        .unwrap(),
        main_git
    );
}
