//! Finding the user's Projects: from Claude Code's project state, Codex's
//! trusted projects, OpenCode's own record and the folders the user added.
//! Missing folders are hidden but counted, worktrees are grouped under their
//! repo, and the list is sorted by recent use with pinned Projects first.

use iskillo_core::{Environment, FoundIn, Iskillo, ProjectError, Projects};
use iskillo_testkit::{FakeHome, names};
use std::path::Path;

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn names_of(projects: &Projects) -> Vec<&str> {
    projects.projects.iter().map(|p| p.name.as_str()).collect()
}

fn project<'a>(projects: &'a Projects, name: &str) -> &'a iskillo_core::Project {
    projects
        .projects
        .iter()
        .find(|p| p.name == name)
        .unwrap_or_else(|| panic!("no project {name} in {:?}", names_of(projects)))
}

#[test]
fn projects_come_from_every_harness_sorted_by_recent_use() {
    let home = FakeHome::machine();

    let projects = open(&home).projects();

    // OpenCode used notes-cli most recently; Claude Code used acme-web before.
    assert_eq!(names_of(&projects), ["notes-cli", "acme-web"]);
    let acme = project(&projects, "acme-web");
    assert_eq!(acme.folder.path, home.join(names::ACME_WEB));
    assert_eq!(acme.found_in, [FoundIn::ClaudeCode, FoundIn::Codex]);
    assert_eq!(acme.last_used, Some(1_780_000_000_000));
    assert!(!acme.pinned);
    let notes = project(&projects, "notes-cli");
    assert_eq!(
        notes.found_in,
        [FoundIn::ClaudeCode, FoundIn::Codex, FoundIn::OpenCode]
    );
    assert_eq!(notes.last_used, Some(1_790_000_000_000));
}

#[test]
fn codex_alone_lists_its_trusted_projects() {
    let home = FakeHome::builder().projects().codex().build();

    let projects = open(&home).projects();

    assert_eq!(names_of(&projects), ["acme-web", "notes-cli"]);
    assert!(
        projects
            .projects
            .iter()
            .all(|p| p.found_in == [FoundIn::Codex] && p.last_used.is_none())
    );
}

#[test]
fn codex_projects_that_are_not_trusted_are_left_out() {
    let home = FakeHome::builder().projects().build();
    home.write_template(
        ".codex/config.toml",
        "[projects.\"{{path:code/acme-web}}\"]\ntrust_level = \"untrusted\"\n",
    );

    assert!(open(&home).projects().projects.is_empty());
}

#[test]
fn opencode_alone_lists_the_projects_in_its_database() {
    let home = FakeHome::builder().projects().opencode().build();

    let projects = open(&home).projects();

    assert_eq!(names_of(&projects), ["notes-cli"]);
    assert_eq!(projects.projects[0].found_in, [FoundIn::OpenCode]);
}

#[test]
fn opencodes_database_is_only_read() {
    let home = FakeHome::builder().projects().opencode().build();
    let db = home.join(names::OPENCODE_DB);
    let before = std::fs::read(&db).expect("db");
    let folder = db.parent().expect("folder").to_path_buf();
    let listing = || {
        let mut names: Vec<_> = std::fs::read_dir(&folder)
            .expect("folder")
            .map(|e| e.expect("entry").file_name())
            .collect();
        names.sort();
        names
    };
    let files = listing();

    open(&home).projects();

    assert_eq!(std::fs::read(&db).expect("db"), before);
    // No -wal or -shm files left behind next to it.
    assert_eq!(listing(), files);
}

#[test]
fn missing_folders_are_hidden_but_counted() {
    let home = FakeHome::machine();

    let projects = open(&home).projects();

    assert!(!names_of(&projects).contains(&"old-prototype"));
    assert_eq!(projects.missing.len(), 1);
    assert_eq!(projects.missing[0].path, home.join(names::MISSING_PROJECT));
}

#[test]
fn worktrees_are_grouped_under_their_repo() {
    let home = FakeHome::machine();

    let projects = open(&home).projects();

    assert!(!names_of(&projects).contains(&"fix-login"));
    let acme = project(&projects, "acme-web");
    assert_eq!(acme.worktrees.len(), 1);
    assert_eq!(acme.worktrees[0].name, "fix-login");
    assert_eq!(
        acme.worktrees[0].folder.path,
        home.join(names::ACME_WEB_WORKTREE)
    );
    assert!(project(&projects, "notes-cli").worktrees.is_empty());
}

#[test]
fn a_worktree_whose_repo_is_not_listed_brings_its_repo_in() {
    let home = FakeHome::builder().projects().build();
    home.write_template(
        ".claude.json",
        r#"{ "projects": { "{{path:code/acme-web/.claude/worktrees/fix-login}}": { "lastStartTime": 5 } } }"#,
    );

    let projects = open(&home).projects();

    assert_eq!(names_of(&projects), ["acme-web"]);
    assert_eq!(projects.projects[0].worktrees[0].name, "fix-login");
    assert_eq!(projects.projects[0].last_used, Some(5));
}

#[test]
fn the_home_folder_itself_is_not_a_project() {
    let home = FakeHome::builder().projects().build();
    home.write_template(
        ".claude.json",
        r#"{ "projects": { "{{path:}}": {}, "{{path:code/notes-cli}}": {} } }"#,
    );

    assert_eq!(names_of(&open(&home).projects()), ["notes-cli"]);
}

#[test]
fn an_added_folder_is_listed_and_remembered_in_iskillos_data_folder() {
    let home = FakeHome::machine();
    home.write("work/side-quest/README.md", "# side quest\n");
    let iskillo = open(&home);

    iskillo
        .add_project(&home.join("work/side-quest"))
        .expect("adds");

    let projects = open(&home).projects();
    let added = project(&projects, "side-quest");
    assert_eq!(added.found_in, [FoundIn::Added]);
    assert!(
        iskillo.data_dir().join("projects.json").is_file(),
        "kept in iskillo's own data folder"
    );
    // Nothing a Harness reads was touched.
    assert!(
        !std::fs::read_to_string(home.join(".claude.json"))
            .unwrap()
            .contains("side-quest")
    );
}

#[test]
fn adding_something_that_is_not_a_folder_is_refused() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let missing = iskillo.add_project(&home.join("nowhere"));
    let home_itself = iskillo.add_project(home.path());

    assert!(matches!(missing, Err(ProjectError::NotAFolder(_))));
    assert!(matches!(home_itself, Err(ProjectError::HomeFolder)));
    assert!(!iskillo.data_dir().join("projects.json").exists());
}

#[test]
fn forgetting_an_added_folder_takes_it_off_the_list() {
    let home = FakeHome::machine();
    home.write("work/side-quest/README.md", "# side quest\n");
    let iskillo = open(&home);
    let folder = home.join("work/side-quest");
    iskillo.add_project(&folder).expect("adds");

    iskillo.forget_project(&folder).expect("forgets");

    assert!(!names_of(&iskillo.projects()).contains(&"side-quest"));
}

#[test]
fn pinned_projects_come_first_and_stay_pinned() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    iskillo
        .pin_project(&home.join(names::ACME_WEB), true)
        .expect("pins");

    let projects = open(&home).projects();
    assert_eq!(names_of(&projects), ["acme-web", "notes-cli"]);
    assert!(project(&projects, "acme-web").pinned);

    iskillo
        .pin_project(&home.join(names::ACME_WEB), false)
        .expect("unpins");
    assert_eq!(names_of(&iskillo.projects()), ["notes-cli", "acme-web"]);
}

#[test]
fn a_projects_file_that_cannot_be_read_counts_as_none() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    let file = iskillo.data_dir().join("projects.json");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, "not json").unwrap();

    assert_eq!(names_of(&iskillo.projects()), ["notes-cli", "acme-web"]);
    assert!(Path::new(&file).is_file());
}
