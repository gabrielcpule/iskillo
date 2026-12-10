//! The release build's configuration (#39): the updater key is a real
//! minisign public key, updater artifacts are made only by the release
//! overlay (so `pnpm tauri build` keeps working without the private key), and
//! the licence texts and third-party notices ship inside every installer.

use serde_json::Value;
use std::path::Path;

const TAURI_DIR: &str = env!("CARGO_MANIFEST_DIR");

fn json(name: &str) -> Value {
    let path = Path::new(TAURI_DIR).join(name);
    let text = std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{name} exists"));
    serde_json::from_str(&text).unwrap_or_else(|_| panic!("{name} is JSON"))
}

/// Standard base64 with padding, as `tauri signer generate` writes it.
fn base64(text: &str) -> Vec<u8> {
    const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut bits = 0u32;
    let mut count = 0;
    let mut out = Vec::new();
    for byte in text.trim().bytes().take_while(|&b| b != b'=') {
        let value = ALPHABET
            .iter()
            .position(|&a| a == byte)
            .expect("only base64 characters") as u32;
        bits = (bits << 6) | value;
        count += 6;
        if count >= 8 {
            count -= 8;
            out.push((bits >> count) as u8);
        }
    }
    out
}

#[test]
fn the_updater_key_is_a_minisign_public_key() {
    let pubkey = json("tauri.conf.json")["plugins"]["updater"]["pubkey"].clone();
    let decoded = String::from_utf8(base64(pubkey.as_str().expect("a pubkey string")))
        .expect("the key file is text");
    let mut lines = decoded.lines();

    let comment = lines.next().expect("a comment line");
    assert!(
        comment.starts_with("untrusted comment: minisign public key: "),
        "not a minisign public key: {comment}"
    );
    // Algorithm (2 bytes, "Ed"), key id (8), Ed25519 public key (32).
    let key = base64(lines.next().expect("a key line"));
    assert_eq!(key.len(), 42);
    assert_eq!(&key[..2], b"Ed");
    let key_id: String = key[2..10]
        .iter()
        .rev()
        .map(|b| format!("{b:02X}"))
        .collect();
    assert!(comment.ends_with(&key_id), "the comment names the key id");
}

#[test]
fn only_the_release_overlay_makes_updater_artifacts() {
    let base = json("tauri.conf.json");
    assert!(
        base["bundle"].get("createUpdaterArtifacts").is_none(),
        "a local `tauri build` would need the private key"
    );

    let overlay = json("tauri.release.conf.json");
    assert_eq!(
        overlay["bundle"]["createUpdaterArtifacts"],
        Value::from(true)
    );
    // The overlay adds updater artifacts and nothing that changes what the
    // app reaches: no other plugin settings, no window or security changes.
    let keys: Vec<&String> = overlay.as_object().unwrap().keys().collect();
    assert_eq!(keys, ["build", "bundle"]);
    assert_eq!(overlay["bundle"].as_object().unwrap().len(), 1);
}

#[test]
fn the_release_build_runs_no_frontend_build_with_the_secrets() {
    // release.yml builds the UI in a step with no secrets; the overlay stops
    // `tauri build`, which has the signing keys, from building it again.
    let overlay = json("tauri.release.conf.json");
    assert_eq!(
        overlay["build"],
        serde_json::json!({ "beforeBuildCommand": "" })
    );
    // A local `pnpm tauri build` still builds the UI first.
    let base = json("tauri.conf.json");
    assert_eq!(
        base["build"]["beforeBuildCommand"],
        Value::from("pnpm --dir ../ui build")
    );
}

#[test]
fn installers_carry_the_licences_and_third_party_notices() {
    let resources = json("tauri.conf.json")["bundle"]["resources"].clone();
    let resources = resources.as_object().expect("resources as a map");
    for name in ["LICENSE-MIT", "LICENSE-APACHE", "THIRD-PARTY-NOTICES.md"] {
        let (source, _) = resources
            .iter()
            .find(|(_, target)| target.as_str() == Some(name))
            .unwrap_or_else(|| panic!("{name} is bundled"));
        assert!(
            Path::new(TAURI_DIR).join(source).is_file(),
            "{source} exists"
        );
    }
}
