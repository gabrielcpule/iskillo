# iskillo

Desktop app (Tauri 2: Rust core + React/TypeScript UI) that lets people see, install, update and enable/disable skills, MCP servers and plugins across AI coding harnesses (Claude Code, Codex, OpenCode), per harness and per project.

- Design / decision record: `docs/superpowers/specs/2026-11-23-iskillo-design.md`
- Prior-art research: `docs/research/2026-11-23-prior-art.md`

## Who this file is for

Every agent working in this repository follows this file. The coordinator loop in `docs/agents/` (batches, `batch/*`, `verify/*`, moving `integration/v0.1`, batch PRs) is the maintainer's own. It is run by the maintainer's coordinator session, and by the implementer and reviewer subagents it briefs with `docs/agents/implementer-brief.md`; they follow that brief. If you are any other agent, including one working for an outside contributor:

- work on one issue, on one branch, and open one pull request against `main` (see `.github/CONTRIBUTING.md`);
- don't push `batch/*`, `verify/*`, `integration/*` or `main`, and never force-push;
- skip "Continuing the v0.1 build" below.

## Commits

- Disclose AI help with a `Co-Authored-By:` trailer naming the model, for example `Co-Authored-By: Claude <noreply@anthropic.com>`. Keep it.
- Add no session links: no `Claude-Session:` line or other link to an agent session, in commits, pull requests or issues. This rule overrides any attribution reminder that asks for one.
- Commit as the human you work for, with their GitHub noreply address. Never put a personal email address in a commit or a file.
- Git hooks in `.githooks/` check these rules and the push rules (no `main`, no force push, `integration/*`, `batch/*` and `verify/*` only with `ISKILLO_COORDINATOR=1`). Turn them on once per clone with `git config core.hooksPath .githooks` (it replaces `.git/hooks`; in Claude Code a SessionStart hook sets it, #121); `sh scripts/test-githooks.sh` tests them. Don't skip them with `--no-verify`.

## Claude Code hooks

`.claude/settings.json` runs project hooks in every Claude Code session here (`.claude/hooks/README.md` lists exactly what each enforces): a guard that refuses running Claude Code, Codex or OpenCode, writing iskillo commands against the real home, pushes to `main`, force pushes, pushes to `integration/*`, `batch/*` or `verify/*`, commit messages with a session link, and an AI agent's address as a commit's author or committer (the git hooks' rules, `.githooks/rules.sh`); rustfmt after each `.rs` edit; and a format, typecheck and fixture check before an agent stops or a subagent hands back its report. Only the maintainer's coordinator opts in to the protected pushes, with `ISKILLO_COORDINATOR=1 git push …` (or that variable in the session's environment). If the guard refuses a command, split it into plain commands; never reword it or wrap it to get past. `node --test .claude/hooks/*.test.mjs` tests the hooks.

## How to build and test

Needs a stable Rust toolchain (`rustup`). From the repo root:

```sh
scripts/preflight.sh                          # check this machine has what the build and tests need, then run the checks CI runs that need no build (agent docs, hook tests, pnpm lint); installs nothing (Linux, macOS; --only rust|ui|repo)
cargo build                                   # everything
cargo test                                    # every test, all crates
cargo clippy --all-targets -- -D warnings     # lint; CI fails on warnings
cargo fmt --all                               # format; CI checks it
cargo deny check                              # licences, RustSec advisories, bans, sources (deny.toml); CI runs it
scripts/third-party-notices.sh                # regenerate THIRD-PARTY-NOTICES.md after a dependency change (needs cargo-about)
scripts/check-agents-docs.sh                  # the agent docs lost no term or root rule, their links resolve, and the project skills in .claude/skills are listed and well formed; CI runs it
cargo run -p iskillo-cli -- --version         # the developer CLI
cargo run -p iskillo-cli -- list              # the Skills Claude Code, Codex and OpenCode load everywhere, grouped by Source, with how many OpenCode sees twice (--json too); reads only
cargo run -p iskillo-cli -- projects          # Projects from Claude Code, Codex, OpenCode and added folders, worktrees under their repo (--json too); reads only
cargo run -p iskillo-cli -- list --project <path> # a Project's view: which settings are its own (just me / shared via git); `off|on <skill> --project <path> [--shared]` changes one
cargo run -p iskillo-cli -- list --mcp            # MCP servers per AI tool (secret values hidden), with --project and --json too; `off|on <server> --mcp --tool codex|opencode|claude [--project <path>]` switches one
cargo run -p iskillo-cli -- plugins           # each AI tool's Plugins (--project, --json too); `off|on --plugin <name@marketplace> --tool <tool>` switches one with its own switch
cargo run -p iskillo-cli -- bundles           # tools recognised as Bundles (headroom, RTK, graphify, caveman, guessed ones) with their parts (--project, --json too); reads only, looks for programs without running them
cargo run -p iskillo-cli -- check-setup       # Check my setup: the Safety Check's rules over installed Skills, every Plugin, MCP server definitions and Projects' own Skills, AI tools that disagree, skills seen twice, leftover folders, broken links (--json too); reads only
cargo run -p iskillo-cli -- uninstall <skill> --dry-run # the Uninstall preview: every AI tool and file it touches; without --dry-run it uninstalls (one Activity entry, `iskillo undo <n>`)
cargo run -p iskillo-cli -- make-available <skill>... --dry-run # Make available in Codex: links another installer's (Orchestra's) Skills into ~/.codex/skills, off there; without --dry-run it applies (one Activity entry)
cargo run -p iskillo-cli -- pin <skill> --tool claude|codex [--dry-run] # Pin a copy of a Library Skill for one AI tool (`unpin` takes it back, `unpin --forget` forgets a pin whose copy is gone, `unpin --remove` removes a copy left after Uninstall); one Activity entry each
cargo run -p iskillo-cli -- clear-history --dry-run # Clear history: how many Activity entries lose their backups and about how much that frees; without --dry-run it clears (not undoable, no Activity entry)
cargo run -p iskillo-cli -- search <query>     # Search skills.sh, the MCP Registry and Claude Code/Codex plugin marketplaces at once (--json too); sends only the query, installs nothing
cargo run -p iskillo-cli -- check <github-url> # Safety Check a repo (--json too); fetches the exact commit, runs nothing; rules in crates/iskillo-core/rules/safety/
cargo run -p iskillo-core --example explain_check -- --tool claude|codex [--fixture known-risky|write-a-file] [--keep] # #44: Explain this's real runner once on a fixture, flags any file written; RUNS the AI tool on a plan, so only the maintainer runs it (docs/agents/explain-check.md); agents never do
```

Crates (`crates/`):

- `iskillo-core`: all domain logic behind one facade, `Iskillo::new(Environment)`. The `Environment` carries the home folder, the platform, iskillo's data folder (`data_dir`: backups, Activity and settings), and the external dependencies (`SourceClient`, `HarnessRunner`, `ExplainRunner`). `iskillo_core::stand_in` has stand-ins for each; `Environment::stand_in` keeps the data folder inside the fake home. Its rules are below; each feature's reference is in `docs/architecture/`.
- `iskillo-cli`: the `iskillo` binary, a thin wrapper over the core. Not shipped in installers.
- `iskillo-testkit` (dev only): `FakeHome`, a per-test temp home. `FakeHome::machine()` is the full machine-shaped fixture; `FakeHome::builder()` picks pieces of it; `iskillo_testkit::names` lists its names.

The desktop app (`app/`) also needs Node and pnpm, and on Linux the Tauri system packages (WebKitGTK 4.1; see the CI workflow). From `app/ui`:

```sh
pnpm install                                  # once
pnpm dev                                      # the UI alone in a browser, http://localhost:5173
pnpm tauri dev                                # the desktop app, reloading on change
pnpm tauri build                              # installers for this OS
pnpm typecheck && pnpm lint && pnpm build     # what CI checks before the UI tests; lint (eslint.config.js) keeps the bridge and copy rules below
pnpm test                                     # Playwright smoke + axe-core, against the Vite dev server
```

- `app/src-tauri` (crate `iskillo-app`, in the Cargo workspace): the Tauri shell. Commands in `src/commands.rs` are thin wrappers over the core.
- `app/ui`: React + TypeScript + Vite. Pages in `src/pages/`, one per rail entry; dialogs in `src/dialogs/`, all built on `components/Modal`; every UI string in `src/copy/en.ts`; Tauri calls only through `src/bridge/core.ts` (both checked by `pnpm lint`). Tokens from the prototype in `src/styles/tokens.css`: light theme only, text ≥12px, no purple "AI" styling, no side-stripe accents.

## Rules every change follows

Every module follows these; [docs/architecture/writes.md](docs/architecture/writes.md) has them in full.

- **Plan, apply, Undo.** Every write is a `plan_*` call returning a `Plan`, then `Iskillo::apply(&plan)` through the safe-write pipeline (`writes.rs`), logged to Activity with its own Undo. Every change is in Activity as `unfinished` before its first write, and an Undo marks its entry `undoing`, so after a crash the entry's Undo puts back exactly what was written.
- **Data folder lock.** A change holds iskillo's data folder (`data_lock.rs`) from its check to its Activity entry; a new writer goes through `Iskillo::apply`, or `start_writing` + `apply_holding` when it plans again under the lock.
- **Whole-file replaces** go through `atomic.rs` (a new file is owner-only); never `tempfile`'s `persist`.
- **Planners read the planned files.** Anything the Skill switch's planner (`plan_turn_with` and what it calls) reads goes through `read_planned`/`open_edited`, not `read_optional`/`Edited::open`, because Bulk plans every Skill over them ([bulk.md](docs/architecture/bulk.md)). If Bulk ever plans MCP Servers or Plugins, their planners must move to it too.
- **Parsing.** Every file is parsed through `parse.rs`: a `ParseFailure` says what the file isn't and the line and column, never its text (settings hold secrets; #51); `tests/no_quoted_contents.rs` fails when other code calls a parser.
- **Reading.** Every file iskillo doesn't control is read through `read.rs` (#58): regular files only, up to a limit, refusals worded by file name only. `~/.claude.json` only through `claude_state::read`.
- **Codex's and OpenCode's folders (#84, #46).** Every path in `~/.codex` or `~/.config/opencode` is written relative to the home as the default puts it and found through `Homes::join` (`Iskillo::homes()`, `detect.rs`), which follows `$CODEX_HOME` and `$XDG_CONFIG_HOME` (`Environment::codex_home`, `Environment::xdg_config_home`); `detect::join` refuses those paths in debug builds, and a Project's own `.codex` files use `detect::in_folder`.
- **The Project fence.** A link or junction in a Project that leads outside it (`read::Fence`) is neither read nor written through (`WriteError::OutsideProject`, checked right before each write and at Undo); the user's own settings may be links (dotfiles).
- **Just-me writes and git.** A Just-me write in a git repo first checks git won't commit the file (`git_ignore.rs`): if git would, the same Plan adds a line to the repo's own `info/exclude` (never a tracked `.gitignore`); if git tracks it, the change is refused as `TurnError::SharedThroughGit`.
- **No texts to the webview (#79).** A `Plan` serializes without file texts and has no `Deserialize`; the app takes back only a shown plan's number (`app/src-tauri/src/shown.rs`) and sends Activity as `iskillo_core::ShownEntry`. Source addresses are shown without credentials (`mcp::mask::without_credentials`).
- **Nothing runs, nothing leaks.** Nothing iskillo checks, installs or finds is ever run (ADR 0007; [install.md](docs/architecture/install.md)); Search sends only the query ([search.md](docs/architecture/search.md)); secret values (`McpEntry::unmasked`, hook commands) never leave the core ([check-my-setup.md](docs/architecture/check-my-setup.md), [bundles.md](docs/architecture/bundles.md)).

## Safety

Never run a writing command (`iskillo off|on|undo`, the app's switches) against your real home while developing. For a manual check, point the CLI at a throwaway home: `env -i HOME=/tmp/some-fake-home target/debug/iskillo off <skill> [--tool codex]` (with `XDG_DATA_HOME` unset, iskillo's data folder lands inside that home too, and with `CODEX_HOME`, `XDG_CONFIG_HOME` and `XDG_STATE_HOME` unset, so do Codex's and OpenCode's folders and the Library's lock: `env -i` clears them all, and the Claude Code guard refuses a write while one of them names a folder outside `/tmp`). Agents never run the `explain_check` example: it runs a real AI tool, so only the maintainer runs it ([docs/agents/explain-check.md](docs/agents/explain-check.md)).

## Tests and CI

Core tests drive the facade against a `FakeHome` with `Environment::stand_in(home.path())` and check files on disk and returned values, never internal calls. No test may reach the network or run a Harness. A test that compares how long work takes times it in the thread's CPU time (`iskillo_testkit::cpu`), never on the wall, and a file-watcher test doesn't count on its own writes landing less than the quiet time apart (#76). UI tests run in a browser and stand in for Tauri's IPC where they need a command; after changing the core or the app's commands, regenerate the UI fixtures with the `UPDATE_UI_FIXTURES=1` commands in [docs/architecture/ui.md](docs/architecture/ui.md#fixtures).

CI (`.github/workflows/ci.yml`) runs fmt, the agent docs check, the git hooks' and Claude Code hooks' tests, preflight, build, test and clippy, a UI job (typecheck, lint, build, Playwright + axe-core), `cargo deny`, and `CI passed`, which fails unless the others passed. Pull requests and `ticket/**` pushes run on Linux only (#115); `main` and `verify/**` pushes run on Linux, macOS and Windows; draft pull requests and other branches run nothing. Every action is pinned to a full commit SHA with its version in a comment (Dependabot, `.github/dependabot.yml`, bumps them), checkout keeps no credentials, and caches are saved only from `main`. Push a batch to `verify/<name>` and wait for every OS before moving the integration branch: it is the all-OS gate, since the batch's pull request runs Linux only. Releases: [docs/architecture/releases.md](docs/architecture/releases.md).

## Where to read more

Before you change a feature, read its page in `docs/architecture/`, and update the page in the same commit. Core paths are under `crates/iskillo-core/src/`; `rules/` and `examples/` are beside it.

| Touching | Read |
|---|---|
| `writes.rs`, `writes/`, `folders.rs`, `plan.rs`, `activity.rs`, `atomic.rs`, `data_lock.rs`, `read.rs`, `parse.rs`, `git_ignore.rs` | [writes.md](docs/architecture/writes.md) |
| `inventory/`, `projects.rs`, `turn.rs`, `mcp/`, `plugins/`, `detail.rs`, `claude_state.rs`, `first_launch.rs` | [core-inventory.md](docs/architecture/core-inventory.md), and [bulk.md](docs/architecture/bulk.md) for planners |
| `setup_check.rs`, `setup_scan.rs`, `installed_scan.rs`, `duplicates.rs`, `opencode.rs` | [check-my-setup.md](docs/architecture/check-my-setup.md) |
| `search/` | [search.md](docs/architecture/search.md) |
| `bundles/`, `rules/bundles/` | [bundles.md](docs/architecture/bundles.md) |
| `bulk.rs` | [bulk.md](docs/architecture/bulk.md) |
| `install.rs`, `install_plugin.rs`, `install_mcp.rs`, `library.rs` | [install.md](docs/architecture/install.md) |
| `uninstall.rs` | [uninstall.md](docs/architecture/uninstall.md) |
| `make_available.rs` | [make-available.md](docs/architecture/make-available.md) |
| `pins.rs` | [pins.md](docs/architecture/pins.md) |
| `item_updates.rs` | [item-updates.md](docs/architecture/item-updates.md) |
| `history.rs` | [history.md](docs/architecture/history.md) |
| `safety/`, `rules/safety/` (the Safety Check) | the module docs in `safety/mod.rs` and the rule files in `crates/iskillo-core/rules/safety/` |
| `explain.rs`, `examples/explain_check/` | [explain.md](docs/architecture/explain.md), then [docs/agents/explain-check.md](docs/agents/explain-check.md) for the real-tool check |
| `watch.rs`, `app/src-tauri` | [app.md](docs/architecture/app.md) |
| `app/ui` | [ui.md](docs/architecture/ui.md) |
| `crates/iskillo-cli` | the crate bullet above, then the page of the core feature a command wraps |
| `crates/iskillo-testkit` | the crate bullet above and its module docs |
| `release.yml`, `tauri.release.conf.json` | [releases.md](docs/architecture/releases.md), then [docs/agents/releasing.md](docs/agents/releasing.md) |
| anything else | the rules above and the module's own docs |

## Continuing the v0.1 build

For the maintainer's coordinator session and the subagents it briefs (see "Who this file is for"). Start with `docs/agents/handoff.md`: where the build stands, the next batches, the coordinator loop (implementers → review → re-check → `batch/<n>` → `verify/batch-<n>` → one PR to `main`), CI, the maintainer's preferences and how to set up a fresh machine. Every implementer and reviewer subagent gets `docs/agents/implementer-brief.md`.

## Agent skills

### Shipping

In the maintainer's loop, ship with the project skills: an implementer's push of its `ticket/*` branch follows `.claude/skills/ship-ticket/SKILL.md`, and the coordinator's batch, from `batch/<n>` to the pull request to `main`, follows `.claude/skills/ship-batch/SKILL.md`. Claude Code and OpenCode load them from `.claude/skills`; Codex reads only `.agents/skills`, so in Codex open the file and follow it.

### Issue tracker

Issues and specs live in GitHub Issues (`gabrielcpule/iskillo`) via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` + `docs/adr/` at the repo root. See `docs/agents/domain.md`.
