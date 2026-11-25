# iskillo

Desktop app (Tauri 2: Rust core + React/TypeScript UI) that lets people see, install, update and enable/disable skills, MCP servers and plugins across AI coding harnesses (Claude Code, Codex, OpenCode), per harness and per project.

- Design / decision record: `docs/superpowers/specs/2026-11-23-iskillo-design.md`
- Prior-art research: `docs/research/2026-11-23-prior-art.md`

## How to build and test

Needs a stable Rust toolchain (`rustup`). From the repo root:

```sh
cargo build                                   # everything
cargo test                                    # every test, all crates
cargo clippy --all-targets -- -D warnings     # lint; CI fails on warnings
cargo fmt --all                               # format; CI checks it
cargo run -p iskillo-cli -- --version         # the developer CLI
cargo run -p iskillo-cli -- check <github-url> # Safety Check a repo (--json too); fetches the exact commit, runs nothing; rules in crates/iskillo-core/rules/safety/
```

Crates (`crates/`):

- `iskillo-core`: all domain logic behind one facade, `Iskillo::new(Environment)`. The `Environment` carries the home folder, the platform, and the external dependencies (`SourceClient`, `HarnessRunner`, `ExplainRunner`). `iskillo_core::stand_in` has stand-ins for each.
- `iskillo-cli`: the `iskillo` binary, a thin wrapper over the core. Not shipped in installers.
- `iskillo-testkit` (dev only): `FakeHome`, a per-test temp home. `FakeHome::machine()` is the full machine-shaped fixture; `FakeHome::builder()` picks pieces of it; `iskillo_testkit::names` lists its names.

Core tests drive the facade against a `FakeHome` with `Environment::stand_in(home.path())` and check files on disk and returned values, never internal calls. No test may reach the network or run a Harness. CI (`.github/workflows/ci.yml`) runs fmt, build, test and clippy on Linux, macOS and Windows for every push and pull request.

## Agent skills

### Issue tracker

Issues and specs live in GitHub Issues (`gabrielcpule/iskillo`) via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` + `docs/adr/` at the repo root. See `docs/agents/domain.md`.
