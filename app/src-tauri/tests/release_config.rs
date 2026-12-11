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

// ---- Which platforms a release builds (#115) ------------------------------
//
// v0.1 ships Linux installers only. The macOS and Windows matrix entries stay
// in release.yml, commented out; docs/agents/releasing.md lists what turning
// them back on changes. These read release.yml and scripts/check-updater.sh
// as text (no YAML parser in the workspace), skipping comment lines.

fn repo_file(path: &str) -> String {
    let path = Path::new(TAURI_DIR).join("../..").join(path);
    std::fs::read_to_string(&path).unwrap_or_else(|_| panic!("{} exists", path.display()))
}

/// The lines of a file that aren't YAML or shell comments.
fn live_lines(text: &str) -> impl Iterator<Item = &str> {
    text.lines()
        .filter(|line| !line.trim_start().starts_with('#'))
}

/// One job of release.yml (`  <name>:` under `jobs:`), comment lines left out.
fn release_job(name: &str) -> Vec<String> {
    let text = repo_file(".github/workflows/release.yml");
    let header = format!("  {name}:");
    let mut lines = live_lines(&text)
        .skip_while(|line| *line != header)
        .skip(1)
        .take_while(|line| line.is_empty() || line.starts_with("   "));
    let first = lines.next();
    assert!(first.is_some(), "release.yml has a `{name}` job");
    first.into_iter().chain(lines).map(str::to_owned).collect()
}

/// The Rust targets a release.yml job's matrix builds.
fn matrix_targets(job: &str) -> Vec<String> {
    targets_in(&release_job(job))
}

/// The `target:` values in matrix lines, whether the key comes first in its
/// entry (`- target: …`) or not; `${{ matrix.target }}` uses are skipped.
fn targets_in(lines: &[String]) -> Vec<String> {
    matrix_values(lines, "target")
}

/// The values of `key:` in matrix lines, wherever the key is in its entry,
/// with any trailing ` # comment` left out; `${{ matrix.<key> }}` uses are
/// skipped.
fn matrix_values(lines: &[String], key: &str) -> Vec<String> {
    let prefix = format!("{key}: ");
    lines
        .iter()
        .map(|line| line.trim_start())
        .map(|line| line.strip_prefix("- ").unwrap_or(line))
        .filter_map(|line| line.strip_prefix(prefix.as_str()))
        .map(|value| value.split(" #").next().unwrap_or(value).trim())
        .filter(|value| !value.starts_with("${{"))
        .map(str::to_owned)
        .collect()
}

#[test]
fn a_target_is_found_wherever_it_is_in_its_matrix_entry() {
    let lines: Vec<String> = [
        "          - name: Linux x64",
        "            target: x86_64-unknown-linux-gnu",
        "          - target: aarch64-apple-darwin",
        "            os: macos-latest",
        "          target: ${{ matrix.target }}",
    ]
    .map(str::to_owned)
    .to_vec();
    assert_eq!(
        targets_in(&lines),
        ["x86_64-unknown-linux-gnu", "aarch64-apple-darwin"]
    );
}

/// One step of a release.yml job (from `- name: <name>` to the next step).
fn release_step(job: &str, name: &str) -> Vec<String> {
    let lines = release_job(job);
    let header = format!("- name: {name}");
    let start = lines
        .iter()
        .position(|line| line.trim_start() == header)
        .unwrap_or_else(|| panic!("release.yml's `{job}` job has a step `{name}`"));
    let indent = lines[start].len() - lines[start].trim_start().len();
    let step = std::iter::once(&lines[start]).chain(
        lines[start + 1..]
            .iter()
            .take_while(|line| line.is_empty() || line.len() - line.trim_start().len() > indent),
    );
    step.cloned().collect()
}

/// Every Apple secret the macOS build signs and notarises with.
const APPLE_SECRETS: [&str; 6] = [
    "APPLE_CERTIFICATE",
    "APPLE_CERTIFICATE_PASSWORD",
    "APPLE_SIGNING_IDENTITY",
    "APPLE_ID",
    "APPLE_PASSWORD",
    "APPLE_TEAM_ID",
];

/// The updater platform (a key in latest.json) a Rust target installs on.
fn updater_platform(target: &str) -> &'static str {
    match target {
        "aarch64-apple-darwin" => "darwin-aarch64",
        "x86_64-apple-darwin" => "darwin-x86_64",
        "x86_64-unknown-linux-gnu" => "linux-x86_64",
        "x86_64-pc-windows-msvc" => "windows-x86_64",
        other => panic!("no updater platform known for {other}"),
    }
}

#[test]
fn v0_1_releases_build_linux_only() {
    assert_eq!(
        matrix_targets("build"),
        ["x86_64-unknown-linux-gnu"],
        "v0.1 ships Linux installers only (#115); docs/agents/releasing.md says how to turn macOS back on"
    );
}

#[test]
fn the_dry_run_builds_what_a_release_builds() {
    assert_eq!(matrix_targets("dry-run"), matrix_targets("build"));
}

#[test]
fn the_manifest_check_expects_exactly_the_platforms_built() {
    let script = repo_file("scripts/check-updater.sh");
    let line = live_lines(&script)
        .find_map(|line| line.strip_prefix("platforms=("))
        .expect("check-updater.sh lists its platforms");
    let mut expected: Vec<&str> = line
        .strip_suffix(')')
        .expect("on one line")
        .split_whitespace()
        .collect();
    expected.sort_unstable();

    let mut built: Vec<&str> = matrix_targets("build")
        .iter()
        .map(|target| updater_platform(target))
        .collect();
    built.sort_unstable();
    assert_eq!(expected, built);
}

#[test]
fn the_apple_secrets_are_read_only_when_macos_is_built() {
    let macos = matrix_targets("build")
        .iter()
        .any(|target| target.ends_with("-apple-darwin"));
    let reads_apple = release_job("build")
        .iter()
        .any(|line| line.contains("secrets.APPLE_"));
    assert_eq!(
        reads_apple, macos,
        "the build job reads the Apple secrets exactly when it builds macOS"
    );
    // Each step that needs them reads all six, or none: a half turned-back-on
    // macOS would build unsigned or skip the secrets check.
    for step in [
        "Check the release secrets are set",
        "Build, sign and upload to the draft",
    ] {
        let lines = release_step("build", step);
        // `name` is a secret's name in the workflow, never its value.
        for name in APPLE_SECRETS {
            let env = format!("{name}: ");
            let read = format!("secrets.{name} ");
            let reads = lines
                .iter()
                .any(|line| line.trim_start().starts_with(&env) && line.contains(&read));
            assert_eq!(
                reads, macos,
                "`{step}` reads {name} exactly when the release builds macOS"
            );
        }
    }
    // The dry run never touches the release environment's secrets.
    assert!(
        !release_job("dry-run")
            .iter()
            .any(|line| line.contains("secrets.")),
        "the dry run reads no secrets"
    );
}

// ---- The Linux build's glibc floor (#103) ---------------------------------
//
// The Linux installers are built inside an Ubuntu 22.04 container on a
// current runner, so they need at most glibc 2.35 and run on Ubuntu 22.04
// and Debian 12. docs/agents/releasing.md ("The Linux build container") says
// how to bump the image's digest, which Dependabot can't.

/// The glibc version the Linux installers may need at most.
const GLIBC_FLOOR: &str = "2.35";

/// A Docker Hub image pinned by its digest: `<name>@sha256:<64 hex digits>`.
fn is_pinned_by_digest(image: &str) -> bool {
    image.split_once("@sha256:").is_some_and(|(name, digest)| {
        !name.is_empty()
            && !name.contains(':')
            && digest.len() == 64
            && digest
                .bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase())
    })
}

#[test]
fn an_image_counts_as_pinned_only_by_a_full_digest() {
    let digest = "b000e69a50ff940390233025e7a337fb8469b509e2334fa4d018ac30f3e18cdb";
    assert!(is_pinned_by_digest(&format!("ubuntu@sha256:{digest}")));
    assert!(!is_pinned_by_digest("ubuntu:22.04"));
    assert!(!is_pinned_by_digest(&format!(
        "ubuntu@sha256:{}",
        &digest[..12]
    )));
    assert!(!is_pinned_by_digest(&format!(
        "ubuntu:22.04@sha256:{digest}"
    )));
}

#[test]
fn linux_builds_run_in_the_same_pinned_ubuntu_22_04_container() {
    let workflow = repo_file(".github/workflows/release.yml");
    for job in ["build", "dry-run"] {
        let lines = release_job(job);
        assert!(
            lines
                .iter()
                .any(|line| line.trim_start() == "container: ${{ matrix.container }}"),
            "`{job}` runs in its matrix entry's container"
        );
        let linux = matrix_targets(job)
            .iter()
            .filter(|target| target.ends_with("-linux-gnu"))
            .count();
        let images = matrix_values(&lines, "container");
        assert_eq!(
            images.len(),
            linux,
            "every Linux entry of `{job}` names its container"
        );
        for image in &images {
            assert!(
                is_pinned_by_digest(image),
                "`{job}`'s container {image} is pinned by digest"
            );
            // The tag rides in a comment, as actions carry their version.
            let tagged = format!("container: {image} # ubuntu:22.04");
            assert!(
                workflow.lines().any(|line| line.trim_start() == tagged),
                "`{job}`'s container says it is ubuntu:22.04"
            );
        }
    }
    assert_eq!(
        matrix_values(&release_job("dry-run"), "container"),
        matrix_values(&release_job("build"), "container"),
        "the dry run builds in the release's container"
    );
    // The runner image being retired was the reason for #103: the container
    // holds the old glibc, so the runner itself can be a current one.
    assert!(
        !live_lines(&workflow).any(|line| line.contains("ubuntu-22.04")),
        "no job runs on the retiring ubuntu-22.04 runner"
    );
}

#[test]
fn each_linux_build_checks_its_glibc_floor() {
    for job in ["build", "dry-run"] {
        let lines = release_job(job);
        let linux = matrix_targets(job)
            .iter()
            .filter(|target| target.ends_with("-linux-gnu"))
            .count();
        assert_eq!(
            matrix_values(&lines, "glibc"),
            vec![format!("\"{GLIBC_FLOOR}\""); linux],
            "every Linux entry of `{job}` names the glibc floor"
        );
        let step = release_step(job, "Check the Linux build's glibc floor");
        let keyed = |key: &str| -> Vec<&str> {
            step.iter()
                .map(|line| line.trim_start())
                .filter(|line| line.starts_with(key))
                .collect()
        };
        // Exactly on Linux: not skipped by a stray `false &&`, not widened.
        assert_eq!(
            keyed("if:"),
            ["if: runner.os == 'Linux'"],
            "`{job}` checks the floor on Linux, always"
        );
        assert!(
            keyed("continue-on-error").is_empty(),
            "`{job}`'s floor check fails the job"
        );
        // The floor comes from the matrix, so it can't drift from `glibc`.
        assert_eq!(
            keyed("GLIBC:"),
            ["GLIBC: ${{ matrix.glibc }}"],
            "`{job}` checks against its matrix entry's floor"
        );
        let call: Vec<&String> = step
            .iter()
            .filter(|line| line.contains("scripts/check-glibc.sh"))
            .collect();
        assert_eq!(call.len(), 1, "`{job}` runs scripts/check-glibc.sh once");
        for file in [
            "iskillo-app",
            "bundle/appimage/*.AppImage",
            "bundle/deb/*.deb",
        ] {
            assert!(call[0].contains(file), "`{job}`'s floor check reads {file}");
        }
        // After the build, and before the attestations (`build`) or the
        // artifact (`dry-run`). In a tag run tauri-action has already
        // uploaded the installers to the draft by then, so a failed run's
        // draft is never published (docs/agents/releasing.md).
        let position = |name: &str| {
            lines
                .iter()
                .position(|line| line.trim_start().starts_with(name))
                .unwrap_or_else(|| panic!("`{job}` has `{name}`"))
        };
        let check = position("- name: Check the Linux build's glibc floor");
        let built = position("uses: tauri-apps/tauri-action@");
        let leaves = if job == "build" {
            position("- uses: actions/attest@")
        } else {
            position("- uses: actions/upload-artifact@")
        };
        assert!(
            built < check && check < leaves,
            "`{job}` checks after the build, before the attestations or the artifact"
        );
    }
}

#[test]
fn the_docs_name_the_glibc_floor() {
    for doc in ["docs/agents/releasing.md", "docs/architecture/releases.md"] {
        let text = repo_file(doc);
        assert!(
            text.contains(&format!("glibc {GLIBC_FLOOR}")),
            "{doc} names the glibc floor"
        );
        assert!(
            text.contains("Ubuntu 22.04"),
            "{doc} names the build container"
        );
    }
}
