//! No telemetry in the app shell: the update check asks only GitHub Releases
//! for a fixed manifest (no version, platform or machine details in the
//! address), and the window itself can't contact any host.

use iskillo_core::ALLOWED_HOSTS;
use serde_json::Value;

fn config() -> Value {
    let text = std::fs::read_to_string(concat!(env!("CARGO_MANIFEST_DIR"), "/tauri.conf.json"))
        .expect("tauri.conf.json");
    serde_json::from_str(&text).expect("tauri.conf.json is JSON")
}

#[test]
fn the_update_check_asks_only_github_releases_for_a_fixed_manifest() {
    let config = config();
    let endpoints = config["plugins"]["updater"]["endpoints"]
        .as_array()
        .expect("the updater has endpoints");

    assert_eq!(
        endpoints,
        &[Value::from(
            "https://github.com/gabrielcpule/iskillo/releases/latest/download/latest.json"
        )]
    );
    for endpoint in endpoints {
        let url = endpoint.as_str().unwrap();
        assert!(iskillo_core::is_allowed(url), "{url} isn't an allowed host");
        assert!(
            !url.contains("{{"),
            "{url} would send version or platform details"
        );
    }
    assert!(ALLOWED_HOSTS.contains(&"github.com"));
}

#[test]
fn the_updater_names_a_public_key_slot() {
    // The real key comes with release signing (#39); until then a
    // placeholder keeps the plugin starting. It's only used to verify a
    // download, which iskillo never starts by itself.
    let pubkey = config()["plugins"]["updater"]["pubkey"].clone();
    assert!(pubkey.as_str().is_some_and(|k| !k.is_empty()));
}

#[test]
fn the_window_cannot_contact_any_host() {
    let config = config();
    let csp = config["app"]["security"]["csp"]
        .as_str()
        .expect("a content security policy");

    assert!(csp.contains("default-src 'self'"));
    for word in csp.split_whitespace() {
        assert!(
            !word.contains("http") && !word.contains("ws:") && word != "*",
            "the window may reach {word}"
        );
    }
}
