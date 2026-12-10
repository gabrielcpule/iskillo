//! Check my setup says how far it has got while it runs (#98), so the app can
//! show "Checked 40 of 203" instead of a line that looks stuck. What it says
//! names what it's reading only as the lists show it, never by path.

use iskillo_core::{Environment, Iskillo, SetupProgress};
use iskillo_testkit::{FakeHome, names};

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

fn progress_of(iskillo: &Iskillo) -> (Vec<SetupProgress>, iskillo_core::SetupCheck) {
    let mut said = Vec::new();
    let check = iskillo.check_my_setup_with(&mut |p| said.push(p.clone()));
    (said, check)
}

#[test]
fn it_counts_up_to_everything_it_read_once_each_and_ends_done() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let (said, check) = progress_of(&iskillo);

    let total = said[0].total;
    assert!(total > 0);
    assert_eq!(said[0].checked, 0, "it starts with nothing checked");
    assert!(
        said.iter().all(|p| p.total == total),
        "the total never moves"
    );
    let counts: Vec<usize> = said.iter().map(|p| p.checked).collect();
    assert_eq!(counts, (0..=total).collect::<Vec<_>>(), "one step each");
    assert_eq!(
        said.last(),
        Some(&SetupProgress {
            checked: total,
            total,
            reading: None
        })
    );
    assert!(said[..total].iter().all(|p| p.reading.is_some()));
    // Everything counted as checked, whole or in part, was counted here.
    assert!(check.items_checked + check.items_partly_checked <= total);
}

#[test]
fn the_check_is_the_same_with_or_without_progress() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let (_, with) = progress_of(&iskillo);

    assert_eq!(with, iskillo.check_my_setup());
}

#[test]
fn it_names_what_it_reads_as_the_lists_do_never_by_path() {
    let home = FakeHome::machine();
    let iskillo = open(&home);

    let (said, _) = progress_of(&iskillo);

    let reading: Vec<&str> = said.iter().filter_map(|p| p.reading.as_deref()).collect();
    for name in &reading {
        assert!(
            !name.contains('/') && !name.contains('\\'),
            "{name} is a name, not a path"
        );
        assert!(!name.contains("fixture-secret"), "{name} holds no secret");
    }
    // A Skill, an MCP Server and a Project's own Skill, by their names.
    for expected in [
        names::ACME_WEB_CLAUDE_SKILL,
        names::LIBRARY_SKILLS[0],
        "weather",
        "acme-db",
    ] {
        assert!(reading.contains(&expected), "{expected} in {reading:?}");
    }
}

#[test]
fn with_nothing_installed_it_says_it_is_done_at_once() {
    let home = FakeHome::empty();
    let iskillo = open(&home);

    let (said, _) = progress_of(&iskillo);

    assert_eq!(
        said,
        vec![SetupProgress {
            checked: 0,
            total: 0,
            reading: None
        }]
    );
}
