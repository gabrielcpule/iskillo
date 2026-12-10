# Contributing to iskillo

Thanks for helping. iskillo has one maintainer, so please read this first: it
saves us both time.

## Before you start

- **Open an issue first**, or comment on an existing one, and wait for a reply
  before writing code. A pull request with no issue behind it may be closed.
- One issue, one pull request, against `main`.
- Bugs and ideas go in [issues](https://github.com/gabrielcpule/iskillo/issues/new/choose).
  Security problems don't: see [SECURITY.md](SECURITY.md).

## Build and test

[AGENTS.md](../AGENTS.md) is the reference for the code: every build, test and
lint command, how the crates fit together, and the rules every change follows;
each part's own reference is in [docs/architecture/](../docs/architecture/).
`scripts/preflight.sh` (Linux, macOS) says whether your machine has what the
build and tests need, then runs the quick checks CI runs that need no build
(the agent docs check, the git hooks' and Claude Code hooks' tests and
`pnpm lint`). It installs nothing. Before you open a pull request, run:

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked --no-fail-fast
cargo deny check                      # if you changed Cargo.toml or Cargo.lock
cd app/ui && pnpm install --frozen-lockfile && pnpm typecheck && pnpm lint && pnpm build && pnpm test
```

If you changed the core or the app's commands, regenerate the UI fixtures with
the `UPDATE_UI_FIXTURES=1` commands in
[docs/architecture/ui.md](../docs/architecture/ui.md#fixtures). If you changed
a dependency, run `scripts/third-party-notices.sh`. In `app/ui`, the `typescript`
package is TypeScript 6, for ESLint's parser; TypeScript 7 is
`@typescript/native` (what `pnpm typecheck` runs), so point your editor at its
own TypeScript or at that.

### Git hooks

The commit and push rules below are also git hooks in `.githooks/`, plain
`sh` that runs anywhere git does, Git for Windows included. Turn them on once
per clone:

```sh
git config core.hooksPath .githooks
```

This replaces `.git/hooks` for this clone, so any hooks you keep there stop
running; call them from a copy of `.githooks` if you need both. If you use
Claude Code, a `SessionStart` hook in `.claude/settings.json` runs that command
for you, and says so, when a session starts in a clone where no git config sets
`core.hooksPath` and `.git/hooks` holds no hooks of your own; it leaves any
other value alone and says so. It also tells the agent when git would commit
as an AI agent's address, so your noreply address is set before it commits
([.claude/hooks/README.md](../.claude/hooks/README.md)). The hooks:

- `commit-msg` refuses a message with a `Claude-Session:` line or a
  `claude.ai/code/session_…` link.
- `pre-commit` (and `pre-merge-commit`, for merges) refuses an AI agent's own
  address as the author or committer (Claude Code's, Codex's, Cursor's and
  GitHub Copilot's agent addresses, or a GitHub App's `[bot]` address; the
  list is in `.githooks/rules.sh`): those belong in a `Co-Authored-By:`
  trailer. Any address that isn't a GitHub noreply address only gets a
  warning; you may commit with your own.
- `pre-push` refuses pushing to or deleting `main`, `integration/*`,
  `batch/*` and `verify/*`, and any force push. If the remote has a commit you
  never fetched, it asks you to `git fetch` first. It also checks every commit
  the push carries that isn't on a remote yet, so commits made by
  `cherry-pick`, `rebase` or `am`, or before you turned the hooks on, get the
  same author and message checks.

Each refusal says what to do instead. If you know why a rule doesn't fit your
case, `--no-verify` skips the hook. `sh scripts/test-githooks.sh` tests them.
If you use Claude Code, `.claude/settings.json` also runs a guard that refuses
the same commit messages, agent addresses and pushes before the command runs,
with the same `ISKILLO_COORDINATOR=1` opt-in for the maintainer's coordinator
([.claude/hooks/README.md](../.claude/hooks/README.md)).

Rules that apply to everyone, not only to agents:

- Never run a writing command (`iskillo off`, `on`, `undo`, the app's
  switches) against your real home. Use a throwaway:
  `env -i HOME=/tmp/some-fake-home target/debug/iskillo …`.
- No test reaches the network or runs Claude Code, Codex or OpenCode.
- No error, Finding or UI string quotes a file's contents. Settings files hold
  secrets.
- Every write goes through a Plan, with an Undo that puts back the exact
  bytes.
- UI: every string in `app/ui/src/copy/en.ts`, in plain words; light theme;
  text at least 12px; no axe-core violations.

## Agents and the maintainer's workflow

`AGENTS.md` and `CLAUDE.md` are there so your coding agent can work in this
repository too. The files in `docs/agents/` are the maintainer's own workflow
(batches, `verify/**` branches, integration branches). You don't need them: an
outside contribution is one branch and one pull request.

## AI assistance

iskillo is itself built with AI coding agents, so AI help is welcome. These
rules apply:

- **A human is responsible for every change.** You have run the tests above
  and you understand what the change does and why. Be ready to explain it in
  review without asking a model.
- **Disclose AI help** with a trailer on each commit it helped with, for
  example `Co-Authored-By: Claude <noreply@anthropic.com>` or
  `Assisted-by: <tool or model>`.
- **No session links.** Don't add `Claude-Session:` lines or other links to
  agent sessions: nobody else can open them.
- Write the pull request description yourself, or check every word of it.
- Pull requests opened by an agent with nobody answering review comments may
  be closed.

## Licensing

iskillo is licensed under MIT OR Apache-2.0. By submitting a contribution you
agree that it is licensed under MIT OR Apache-2.0, as in the
[README](../README.md#license), without additional terms or conditions. There
is no CLA.

## Code of conduct

Everyone taking part follows the [Code of Conduct](CODE_OF_CONDUCT.md).
