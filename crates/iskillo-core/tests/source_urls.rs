//! A Source's address can carry credentials: `npx skills add` from a private
//! repository records its URL in the lock as given, `https://user:token@…`
//! included. Nothing iskillo shows (the inventory, an Item's page, Check my
//! setup, Item Updates) carries the user, password or a query value (#79).

use iskillo_core::inventory::Scope;
use iskillo_core::{Environment, Iskillo};
use iskillo_testkit::FakeHome;
use serde::Serialize;

const TOKENS: [&str; 4] = [
    "deploy-bot",
    "TOKEN-SECRET-1",
    "TOKEN-SECRET-2",
    "TOKEN-SECRET-3",
];

/// The machine fixture, with legacy-deploy installed from a private
/// repository whose address holds a user, passwords and a query token.
fn home() -> FakeHome {
    let home = FakeHome::machine();
    let lock = std::fs::read_to_string(home.join(".agents/.skill-lock.json")).unwrap();
    let lock = lock
        .replace(
            r#""source": "jordan-example/deploy-skills",
      "sourceType": "github",
      "sourceUrl": "https://github.com/jordan-example/deploy-skills.git","#,
            r#""source": "https://deploy-bot:TOKEN-SECRET-1@gitlab.invalid/jordan/deploy-skills",
      "sourceType": "git",
      "sourceUrl": "https://deploy-bot:TOKEN-SECRET-2@gitlab.invalid/jordan/deploy-skills.git?private_token=TOKEN-SECRET-3","#,
        );
    assert!(lock.contains("TOKEN-SECRET-2"), "the fixture changed");
    home.write(".agents/.skill-lock.json", &lock);
    home
}

fn holds_no_token(what: &str, sent: &impl Serialize) {
    let text = serde_json::to_string(sent).unwrap();
    for token in TOKENS {
        assert!(!text.contains(token), "{what} holds {token}");
    }
}

#[test]
fn a_source_address_is_shown_without_its_credentials() {
    let home = home();
    let iskillo = Iskillo::new(Environment::stand_in(home.path())).expect("opens");

    let inventory = iskillo.inventory(Scope::Global);
    holds_no_token("inventory", &inventory);
    let sent = serde_json::to_value(&inventory).unwrap();
    let group = sent["skills"]
        .as_array()
        .unwrap()
        .iter()
        .find(|g| g["source"]["kind"] == "npxSkills" && g["items"][0]["name"] == "legacy-deploy")
        .expect("legacy-deploy's group");
    assert_eq!(
        group["source"]["url"],
        "https://gitlab.invalid/jordan/deploy-skills.git?private_token=•••"
    );
    assert_eq!(
        group["source"]["repository"],
        "https://gitlab.invalid/jordan/deploy-skills"
    );
    let id = group["items"][0]["id"].as_str().unwrap().to_owned();
    holds_no_token("item_detail", &iskillo.item_detail(&id, Scope::Global));
    holds_no_token("check_my_setup", &iskillo.check_my_setup());
    holds_no_token("item_updates", &iskillo.item_updates());
    // The id still names it for every change.
    let plan = iskillo.plan_uninstall(&id).expect("plans by id");
    holds_no_token("plan_uninstall", &plan);
}
