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
cargo run -p iskillo-cli -- list              # the Skills Claude Code, Codex and OpenCode load everywhere, grouped by Source, with how many OpenCode sees twice (--json too); reads only
cargo run -p iskillo-cli -- projects          # Projects from Claude Code, Codex, OpenCode and added folders, worktrees under their repo (--json too); reads only
cargo run -p iskillo-cli -- list --project <path> # a Project's view: which settings are its own (just me / shared via git); `off|on <skill> --project <path> [--shared]` changes one
cargo run -p iskillo-cli -- list --mcp            # MCP servers per AI tool (secret values hidden), with --project and --json too; `off|on <server> --mcp --tool codex|opencode|claude [--project <path>]` switches one
cargo run -p iskillo-cli -- plugins           # each AI tool's Plugins (--project, --json too); `off|on --plugin <name@marketplace> --tool <tool>` switches one with its own switch
cargo run -p iskillo-cli -- check-setup       # Check my setup: the Safety Check's rules over installed Skills, AI tools that disagree, skills seen twice, leftover folders, broken links (--json too); reads only
cargo run -p iskillo-cli -- check <github-url> # Safety Check a repo (--json too); fetches the exact commit, runs nothing; rules in crates/iskillo-core/rules/safety/
```

Crates (`crates/`):

- `iskillo-core`: all domain logic behind one facade, `Iskillo::new(Environment)`. The `Environment` carries the home folder, the platform, iskillo's data folder (`data_dir`: backups, Activity and settings), and the external dependencies (`SourceClient`, `HarnessRunner`, `ExplainRunner`). `iskillo_core::stand_in` has stand-ins for each; `Environment::stand_in` keeps the data folder inside the fake home. Every write is a `plan_*` call returning a `Plan`, then `Iskillo::apply(&plan)` through the safe-write pipeline (`writes.rs`), logged to Activity with its own Undo. A change holds iskillo's data folder (`data_lock.rs`: the OS's file lock on `write.lock`, gone when the process dies) from its check to its Activity entry, so another app window or the CLI waits up to `Environment::busy_wait` and is then refused as `WriteError::Busy`; a new writer goes through `Iskillo::apply`, or `start_writing` + `apply_holding` when it plans again under the lock (as `undo`, `install` and `apply_replanning` do). Every change is in Activity as `unfinished` before its first write, with each file marked as the change reaches it (`not_reached`) and as an Undo puts it back (`undone`), and an Undo marks its entry `undoing`, so after a crash the entry's Undo puts back exactly what was written (or finishes the Undo); `tests/data_folder_lock.rs` runs two real processes. Every file is parsed through `parse.rs`: a `ParseFailure` says what the file isn't and the line and column, never its text (settings hold secrets; #51), and `tests/no_quoted_contents.rs` fails when other code calls a parser. `Scope` is `Global` or `Project(folder)`; `Iskillo::projects()` finds Projects (`projects.rs`), and at Project scope each inventory entry carries a `ProjectSetting` (inherited or the Project's own, Just me / Shared via git, and how a switch saves there). What each Harness can do per Project is verified and written down in `inventory/project.rs` (a Codex Project switch only for a Skill Codex sees nowhere but the Project's own `.agents/skills` and whose real files are in the Project, refused as `AlsoInProject` when another known Project links to the same folder; Claude Code's older Just-me file beside a subfolder Project is a layer every Skill switch and "Use Everywhere" clears). Every switch (Skills, MCP Servers, Plugins) refuses a plan that edits nothing (`Plan::changes_nothing`, `TurnError::NothingToChange` and its MCP/Plugin twins: a bulk change skips those Items), and a Project switch planned without a chosen sharing that would write a Shared-via-git file is refused as `SharedNotChosen` (ADR 0006): the UI asks once per file (`dialogs/ShareDialog.tsx`), the CLI needs `--shared`. "Use Everywhere" that would edit a Shared-via-git file is refused the same way (`plan_use_everywhere_shared` once chosen; the `use_everywhere` command takes `sharing`); Undo never asks. A Claude Code Just-me write that lands in the repository root's file (a subfolder Project, a worktree) carries `PlanNote::AppliesToRepository` and says "applies to all of <repo>" in its summary. An edit refused because OpenCode fills the value in from `{env:…}` is `ValueFromEnv`, not "couldn't read". A Just-me write in a git repo first checks git won't commit the file (`git_ignore.rs`, pure Rust via `gix-ignore`/`gix-index`, for the repo the bytes land in, trusting only that repo's own files; asked again right before writing and at Undo): if git would, the same Plan adds an exact line to the repo's own `info/exclude` (never a tracked `.gitignore`), so one Undo reverts both (the line stays while another Just-me setting depends on it); if git already tracks the file, or a `.gitignore` brings it back, the change is refused as `TurnError::SharedThroughGit` (the same on `McpTurnError`, `PluginTurnError` and `InstallError`: every Just-me write goes through this check) and the UI offers Shared via git instead. `Iskillo::item_detail` (`detail.rs`) gives one Item's page: a cell per Harness × Scope (Everywhere, each Project, worktrees following it), the basic v0.1 Compatibility check, how it reaches each Harness, and who else manages it. MCP Servers are `Inventory::mcp_servers` (`mcp/`, one adapter per Harness, verified shapes and off switches in `mcp/mod.rs`), switched with `plan_mcp_turn`; `Environment::claude_code_system` is Claude Code's system folder for the organization's servers (inside the fake home in stand-ins). Plugins are a separate list, `Iskillo::plugins(scope)` and `plan_turn_plugin(_as)` (`plugins/`): Claude Code `enabledPlugins`, Codex `[plugins."<id>"] enabled`, OpenCode `-<id>` in `plugins` (only where the id its code exports is certain; turning on never adds anything), each verified (with sources) in its adapter's module docs; a Plugin's Skills and MCP Servers show in their own lists as managed elsewhere, with the state the Plugins list gives. `Iskillo::check_my_setup` (`setup_check.rs`) is Check my setup: it reads installed folders through `installed_scan.rs`, reports what it did not read as `NotChecked`, says what it covers (`checked` / `not_checked`), and never puts file contents or command arguments in a Finding; `plan_setup_fix(finding id)` plans a Finding's fix, and a Finding's id changes with the Skills it lists so a fix never reaches more than the user read. `first_launch` / `close_walkthrough` keep the first-launch flag in the data folder.
- Install (`install.rs`): `Iskillo::plan_install(&CheckedCopy, &InstallChoices)` returns an `InstallPlan` (targets, outcome, steps and writes) and `Iskillo::install(&copy, &plan)` plans again and applies only if that's the same change. An install that would change the state of any Skill it doesn't install is refused (`WouldChangeOthers`): every state is worked out again with the planned files in place (`inventory::Paths::planned`). A plan's folders and links (`FolderWrite`: the Library copy, checked by git tree hash, and Claude Code's link or junction) go through the same pipeline as its files (`folders.rs`), and the Activity entry's Undo removes them while they're unchanged. Lock writes go through `library::LockWrite`. A Safety Check's `CheckedCopy` carries its `SafetyReport`.
- `iskillo-cli`: the `iskillo` binary, a thin wrapper over the core. Not shipped in installers.
- `iskillo-testkit` (dev only): `FakeHome`, a per-test temp home. `FakeHome::machine()` is the full machine-shaped fixture; `FakeHome::builder()` picks pieces of it; `iskillo_testkit::names` lists its names.

The desktop app (`app/`) also needs Node and pnpm, and on Linux the Tauri system packages (WebKitGTK 4.1; see the CI workflow). From `app/ui`:

```sh
pnpm install                                  # once
pnpm dev                                      # the UI alone in a browser, http://localhost:5173
pnpm tauri dev                                # the desktop app, reloading on change
pnpm tauri build                              # installers for this OS
pnpm typecheck && pnpm build                  # what CI checks before the UI tests
pnpm test                                     # Playwright smoke + axe-core, against the Vite dev server
```

- `app/src-tauri` (crate `iskillo-app`, in the Cargo workspace): the Tauri shell. Commands in `src/commands.rs` are thin wrappers over the core. `src/watch.rs` watches `Iskillo::watched_paths()` (every settings file and Skills folder the inventory reads, plus the Library lock) and emits `setup-changed` so the UI reads the setup again; a change refused because a file changed outside iskillo reaches the UI as `changed-outside`.
- `app/ui`: React + TypeScript + Vite. Pages in `src/pages/`, one per rail entry; dialogs in `src/dialogs/`, all built on `components/Modal`; every UI string in `src/copy/en.ts`; Tauri calls only through `src/bridge/core.ts`. Tokens from the prototype in `src/styles/tokens.css`: light theme only, text ≥12px, no purple "AI" styling, no side-stripe accents.

Never run a writing command (`iskillo off|on|undo`, the app's switches) against your real home while developing. For a manual check, point the CLI at a throwaway home: `env -i HOME=/tmp/some-fake-home target/debug/iskillo off <skill> [--tool codex]` (with `XDG_DATA_HOME` unset, iskillo's data folder lands inside that home too).

Core tests drive the facade against a `FakeHome` with `Environment::stand_in(home.path())` and check files on disk and returned values, never internal calls. No test may reach the network or run a Harness. CI (`.github/workflows/ci.yml`) runs fmt, build, test and clippy, plus a UI job (typecheck, build, Playwright + axe-core). `ticket/**` pushes run on Linux only; `verify/**` pushes and non-draft pull requests run on Linux, macOS and Windows; draft pull requests and other branches run nothing. Push a batch to `verify/<name>` and wait for every OS before moving the integration branch. UI tests run in a browser and stand in for Tauri's IPC where they need a command. The Safety Check tests answer from `app/ui/tests/fixtures/*.json`, which are exactly what the commands return for `FakeRepo::known_risky()` / `known_clean()`; after changing the engine or the commands, regenerate them with `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_fixtures` (that test fails when they drift). The MCP servers tab's tests answer from `app/ui/tests/fixtures/mcp-*.json`, the core's inventory for `FakeHome::machine()`; regenerate them with `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_mcp_fixtures`.

## Agent skills

### Issue tracker

Issues and specs live in GitHub Issues (`gabrielcpule/iskillo`) via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` + `docs/adr/` at the repo root. See `docs/agents/domain.md`.
