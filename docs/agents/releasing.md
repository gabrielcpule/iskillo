# Releasing iskillo

> The maintainer's runbook. Contributors don't need it; see [CONTRIBUTING.md](../../.github/CONTRIBUTING.md).

A `v*` tag runs [`.github/workflows/release.yml`](../../.github/workflows/release.yml). It builds the installers, signs them, uploads them to a **draft** GitHub Release with the updater's `latest.json` and build attestations, and checks the result. Nothing is published until you publish the draft by hand.

**v0.1 ships Linux installers only** ([#115](https://github.com/gabrielcpule/iskillo/issues/115), which links the decision report). macOS and Windows stay in the code and in CI: every push to `main` and `verify/**` builds and tests them. Their release builds are still in `release.yml`, commented out in blocks marked "OFF for v0.1". They come back after v0.1, macOS first: see [Turning macOS back on](#turning-macos-back-on) and [Turning Windows back on](#turning-windows-back-on).

| Platform | Installers | Signing |
|---|---|---|
| Linux x64 (built in an Ubuntu 22.04 container, so it needs glibc 2.35 at most: Ubuntu 22.04, Debian 12 and newer; see [The Linux build container](#the-linux-build-container)) | `.AppImage`, `.deb`, `.rpm` | None: Linux doesn't require it. Users verify with the attestations; an AppImage could also carry a GPG signature ([Tauri](https://v2.tauri.app/distribute/sign/linux/)), not set up |
| macOS, Apple silicon and Intel (one build each): **off for v0.1** | `.dmg`, and `.app.tar.gz` for the updater | Developer ID, notarised and stapled |
| Windows x64: **off for v0.1** | NSIS `-setup.exe` (per-user, no admin rights) | Unsigned when it returns, until [#99](https://github.com/gabrielcpule/iskillo/issues/99) |

Each updater file also gets an updater signature (`.sig`) made with iskillo's own key, listed in `latest.json`. v0.1 never downloads or installs an update: its update check only reads `latest.json` and tells the user a new version exists, and they download the installer from Releases by hand. What they can check a download with is the build attestation (`gh attestation verify <file> --repo gabrielcpule/iskillo`); the updater signatures matter only once a later version installs updates itself. Every installer bundles `LICENSE-MIT`, `LICENSE-APACHE` and `THIRD-PARTY-NOTICES.md` (`bundle.resources` in `tauri.conf.json`): the licences of the bundled crates and fonts ask for their notices to travel with the binary, and a release asset could be separated from it.

## One-time setup

### 1. The updater key

Already done. The public key is in `app/src-tauri/tauri.conf.json` → `plugins.updater.pubkey` (minisign key id `8FB5696F523E581A`). Keep the private key and its password backed up offline, outside GitHub: a GitHub secret can't be read back, and "if you lose this key you will NOT be able to publish new updates to the users that have the app already installed" ([Tauri updater](https://v2.tauri.app/plugin/updater/#signing-updates)).

### 2. The `release` environment and its secrets

Settings → Environments → New environment, named `release`:

- **Required reviewers:** yourself. Leave "Prevent self-review" off, or you can't approve your own runs ([environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)).
- **Deployment branches and tags:** "Selected branches and tags", with one tag rule, `v*`. No branch can then reach the secrets.
- **Environment secrets** (not repository secrets). For v0.1 (Linux only) the workflow reads exactly these two:

| Secret | What it is | Where it comes from |
|---|---|---|
| `TAURI_SIGNING_PRIVATE_KEY` | The updater private key: the contents of the key file `tauri signer generate` wrote | Your offline copy |
| `TAURI_SIGNING_PRIVATE_KEY_PASSWORD` | Its password | Chosen when you generated it |

The build fails, naming what's missing, if `TAURI_SIGNING_PRIVATE_KEY` is unset, before `tauri build` runs.

The Apple secrets below are needed only once macOS is back on. While it's off, nothing in the workflow reads them, and they needn't exist:

| Secret | What it is | Where it comes from |
|---|---|---|
| `APPLE_CERTIFICATE` | The Developer ID Application certificate and key, as a base64 `.p12` | See step 3 |
| `APPLE_CERTIFICATE_PASSWORD` | The `.p12`'s export password | Chosen when you export it |
| `APPLE_SIGNING_IDENTITY` | The certificate's name, such as `Developer ID Application: Your Name (TEAMID)` | `security find-identity -v -p codesigning` on your Mac |
| `APPLE_ID` | Your Apple Account email | — |
| `APPLE_PASSWORD` | An app-specific password for that account (not your account password) | [Apple: app-specific passwords](https://support.apple.com/en-ca/HT204397) |
| `APPLE_TEAM_ID` | Your 10-character Team ID | [Membership details](https://developer.apple.com/account#MembershipDetailsCard) |

With macOS back on, a macOS build fails the same way, naming them, if any is unset: without them `tauri build` would sign nothing or skip notarisation with only a warning.

### 3. Apple: certificate and notarisation (only once macOS is back on)

From [Tauri's macOS signing guide](https://v2.tauri.app/distribute/sign/macos/):

1. On your Mac, [create a certificate signing request](https://developer.apple.com/help/account/create-certificates/create-a-certificate-signing-request).
2. In [Certificates, IDs & Profiles](https://developer.apple.com/account/resources/certificates/list), create a **Developer ID Application** certificate from it (only the Account Holder can). Download and open the `.cer` so it lands in your login keychain.
3. In Keychain Access → My Certificates, expand the certificate, right-click its private key → Export, and save a `.p12` with a password.
4. `openssl base64 -A -in certificate.p12 -out certificate-base64.txt`. The file's contents are `APPLE_CERTIFICATE`. Delete both files afterwards.

Notarisation uses the Apple ID trio (`APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`). Tauri also accepts an App Store Connect API key (`APPLE_API_ISSUER`, `APPLE_API_KEY`, `APPLE_API_KEY_PATH`), which is scoped and revocable; switching to it needs a workflow step that writes the key to a file, so it isn't wired up.

After the build, the workflow checks the app with `codesign --verify --deep --strict`, `xcrun stapler validate` and `spctl --assess` (which must report "Notarized Developer ID"), and the DMG with `codesign --verify`.

### 4. Windows: off for v0.1, unsigned when it returns

v0.1 builds no Windows installer. When Windows comes back ([Turning Windows back on](#turning-windows-back-on)), the owner chose to ship its installer unsigned until [#99](https://github.com/gabrielcpule/iskillo/issues/99) settles signing. Users then see SmartScreen's "Windows protected your PC" until they click More info → Run anyway, and Windows 11 with Smart App Control on blocks unsigned apps: "There is currently no way to bypass Smart App Control protection for individual apps" ([Microsoft's Smart App Control FAQ](https://support.microsoft.com/en-us/topic/smart-app-control-frequently-asked-questions-285ea03d-fa88-4d56-882e-6698afdb7003); see also the [developer overview](https://learn.microsoft.com/en-us/windows/apps/develop/smart-app-control/overview)). The README must then say so, as Microsoft recommends telling early users ([SmartScreen reputation](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/smartscreen-reputation#minimizing-smartscreen-warnings-in-practice)); the text is kept below, in [Turning Windows back on](#turning-windows-back-on). iskillo only tells users a new version exists; they download it by hand and can check it with `gh attestation verify`. Signing is [#99](https://github.com/gabrielcpule/iskillo/issues/99).

Signed or not, a new app shows SmartScreen warnings until it builds reputation; signing every release with the same identity lets that reputation carry across releases. An EV certificate no longer skips this ([Microsoft](https://learn.microsoft.com/en-us/windows/apps/package-and-deploy/distribution-feature-status#smartscreen-reputation-ev-certificates-no-longer-grant-instant-bypass)).

The options, in the order to consider them:

1. **SignPath Foundation.** Free for open source. Its [conditions](https://signpath.org/terms): an OSI-approved licence for every component with no commercial dual-licensing (iskillo's MIT OR Apache-2.0 qualifies), the project "must already be released in the form that should be signed" (so after v0.1), binaries built from source in a verifiable way, and a manual approval for every release. The certificate is issued to SignPath Foundation, so Windows shows "SignPath Foundation" as the publisher. It signs after the build, through its GitHub Action ([SignPath/github-action-submit-signing-request](https://github.com/SignPath/github-action-submit-signing-request)): build, upload the installer as a workflow artifact, submit it, download the signed file. Because the updater signature covers the installer's bytes, the `.sig` must then be made again from the signed file (`tauri signer sign`) and `latest.json` updated, so this is the biggest workflow change of the three.
2. **Azure Artifact Signing** (formerly Trusted Signing). About $9.99 a month; individual developers must be in the USA or Canada, organisations in the USA, Canada, the EU or the UK ([Microsoft: code signing options](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options#azure-artifact-signing-formerly-trusted-signing-%E2%80%94-recommended-for-non-store-distribution), [quickstart](https://learn.microsoft.com/en-us/azure/artifact-signing/quickstart)). Tauri runs it as `bundle.windows.signCommand` during the build ([Tauri Windows signing](https://v2.tauri.app/distribute/sign/windows/#azure-artifact-signing)), so the updater signature is made from the signed file with no extra step. Yaak (`trusted-signing-cli -e … -a … -c … %1` in [`tauri.release.conf.json`](https://github.com/mountain-loop/yaak/blob/1e8ecfd1a2f85e1c8a08bf8271bc5633498b50ef/crates-tauri/yaak-app-client/tauri.release.conf.json#L41)) and Hoppscotch ([build-hoppscotch-desktop.yml](https://github.com/hoppscotch/hoppscotch/blob/f690151d3f262c97305f87ddf141c6c39699b21e/.github/workflows/build-hoppscotch-desktop.yml#L196)) sign their Tauri apps this way; Zed uses the same service outside Tauri. The CLI reads `AZURE_CLIENT_ID`, `AZURE_CLIENT_SECRET` and `AZURE_TENANT_ID` from an Entra app registration.
3. **An OV certificate** from a CA, typically $150–300 a year; since June 2023 its key must be on a hardware token or cloud HSM ([Microsoft](https://learn.microsoft.com/windows/apps/package-and-deploy/code-signing-options#ov-certificates-%E2%80%94-traditional-ca-option)). Tauri signs with `bundle.windows.certificateThumbprint` (with `digestAlgorithm` and `timestampUrl`) through signtool, or with the CA's own tool as `signCommand` ([Tauri Windows signing](https://v2.tauri.app/distribute/sign/windows/)).

**Switching signing on** (Azure or OV) is one marked block in `release.yml` ("Windows code signing: OFF for v0.1"):

1. Add `app/src-tauri/tauri.windows-signing.conf.json` with the `bundle.windows` setting above, and add `--config src-tauri/tauri.windows-signing.conf.json` to the build's `args` on Windows only.
2. Uncomment "Set up Windows code signing", install the tool (pinned) or import the certificate there, and add the provider's secrets to the `release` environment.
3. Uncomment "Check the Windows files are signed", which fails the build unless the app and the installer have a valid Authenticode signature.
4. Change the README's Windows note (kept in [Turning Windows back on](#turning-windows-back-on) until then) and the table at the top of this file.

### 5. The tag ruleset

Settings → Rules → Rulesets → New ruleset → Import a ruleset, twice ([available rules](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets)):

- [`.github/rulesets/release-tags.json`](../../.github/rulesets/release-tags.json) stops anyone deleting, moving or force-updating a `v*` tag. It has no bypass: a bad tag is replaced by the next patch version, never moved.
- [`.github/rulesets/release-tag-creation.json`](../../.github/rulesets/release-tag-creation.json) lets only repository admins create a `v*` tag (the admin role is its one bypass actor). It is a separate ruleset because a bypass applies to every rule in its ruleset, and the first must have none.

The workflow also refuses a tag whose commit isn't on `main` ("Check the tagged commit is on main"), before any secret is reachable. That only means "reviewed and merged" as long as `main` itself is protected, which the `main` ruleset does (pull requests required, no force pushes).

Optionally turn on [immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases) (Settings → General → Releases). A published release's tag and assets are then locked; the workflow only changes a draft, so it still works, but a mistake after publishing needs a new version.

## Cutting a release

1. **Bump the version** in a pull request to `main`:
   - `Cargo.toml` → `[workspace.package] version`. Every crate, and the app, inherits it.
   - `Cargo.lock`: run `cargo build` and commit the change; the release builds with `--locked`.
   - `app/ui/package.json` → `version`.
   - `app/src-tauri/tauri.conf.json` has no `version`, and should keep it that way: Tauri then uses `Cargo.toml`'s. The workflow fails if the tag, `Cargo.toml` and `package.json` disagree.
2. **Optional dry run:** Actions → Release → Run workflow, on `main`. It runs the same builds as a tag (Linux only for v0.1), unsigned, with a throwaway updater key, and keeps the installers as workflow artifacts for 7 days. It makes no release and never touches the `release` environment.
3. **Tag the merge commit on `main` and push the tag:**
   ```sh
   git tag -a v0.1.0 -m "iskillo 0.1.0" <commit on main>
   git push origin v0.1.0
   ```
4. **"Draft the release"** runs without approval: it checks the tagged commit is on `main` and the versions match, and creates the draft (or reuses it on a re-run). It fails if that version is already published.
5. **Approve the builds:** the run shows "Review deployments" for `release`. Before approving, check the run's commit (shown at the top of the run) is the merge commit on `main` you tagged, and that the run was started by your tag push. Approve once; the Linux build starts (one build per platform, once macOS and Windows are back). It builds the UI before any secret is in the job, and `tauri build` (which has the keys) doesn't build it again.
6. **Wait for every job to pass**: the build and "Check the updater manifest". A build that fails may already have uploaded some files to the draft; don't publish. That includes a failed glibc floor check ([The Linux build container](#the-linux-build-container)): it runs after tauri-action has uploaded the installers, so the draft holds them even though the run failed. Re-run the failed jobs: tauri-action replaces that platform's files and merges `latest.json` again. Once there are several builds again: if only "Check the updater manifest" fails with a missing platform (two builds finished together and one overwrote the other's entry), re-run that platform's build, then the check.
7. **Check the draft** (Releases → the draft):
   - It has the `.AppImage`, `.deb` and `.rpm`, a `.sig` beside each updater file, and `latest.json` (and no macOS or Windows files while they're off).
   - Install each on a real Linux machine (AppImage, then the `.deb` or `.rpm` your distribution takes). Once they're back: macOS opens with only the usual "downloaded from the internet" question; Windows shows SmartScreen (expected while unsigned).
   - Attestations: `gh attestation verify <file> -R gabrielcpule/iskillo` for a few files.
   - `latest.json`: see below.
8. **Publish:** write the notes, keep "Set as the latest release" ticked (`/releases/latest/` follows it), and publish. A pre-release (such as `v0.2.0-beta.1`, ticked as pre-release) is never "latest", so the update check doesn't offer it.

## Verifying the updater manifest

The app reads `https://github.com/gabrielcpule/iskillo/releases/latest/download/latest.json`. "Check the updater manifest" already runs this on the draft; to run it yourself, before publishing (download `latest.json` from the draft's page or with `gh release download v0.1.0 --pattern latest.json`) or after:

```sh
curl -fsSL -o latest.json https://github.com/gabrielcpule/iskillo/releases/latest/download/latest.json
scripts/check-updater.sh manifest latest.json 0.1.0
```

It checks that `latest.json` names that version; has an entry for every platform the release builds (`platforms` in the script: only `linux-x86_64` for v0.1); points each download at exactly `https://api.github.com/repos/gabrielcpule/iskillo/releases/assets/<id>`, the address tauri-action v1 writes, with nothing after the numeric id (with a third argument, a file of the release's asset ids, each id must be one of them, as the workflow checks against the draft's asset list); and that every signature was made with the key whose public half the app has. `tauri build` only warns about a wrong key, and a later iskillo that installs updates itself would refuse them all; `scripts/check-updater.sh sigs <file.sig>…` checks single files, and each build runs it on its own.

Last, with an older iskillo installed and the update check on in Settings, launch it: it should show that the new version is available.

## Tauri's Rust and npm versions

`tauri build` stops with "Found version mismatched Tauri packages" when the `tauri` crate (in `Cargo.lock`) and `@tauri-apps/api` or `@tauri-apps/cli` (in `app/ui/package.json`) differ in major.minor. CI never runs `tauri build`, only this workflow does, so a Dependabot update on one side alone would surface only when a release is cut ([#103](https://github.com/gabrielcpule/iskillo/issues/103): `@tauri-apps/api` and `cli` reached 2.13 while the crate stayed on 2.12). `app/src-tauri/tests/tauri_versions.rs` fails in CI as soon as they disagree. Move both sides together: `tauri` (and `tauri-build`, whose `tauri-utils` must match) in `app/src-tauri/Cargo.toml` with `cargo update -p tauri -p tauri-build`, and the two npm packages in `app/ui/package.json`; then run `scripts/third-party-notices.sh`.

## The Linux build container

Tauri recommends building Linux installers on "the oldest base system you intend to support" that has WebKitGTK 4.1, naming Ubuntu 22.04 and Debian 12, because "building on a newer base system can raise the minimum glibc version required by your app" ([Tauri: AppImage](https://v2.tauri.app/distribute/appimage/)). GitHub is retiring its `ubuntu-22.04` runner image ([#103](https://github.com/gabrielcpule/iskillo/issues/103)), so the Linux build runs in an `ubuntu:22.04` container on `ubuntu-latest` instead. The runner only hosts the container: everything the build compiles, links and bundles comes from the container, so the runner's own Ubuntu release never reaches the installers, and the job doesn't need moving again when GitHub retires the next image.

In `release.yml`, the Linux entry of `build`'s matrix and of `dry-run`'s carries:

- `container: ubuntu@sha256:<digest> # ubuntu:22.04`: the image pinned by digest, with its tag in a comment, as actions are pinned by commit. Both jobs name the same digest.
- `glibc: "2.35"`: the newest glibc the installers may need (Ubuntu 22.04's).

What the container changes in the jobs:

- The image is bare. A first step installs git (without it `actions/checkout` downloads a tarball with no `.git`) and marks the checkout a git `safe.directory` for any git use after checkout (checkout does so only for itself; the checkout belongs to the runner's user and the container runs as root). `.github/actions/release-setup` then installs, besides Tauri's packages, what a runner image already has: `build-essential`, `curl` (rustup), `jq` (`check-updater.sh`), `file` and `pkg-config` (the AppImage bundler), `xz-utils`. It runs `apt-get` without `sudo` when it is root.
- The image has no Rust, so `dtolnay/rust-toolchain` installs rustup with `curl https://sh.rustup.rs | sh` (its own step, as on any runner without rustup). The trust root is the same as a runner image's preinstalled rustup: rust-lang.org over TLS.
- `actions/setup-node` runs before `pnpm/action-setup`, which installs pnpm with the `npm` on `PATH`.
- `APPIMAGE_EXTRACT_AND_RUN=1`: a container has no FUSE, so an AppImage tool unpacks itself instead of mounting (Tauri's bundler already sets it for linuxdeploy).
- Run steps that need bash say `shell: bash`; a container's default shell is `sh`.
- Nothing else moves: the `release` environment's secrets reach the same steps as before, the dry run reads none, and there are still no caches.

**The floor check.** After `tauri build`, "Check the Linux build's glibc floor" runs [`scripts/check-glibc.sh`](../../scripts/check-glibc.sh) with the entry's `glibc`. It reads the newest `GLIBC_x.y` symbol version (`objdump -T`) of the app's executable, of the AppImage's runtime and of every ELF file in the AppImage's payload (the AppRun and libraries come from outside the app's own build), and of the `.deb`'s files, and fails the job if any is newer than the floor, or if an argument holds no ELF file that needs glibc (the AppImage's static runtime aside), so a check that read nothing can't pass. `app/src-tauri/tests/check_glibc.rs` runs the script on Linux. The `.rpm` carries the same executable. In `build` it runs before the attestations; tauri-action has already uploaded to the draft by then, and a draft from a failed run is never published. If it fails, its output names the file: usually a prebuilt tool Tauri downloads into the AppImage, or a dependency's prebuilt library.

**Bumping the image's digest.** Dependabot can't: its `github-actions` updates cover `uses:` references in repository syntax only, and its `docker` updates cover Dockerfiles, Kubernetes manifests, Helm charts and Compose files, not a workflow's `container:` ([Dependabot: supported ecosystems](https://docs.github.com/en/code-security/dependabot/ecosystems-supported-by-dependabot/supported-ecosystems-and-repositories)). The packages the build installs come fresh from Ubuntu's 22.04 archive on every run, so the digest fixes only the starting system; bump it when you take Dependabot's monthly actions pull request, or before a release. The `Digest:` line of

```sh
docker buildx imagetools inspect ubuntu:22.04
```

is the new digest (the multi-platform index's, as pinned now). Put it in both matrix entries (`app/src-tauri/tests/release_config.rs` fails if they differ, or if either isn't a full digest), and run the dry run on the branch before merging.

**Raising the floor.** When Ubuntu 22.04 leaves standard support ([Ubuntu release cycle](https://ubuntu.com/about/release-cycle)) or a dependency needs a newer WebKitGTK, pick the next base (a `debian:12` image has glibc 2.36, `ubuntu:24.04` has 2.39), then change, in one pull request: both `container` lines and both `glibc` values in `release.yml`, `GLIBC_FLOOR` and the image tag the tests expect in `release_config.rs`, this section and the table at the top, `docs/architecture/releases.md`, and the README's Install section if it names distributions.

## Turning macOS back on

After v0.1, macOS comes back first. Check [#100](https://github.com/gabrielcpule/iskillo/issues/100) (a Dock-launched app may not find `claude`) and [#104](https://github.com/gabrielcpule/iskillo/issues/104) (DMG notarisation) before shipping it. The change is one pull request:

1. **Apple setup** (once): the Apple Developer Program membership, then [step 3](#3-apple-certificate-and-notarisation-only-once-macos-is-back-on) for the certificate, and the six Apple secrets in the `release` environment ([step 2](#2-the-release-environment-and-its-secrets)): `APPLE_CERTIFICATE`, `APPLE_CERTIFICATE_PASSWORD`, `APPLE_SIGNING_IDENTITY`, `APPLE_ID`, `APPLE_PASSWORD`, `APPLE_TEAM_ID`.
2. **`.github/workflows/release.yml`:** `grep -n "macOS: OFF for v0.1"` finds every block. Uncomment:
   - the two macOS entries in `build`'s matrix, and the same two in `dry-run`'s. They have no `container`, so `container: ${{ matrix.container }}` is empty for them and they should run on the runner itself; GitHub documents that for an empty service image, not a job's, so check it in the dry run;
   - the six `APPLE_*` lines in "Check the release secrets are set" and in "Build, sign and upload to the draft".

   Then reword the file's header comment: the `push of a v* tag` line (it names only the Linux installers) and the "v0.1 ships Linux only" paragraph below it. "Check the macOS app is signed and notarised" is already there and runs on macOS only. The secrets check still asks for the Apple secrets on macOS, so a build without them fails, naming them.
3. **`scripts/check-updater.sh`:** add `darwin-aarch64 darwin-x86_64` to `platforms`.
4. **`app/src-tauri/tests/release_config.rs`:** `v0_1_releases_build_linux_only` holds that a release builds Linux only; change its expected targets (and its name) to include `aarch64-apple-darwin` and `x86_64-apple-darwin`. The other tests there fail if the dry run or the manifest check doesn't follow the matrix, or if either step lacks any of the six Apple secrets.
5. **Try it before merging:** run the dry run from the pull request's branch (Actions → Release → Run workflow → that branch). It builds unsigned and needs no secrets.
6. **Docs:**
   - this file: the table and the "v0.1 ships Linux installers only" paragraph at the top, and the draft checks in "Cutting a release";
   - `docs/architecture/releases.md`: the release paragraph;
   - `docs/agents/handoff.md`: the "Releases are Linux only for v0.1" bullet in its CI section;
   - the README: the intro line ("v0.1's installers are for Linux"), the note that a build from source on macOS and Windows doesn't hear about new versions, and the Install section, which gets back these rows and sentence:

   ```markdown
   | macOS, Apple silicon | `.dmg` with `aarch64` in its name |
   | macOS, Intel | `.dmg` with `x64` in its name |

   The macOS app is signed and notarised by Apple.
   ```

## Turning Windows back on

Windows signing is [#99](https://github.com/gabrielcpule/iskillo/issues/99); decide it there first, or ship unsigned as planned for v0.1 (see [step 4](#4-windows-off-for-v01-unsigned-when-it-returns)). Then:

1. **`.github/workflows/release.yml`:** `grep -n "Windows: OFF for v0.1"` finds both blocks. Uncomment the Windows entry in `build`'s matrix and in `dry-run`'s; for signing, also the "Windows code signing" block. Then reword the header comment, as for macOS: the `push of a v* tag` line and the "v0.1 ships Linux only" paragraph.
2. **`scripts/check-updater.sh`:** add `windows-x86_64` to `platforms`.
3. **`app/src-tauri/tests/release_config.rs`:** add `x86_64-pc-windows-msvc` to `v0_1_releases_build_linux_only`'s expected targets, and rename the test to say what it now holds.
4. **Try it** with the dry run from the branch, as for macOS.
5. **Docs:**
   - this file: the table and the "v0.1 ships Linux installers only" paragraph at the top, and the draft checks in "Cutting a release";
   - `docs/architecture/releases.md`: the release paragraph;
   - `docs/agents/handoff.md`: the "Releases are Linux only for v0.1" bullet in its CI section;
   - the README: the intro line ("v0.1's installers are for Linux"), the note that a build from source on macOS and Windows doesn't hear about new versions, and the Install section, which gets back this row and, while the installer is unsigned, this note (Microsoft recommends telling early users; see [step 4](#4-windows-off-for-v01-unsigned-when-it-returns)):

   ```markdown
   | Windows 10 and 11 (x64) | `-setup.exe` (installs for your user, no admin rights needed) |

   The Windows installer isn't code-signed yet
   ([#99](https://github.com/gabrielcpule/iskillo/issues/99)), so
   SmartScreen may show "Windows protected your PC": click **More info → Run
   anyway**. On Windows 11 with Smart App Control on, unsigned apps are blocked
   and can't be allowed one by one
   ([Microsoft](https://support.microsoft.com/en-us/topic/smart-app-control-frequently-asked-questions-285ea03d-fa88-4d56-882e-6698afdb7003)).
   ```
