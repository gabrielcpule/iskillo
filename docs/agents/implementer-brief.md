# Implementer and reviewer brief

> The maintainer's agent workflow. Contributors don't need it; see [CONTRIBUTING.md](../../.github/CONTRIBUTING.md).

Give this file to every iskillo implementer subagent. Reviewers get **Start**, **Safety** and **Reviewing**. Context: [handoff.md](handoff.md).

## Start

Read `AGENTS.md`, the `docs/architecture/` page for each folder or feature the ticket touches (AGENTS.md's "Where to read more" says which; the coordinator names them in your brief), the issue with its comments (`gh issue view <n> --repo gabrielcpule/iskillo --comments`), `GLOSSARY.md`, the relevant ADRs in `docs/adr/`, and the relevant part of `docs/superpowers/specs/2026-11-23-iskillo-design.md`. The UI reference is branch `prototype/ui` (d8395ae). Read its screens with `git show d8395ae:<path>`.

## Git

- Work on branch `ticket/<n>-<slug>` from `origin/integration/v0.1`.
- Never push to `main`, never force-push, never merge into `integration/v0.1`. Open no PRs and close no issues; the coordinator does those.
- Commits end with the `Co-Authored-By:` line the session gives you, and carry no `Claude-Session:` line or other session link.
- CI: one Linux+UI run per round. Push intermediate commits with `[skip ci]`, and the final push without it.
- Before handing back, run `printf '{"cwd":"/home/user/wt/<ticket>"}' | sh /home/user/wt/<ticket>/.claude/hooks/check-before-stop.sh` (format, typecheck and fixture checks; `.claude/hooks/README.md`).
- So the pre-approved commands match without a `cd`, give cargo the worktree as arguments: `cargo test --manifest-path /home/user/wt/<ticket>/Cargo.toml --target-dir /home/user/wt/<ticket>/target -j 1 …` (same for `build` and `clippy`).
- Before the final push, run (`<wt>` is your worktree, `/home/user/wt/<ticket>`, written out in full):
  - `cargo fmt --manifest-path <wt>/Cargo.toml --all --check`;
  - `cargo clippy --manifest-path <wt>/Cargo.toml --target-dir <wt>/target -j 1 --workspace --all-targets --locked -- -D warnings` on the newest stable (a throwaway toolchain installed with `--no-self-update` is fine; remove it after);
  - the full `cargo test --manifest-path <wt>/Cargo.toml --target-dir <wt>/target -j 1 --workspace --locked --no-fail-fast`;
  - and if the UI changed, `pnpm typecheck && pnpm lint && pnpm build && pnpm test` in `app/ui`;
  - and if you changed `AGENTS.md`, `docs/`, `.githooks/`, `.claude/` or `scripts/`, `scripts/preflight.sh --only repo` (the agent docs check and the git hooks' and Claude Code hooks' tests).
- On a fresh machine, `scripts/preflight.sh` first: it says what's missing and installs nothing. The SessionStart hook sets `core.hooksPath` in the shared config when a session starts (#121). Don't set or unset it yourself. If `git config core.hooksPath` isn't `.githooks`, use `git -c core.hooksPath=.githooks …` per command (`commit`, `push`).
- Keep build target dirs on a disk with room, one per worktree. Keep `-j` low (as above) if other builds share the machine.
- If the guard (`.claude/hooks/README.md`) refuses a command, split it into plain commands. Never reword it or wrap it in a script to get past the guard, and never set `ISKILLO_COORDINATOR=1`: that opt-in is the coordinator's.

## Build

- **TDD:** write a failing test first, through the `Iskillo` facade on a `FakeHome` with `Environment::stand_in`. Check files on disk and returned values, never internal calls. Report which tests went in after the code.
- **Every write** is `plan_*` → `Plan` → `apply`, through `writes.rs` (data-folder lock, Project fence, `atomic.rs`), and is logged to Activity with a byte-exact Undo.
- **No file contents** in any error, Finding or UI string. Parse only through `crate::parse`.
- **Paths:** keep expected strings in tests OS-neutral (`MAIN_SEPARATOR`). JSON-escaped Windows paths (`C:\\…`) need care.
- **Platform gates:** a helper used only by `#[cfg(not(windows))]` / `#[cfg(unix)]` tests needs the same gate, or Windows clippy fails on dead code.
- **UI:** every string goes in `copy/en.ts`, in plain words. axe 0, focus kept, text ≥12px.
- Update the `docs/architecture/` page of each module you change. A rule every change follows goes in `AGENTS.md`; a new module gets a page and a row in AGENTS.md's "Where to read more". `scripts/check-agents-docs.sh` must pass.

## Safety

- Never run iskillo writes against a real home. Use `env -i HOME=/tmp/<fake> …`.
- No test reaches the network or runs a Harness.
- Never run Claude Code, Codex or OpenCode, not even `--version`. Read them as text, or read their repos via `gh api` (for example `openai/codex`, `sst/opencode`).
- Stop only processes you started, by PID. Don't touch servers you didn't start. Don't delete caches or files you didn't create.
- Verify facts about other tools from primary sources (their source, docs, release notes), cite them in module docs, and never rely on memory.

## Report

Include:
- branch + SHA, and the CI run id + result;
- each acceptance criterion: met / not met;
- decisions you made;
- tests, saying which failed first;
- what wasn't verified (for example Windows/macOS until the batch's all-OS run).

## Reviewing (independent reviewers)

- Review the diff adversarially: how does this fail in production? Look for:
  - write paths that skip the fence or the lock;
  - an Undo that isn't byte-exact;
  - links and junctions, `..`, unbounded reads;
  - secrets in errors or in files readable by other users;
  - no-op "successes";
  - writes the user wasn't shown.
- Confirm every finding with a failing test or a concrete `file:line` trace. No speculation.
- Use a throwaway worktree, and clean it up after. Change no branch, push nothing.
- Return the verdict "Ready" or "Must-fix", then the must-fix list (each with `file:line`, scenario and fix), then nice-to-haves.
- On a re-check, verify the fix and look for regressions it introduced. In batch 3, a fix broke dotfiles-linked Skills folders.
