//! For the commands' tests (#51): a home whose settings can't be parsed, each
//! on a line holding a fake secret, and the check that nothing the UI is sent
//! carries any of it.

use iskillo_testkit::{FakeHome, names};
use serde::Serialize;

const SECRET: &str = "FAKE-SECRET-";

/// The machine fixture with every AI tool's settings broken, Everywhere and
/// in its Projects.
pub(crate) fn home() -> FakeHome {
    let home = FakeHome::machine();
    let toml = |tag: &str| format!("[mcp_servers.demo]\nbearer_token = \"{SECRET}{tag}\" oops\n");
    let json = |tag: &str| format!("{{\n  \"env\": {{\"KEY\": \"{SECRET}{tag}\" oops}}\n}}\n");
    let jsonc = |tag: &str| {
        format!("{{\n  // settings\n  \"env\": {{\"KEY\": \"{SECRET}{tag}\" oops}}\n}}\n")
    };
    let acme = names::ACME_WEB;
    home.write(".codex/config.toml", &toml("cx01"));
    home.write(".claude/settings.json", &json("cc01"));
    home.write(".claude.json", &json("cc02"));
    home.write(".claude/plugins/installed_plugins.json", &json("cc03"));
    home.write(".config/opencode/opencode.jsonc", &jsonc("oc01"));
    home.write(&format!("{acme}/.codex/config.toml"), &toml("cx02"));
    home.write(&format!("{acme}/.claude/settings.json"), &json("cc04"));
    home.write(
        &format!("{acme}/.claude/settings.local.json"),
        &json("cc05"),
    );
    home.write(&format!("{acme}/.mcp.json"), &json("cc06"));
    home.write(
        &format!("{}/opencode.jsonc", names::NOTES_CLI),
        &jsonc("oc02"),
    );
    home
}

/// Panics if `sent`, as the UI gets it or as it would be logged (`{:?}`),
/// carries any broken file's text.
pub(crate) fn assert_clean(what: &str, sent: &(impl Serialize + std::fmt::Debug)) {
    let serialized = serde_json::to_string(sent).expect("serializes");
    for words in [serialized, format!("{sent:?}")] {
        assert!(
            !words.contains(SECRET) && !words.contains("oops"),
            "{what} quotes a broken settings file: {words}"
        );
    }
}

/// Everywhere, and each Project in the fixture, as the UI names them.
pub(crate) fn projects(home: &FakeHome) -> [Option<String>; 3] {
    [
        None,
        Some(home.join(names::ACME_WEB).display().to_string()),
        Some(home.join(names::NOTES_CLI).display().to_string()),
    ]
}
