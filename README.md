# iskillo

iskillo is a desktop app for people who use AI coding tools. It shows the
Skills, MCP servers and Plugins each tool has, everywhere and per Project, and
lets you install, update, turn on and turn off each one without editing
settings files by hand.

It supports **Claude Code**, **Codex** and **OpenCode**, on Linux, macOS and
Windows. It's built with Tauri 2: a Rust core and a React/TypeScript UI.

## Status

Pre-release, heading for v0.1
([#12](https://github.com/gabrielcpule/iskillo/issues/12)). CI builds and
tests every change on Linux, macOS and Windows.

The words iskillo uses (Skill, Harness, Project, Plan, Activity) are defined in
[GLOSSARY.md](GLOSSARY.md). Design decisions are recorded in
[docs/adr/](docs/adr/).

## Install

From v0.1 on, download the installer for your system from
[GitHub Releases](https://github.com/gabrielcpule/iskillo/releases/latest):

| System | File |
|---|---|
| macOS, Apple silicon | `.dmg` with `aarch64` in its name |
| macOS, Intel | `.dmg` with `x64` in its name |
| Windows 10 and 11 (x64) | `-setup.exe` (installs for your user, no admin rights needed) |
| Linux (x64) | `.AppImage`, `.deb` (Debian, Ubuntu) or `.rpm` (Fedora, openSUSE) |

The macOS app is signed and notarised by Apple. The Windows installer isn't
code-signed yet ([#99](https://github.com/gabrielcpule/iskillo/issues/99)), so
SmartScreen may show "Windows protected your PC": click **More info → Run
anyway**. On Windows 11 with Smart App Control on, unsigned apps are blocked
and can't be allowed one by one
([Microsoft](https://support.microsoft.com/en-us/topic/smart-app-control-frequently-asked-questions-285ea03d-fa88-4d56-882e-6698afdb7003)).

iskillo never downloads or installs an update itself: if the update check is
on, it only tells you a new version exists. You download it from Releases, as
above. To check a download was built by this repository's release workflow:
`gh attestation verify <file> --repo gabrielcpule/iskillo`.

Or build it from source (below).

## What it reads, writes and sends

**Reads.** Each AI tool's settings files and skills folders, under your home
folder and inside the Projects it finds. It reads them as text and never runs
the AI tools to find out what they have.

**Writes.** Changes to your AI tools' files go only through a Plan. Every
change is planned, applied in one go, logged in Activity and undone with one
Undo, byte for byte. A single switch, or a small bulk change, applies at once
(its Undo is right there); larger changes, uninstalls and anything that would
edit a file shared through git ask first. A file is replaced whole through a
temporary file, never edited in place. Installing never runs the AI tools or
anything it installs
([ADR 0007](docs/adr/0007-installing-never-runs-code.md)):

- A Skill: iskillo copies the exact commit that was checked.
- A Plugin: iskillo copies exactly the checked folder. For Claude Code it goes
  into iskillo's own local marketplace (`~/.claude/iskillo-marketplace`),
  registered in `~/.claude/settings.json`. For Codex it goes into Codex's
  plugin cache. For OpenCode it goes into its plugins folder, and only when
  the Plugin's entry file and id are certain.
- An MCP server: iskillo writes it from the checked `server.json` only. It
  must be one npm or PyPI package pinned to one exact version, and the checked
  repository's own package, or one `https://` address. Secrets and required
  values are written as references to environment variables, never as values.
  For a package, the AI tool downloads it from its registry when it starts
  the server; iskillo checked the repository, not the registry's copy.

Pin a copy gives Claude Code or Codex its own copy of a Library Skill's folder
in place of the Library's, so Library updates no longer reach it there. For
Claude Code, `npx skills update` or `npx skills remove` puts the link back;
iskillo warns before pinning and shows it if that happens. Make available in
Codex links Skills that another installer owns and Codex can't see into
`~/.codex/skills`, turned off there, without moving or copying them. Turning
something off uses the AI tool's own switch
([ADR 0002](docs/adr/0002-turn-off-uses-native-switch-only.md)).

iskillo keeps its backups, Activity and settings in its data folder:

- Linux: `~/.local/share/iskillo` (or `$XDG_DATA_HOME/iskillo`)
- macOS: `~/Library/Application Support/iskillo`
- Windows: `%APPDATA%\iskillo`

**Sends.** No telemetry. Everything below but the last row goes through the
core, which refuses every other host; a test holds it to that list
(`crates/iskillo-core/tests/no_telemetry.rs`). The last row is Tauri's updater
plugin, which reads only the address in `app/src-tauri/tauri.conf.json`.

| When | Host | What |
|---|---|---|
| You run a Safety Check, or install | `github.com`, `api.github.com`, `codeload.github.com` | The repository's metadata and a copy of the exact commit. |
| You search | `skills.sh`, `registry.modelcontextprotocol.io` | Only the words you typed. A query that looks like a link or a path is never sent. |
| You search, and an AI tool has no copy of its official marketplace | `raw.githubusercontent.com` | The marketplace file. |
| Checking Item Updates: at launch at most every 12 hours if the update check is on, or when you press Check now | `api.github.com`, `raw.githubusercontent.com` | Which version each installed Skill or Plugin's source has now. |
| At launch, if the update check is on | `github.com` (GitHub Releases), which redirects to `release-assets.githubusercontent.com` | iskillo's own `latest.json`. iskillo never installs an update by itself. |

"Explain this" on a Safety Check runs your own Claude Code or Codex, read-only
and with no tools, and gives it the checked files. That AI tool sends them to
its own provider, as it does with anything you ask it. It runs only when you
press the button.

The Safety Check is advisory: it reads a repository and reports what it finds.
It isn't a sandbox, and a clean report doesn't prove a Skill is safe.

## Build and run

You need a stable Rust toolchain, Node 24 with pnpm, and on Linux the Tauri
system packages (WebKitGTK 4.1; see
[Tauri's prerequisites](https://v2.tauri.app/start/prerequisites/)).

```sh
cargo build                     # the core, the CLI and the app shell
cargo test                      # every Rust test
cd app/ui
pnpm install
pnpm tauri dev                  # the desktop app, reloading on change
pnpm tauri build                # installers for this OS
```

[AGENTS.md](AGENTS.md) lists every build, test and lint command, and the
developer CLI (`cargo run -p iskillo-cli -- list`).

Never point a writing command at your real home while developing. Use a
throwaway: `env -i HOME=/tmp/some-fake-home target/debug/iskillo off <skill>`.

## How it's built

Most of iskillo's code is written by AI coding agents that the maintainer runs
and reviews. Their instructions are in [AGENTS.md](AGENTS.md), and commits they
helped with carry a `Co-Authored-By` trailer. Every change is tested on three
OSes before it reaches `main`. Contributions made with AI help are welcome
under the [AI-assistance policy](.github/CONTRIBUTING.md#ai-assistance).

## Contributing and security

- How to contribute: [CONTRIBUTING.md](.github/CONTRIBUTING.md)
- How to report a vulnerability: [SECURITY.md](.github/SECURITY.md). Please
  don't open a public issue for one.
- Code of conduct: [CODE_OF_CONDUCT.md](.github/CODE_OF_CONDUCT.md)

## License

Licensed under either of

- Apache License, Version 2.0 ([LICENSE-APACHE](LICENSE-APACHE) or
  <https://www.apache.org/licenses/LICENSE-2.0>)
- MIT license ([LICENSE-MIT](LICENSE-MIT) or
  <https://opensource.org/licenses/MIT>)

at your option. Third-party software the app ships is listed in
[THIRD-PARTY-NOTICES.md](THIRD-PARTY-NOTICES.md), which every installer
includes.

### Contribution

Unless you explicitly state otherwise, any contribution intentionally submitted
for inclusion in the work by you, as defined in the Apache-2.0 license, shall
be dual licensed as above, without any additional terms or conditions.
