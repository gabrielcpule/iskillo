//! The core's facade: one object, opened over an environment.

use iskillo_core::{Environment, Error, Iskillo, Platform};
use iskillo_testkit::FakeHome;

#[test]
fn opens_over_a_fake_home_with_stand_ins() {
    let home = FakeHome::machine();

    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

    assert_eq!(iskillo.home(), home.path());
    assert_eq!(iskillo.platform(), Platform::current());
}

#[test]
fn refuses_a_home_folder_that_does_not_exist() {
    let home = FakeHome::empty();
    let missing = home.join("nobody");

    let error = Iskillo::new(Environment::stand_in(&missing)).err();

    assert!(
        matches!(&error, Some(Error::HomeNotFound(path)) if *path == missing),
        "got {error:?}"
    );
}

#[test]
fn refuses_a_home_that_is_a_file() {
    let home = FakeHome::empty();
    let file = home.write("not-a-folder", "");

    let error = Iskillo::new(Environment::stand_in(&file)).err();

    assert!(
        matches!(error, Some(Error::HomeNotFound(_))),
        "got {error:?}"
    );
}

#[test]
fn the_platform_comes_from_the_environment_not_the_machine_running_the_test() {
    let home = FakeHome::machine();
    let environment = Environment {
        platform: Platform::Windows,
        ..Environment::stand_in(home.path())
    };

    let iskillo = Iskillo::new(environment).expect("opens");

    assert_eq!(iskillo.platform(), Platform::Windows);
}

#[test]
fn the_environment_for_this_machine_is_the_users_own_home_on_this_platform() {
    // Opening reads nothing and runs nothing, so this is safe on any machine.
    let environment = Environment::for_this_machine().expect("this machine has a home");

    assert_eq!(Some(environment.home.clone()), std::env::home_dir());
    assert_eq!(environment.platform, Platform::current());
    assert!(Iskillo::new(environment).is_ok());
}

#[test]
fn the_current_platform_is_the_one_the_code_was_built_for() {
    let expected = if cfg!(target_os = "windows") {
        Platform::Windows
    } else if cfg!(target_os = "macos") {
        Platform::MacOs
    } else {
        Platform::Linux
    };

    assert_eq!(Platform::current(), expected);
}
