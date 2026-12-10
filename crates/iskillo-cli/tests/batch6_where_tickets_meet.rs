//! Where batch 6's tickets meet, from the CLI (added from the batch 6 merge
//! review): `iskillo clear-history` (#45), with its own core as another
//! process would have, while the app holds kept plans (#79), and while a
//! Check my setup with progress (#98) is running.

use iskillo_core::{Environment, Harness, Iskillo, Scope, WriteError};
use iskillo_testkit::FakeHome;

fn cli(home: &FakeHome, args: &[&str]) -> (i32, String, String) {
    let (mut stdout, mut stderr) = (Vec::new(), Vec::new());
    let code = iskillo_cli::run(
        std::iter::once(&"iskillo").chain(args),
        || Ok(Environment::stand_in(home.path())),
        &mut stdout,
        &mut stderr,
    );
    (
        code,
        String::from_utf8(stdout).unwrap(),
        String::from_utf8(stderr).unwrap(),
    )
}

#[test]
fn the_cli_clears_history_while_the_app_holds_kept_plans() {
    let home = FakeHome::machine();
    let app = Iskillo::new(Environment::stand_in(home.path())).unwrap();
    let earlier = app
        .apply(
            &app.plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
                .unwrap(),
        )
        .unwrap();
    // The app shows an Uninstall and a bulk change, unanswered.
    let uninstall = app.plan_uninstall("legacy-deploy").unwrap();
    let bulk = app.plan_bulk_turn(
        &[("release-notes".to_owned(), Harness::ClaudeCode)],
        Scope::Global,
        false,
    );

    let (code, stdout, stderr) = cli(&home, &["clear-history"]);
    assert_eq!(code, 0, "{stdout}{stderr}");

    let uninstalled = app.uninstall(&uninstall).expect("kept Uninstall applies");
    assert!(!home.join(".agents/skills/legacy-deploy").exists());
    app.undo(uninstalled.id).expect("and undoes");
    assert!(home.join(".agents/skills/legacy-deploy").is_dir());
    let turned = app.apply(&bulk.plan).expect("kept bulk applies");
    app.undo(turned.id).expect("and undoes");
    assert_eq!(
        app.undo(earlier.id).unwrap_err(),
        WriteError::HistoryCleared(earlier.id)
    );
}

#[test]
fn clear_history_during_a_check_my_setup_changes_nothing_it_finds() {
    let home = FakeHome::machine();
    let app = Iskillo::new(Environment::stand_in(home.path())).unwrap();
    app.apply(
        &app.plan_turn("csv-wrangler", Harness::ClaudeCode, Scope::Global, false)
            .unwrap(),
    )
    .unwrap();
    let pin = app
        .plan_pin("release-notes", Harness::ClaudeCode)
        .or_else(|_| app.plan_pin("release-notes", Harness::Codex))
        .unwrap();
    app.apply(&pin).unwrap();
    let uninstall = app.plan_uninstall("legacy-deploy").unwrap();
    app.uninstall(&uninstall).unwrap();

    let quiet = serde_json::to_value(app.check_my_setup()).unwrap();

    let mut cleared = false;
    let mut events = 0;
    let during = app.check_my_setup_with(&mut |_| {
        events += 1;
        if !cleared && events == 2 {
            let (code, stdout, stderr) = cli(&home, &["clear-history"]);
            assert_eq!(code, 0, "{stdout}{stderr}");
            assert!(stdout.contains('3'), "{stdout}");
            cleared = true;
        }
    });
    assert!(cleared, "the clear ran mid-check");
    assert_eq!(serde_json::to_value(&during).unwrap(), quiet);
    // And a check after it finds the same.
    assert_eq!(serde_json::to_value(app.check_my_setup()).unwrap(), quiet);
}
