//! First launch: iskillo notices it hasn't been opened before, so the app
//! can show the walkthrough, and remembers in its own data folder once the
//! walkthrough is closed. Nothing of any AI tool's is touched.

use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::FakeHome;

fn open(home: &FakeHome) -> Iskillo {
    Iskillo::new(Environment::stand_in(home.path())).expect("opens")
}

#[test]
fn it_is_the_first_launch_until_the_walkthrough_is_closed() {
    let home = FakeHome::machine();
    let iskillo = open(&home);
    assert!(iskillo.first_launch());

    iskillo.close_walkthrough().expect("remembers");

    assert!(!iskillo.first_launch());
    assert!(!open(&home).first_launch(), "remembered across launches");
}

#[test]
fn the_flag_lives_only_in_iskillos_data_folder() {
    let home = FakeHome::empty();
    let iskillo = open(&home);

    iskillo.close_walkthrough().expect("remembers");

    let files = walk(home.path());
    assert!(!files.is_empty());
    for file in files {
        assert!(
            file.starts_with(iskillo.data_dir()),
            "{file:?} is outside the data folder"
        );
    }
}

fn walk(dir: &std::path::Path) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for entry in std::fs::read_dir(dir).unwrap() {
        let path = entry.unwrap().path();
        if path.is_dir() {
            files.extend(walk(&path));
        } else {
            files.push(path);
        }
    }
    files
}
