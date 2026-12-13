# Handoff: continuing the v0.1 build

> The maintainer's agent workflow. Contributors don't need it; see [CONTRIBUTING.md](../../.github/CONTRIBUTING.md).

Written 2026-12-03, when work moved from the maintainer's machine to a remote Claude Code session; updated 2026-12-13 after batch 9 merged. Read it top to bottom before doing anything. Implementer and reviewer rules are in [implementer-brief.md](implementer-brief.md). How to build and test is in [AGENTS.md](../../AGENTS.md); each module's reference is in [docs/architecture/](../architecture/) (#114).

## Where things stand

- **Spec:** #12 (v0.1). Batches 1–9 are merged into `main`; batch 9 brought Check my setup's hooks, commands and agents (#64), Pin's gaps (#82), `CODEX_HOME` and `XDG_CONFIG_HOME` (#84, #46), CPU-time timing tests (#76) and the Linux release built in an Ubuntu 22.04 container with Tauri 2.13 (#103, which also fixed the glib advisory #89). Pin per Project is decided: Pin stays Everywhere-only in v0.1 and a Project's view says "Pinned Everywhere" (the owner's option C, [pins.md](../architecture/pins.md)). Batch 6 shipped releases (Linux-first, #115), Clear history and plans without texts (#79); batches 7 and 8 the agent tooling (guard, git hooks, preflight, ship skills).
- **History:** batch 4 merged as PR #78, batch 5 as PR #96, batch 6 as PR #117, batch 7 as PR #118, batch 8 as PR #126 and batch 9 as PR #135, each with a merge commit. PRs before #87 belong to the history before it was rewritten, so they aren't on GitHub; the issues kept their numbers.
- **The repository is public** (since 2026-12-08). #88 (PR #90) prepared it: licence, README, community files, hardened CI, cargo deny, Dependabot. A ruleset on `main` requires a PR, merge commits only and the `CI passed` check, and blocks force pushes and deletion. Another ruleset blocks deleting or force-pushing `integration/v0.1`.
- **`integration/v0.1`** = `main`'s second parent after each batch PR. Every ticket branches from here. **Never delete it.**
- **Dependabot** opens its PRs against `integration/v0.1`, once that setting is on `main`. Handle updates in a batch; a major version (TypeScript 7, `@types/node` 26, rusqlite 0.43) is a ticket of its own.

### What's next

| Work | Tickets | Notes |
|---|---|---|
| **Needs the owner** | #105 the app's bundle identifier (before tagging v0.1) · #131 a manual launch of the Linux AppImage and .deb on Ubuntu 22.04 and Debian 12 (a checklist) | Don't start these without the owner. The first tag release is the first run of the container `build` job's signing, attestation and draft upload: watch it. |
| **Release readiness** | #101 release testing off the maintainer's machine · #102 usability study | Ask the owner which come before v0.1. |
| **Candidates for batch 10** | the batch 9 follow-ups: #127 Pins · #128 Check my setup's other places · #129 `OPENCODE_CONFIG_DIR` and `CLAUDE_CONFIG_DIR` · #130 Linux release · #132 watcher double refresh · #133 timing allowances · #134 preflight under `sh` · #41 external links · #42 skip link · #43 Explain Cancel · #48 watch added Projects · #85 Activity wording · #65 Codex Undo comment · #116 Windows folder move · #120 guard shell-scope gaps | Ask the owner which go into v0.1. |

Other open follow-ups (#56, #60, #61, #63, #66, #67, #70–#75, #77, #80, #81, #83, #119, #125) wait for the owner's triage. Older idea-board issues #2–#10 are out of v0.1 unless the owner says otherwise.

## How the build runs (the coordinator loop)

You are the coordinator: you don't write ticket code yourself, you run subagents. This loop has worked for nine batches:

1. **One implementer subagent per ticket**, in parallel, each in its own worktree on `ticket/<n>-<slug>` from `origin/integration/v0.1`. Give each one [implementer-brief.md](implementer-brief.md), the ticket notes above, the issue (`gh issue view <n> --comments`), and the [docs/architecture/](../architecture/) pages for what the ticket touches (AGENTS.md's "Where to read more" maps folders to pages).
2. **Independent adversarial review** of anything that writes files or decides what's "checked", and a privacy review for anything that touches the network. A fresh reviewer gets the code, not your conclusions. Must-fixes go back to the implementer, then **the same reviewer re-checks**. Edge cases that aren't must-fix go to a follow-up issue (cap the rounds).

Steps 3 to 6 are the [ship-batch](../../.claude/skills/ship-batch/SKILL.md) skill: run it (or, where it isn't listed, open that file and follow it). It shows the batch plan (branches, merge order, PR title and body) once for approval before the first push, and never merges the PR without the owner's say-so for that PR.

3. **Combine** on `batch/<n>` with `--no-ff` merges and tests where the tickets meet; the merge resolutions get their own review.
4. **Coordinator check:** the full local suite on the `batch/<n>` tip.
5. **All-OS run** on `verify/batch-<n>`.
6. **When every OS passes:** fast-forward `integration/v0.1` and open ONE PR `integration/v0.1 → main`, merged with a merge commit, never a squash. The owner merges it, unless they ask you to in this session. The ruleset requires `CI passed` on the PR.

Lessons from nine batches:
- Tickets built in parallel against an API one of them changes compile alone but not together. In batch 9, #84 moved every Codex and OpenCode path behind `detect::Homes` while #64 and #82 added paths: build and test the `batch/<n>` tip before the all-OS run, and grep for paths built with `Path::join`, which bypass `detect::join`'s debug check.
- Reviews found real write bugs in every round, including in fixes. Never skip the re-check. In batch 3 the merger's own conflict resolutions introduced a real Undo bug.
- Tests passing on Linux says little about Windows: the first all-OS run of a batch usually finds something. Batch 3 needed three runs: a real "Access is denied" rename bug, a path-escaping test bug, and Windows-only clippy dead code from `#[cfg(not(windows))]` tests.
- Ticket branches run Linux only, so a new test first meets Windows and macOS on `verify/batch-<n>`. Batch 9 needed three runs, both failures in test expectations: shown paths use the platform's separator (`~\.claude\…` on Windows), so build the expected text with `std::path::MAIN_SEPARATOR` or compare after replacing `\` with `/`; and macOS refuses a file name that isn't UTF-8, so a test must not make one. Ask implementers to check new path assertions for both.
- A test that compares a home folder before and after must skip iskillo's data folder and the folders above it: on Windows it lives under `AppData\Roaming`, which a change can create.
- Commit as the owner's noreply identity, ending with `Co-Authored-By: Claude …` and no session link (AGENTS.md, Commits). Check `git config user.email` in a fresh checkout.
- Builds are heavy (the Tauri workspace). With several implementers building at once, keep each to a few jobs so the machine doesn't run out of memory (2 per implementer on a 31 GB machine). Give cargo the worktree as arguments, `--manifest-path /home/user/wt/<ticket>/Cargo.toml --target-dir /home/user/wt/<ticket>/target -j 1`, the form `.claude/settings.json` pre-approves, not `CARGO_TARGET_DIR=… cargo …` (`.claude/hooks/README.md`).

## CI

- GitHub's standard runners are free for a public repo. `.github/workflows/ci.yml` says which events run what.
- `ticket/**` pushes and pull requests run Linux + UI + cargo deny, for quick feedback (#115). `main` and `verify/**` pushes run all three OSes + UI + cargo deny. `batch/**`, `integration/**` and other branches run nothing. Draft pull requests run nothing until marked ready.
- So the `verify/batch-<n>` push (loop step 5) is the all-OS gate before `integration/v0.1` moves: the batch's pull request to `main` checks Linux only, and `main` runs all three again after the merge.
- Releases are Linux only for v0.1 (#115). macOS and Windows stay in the code and in this CI; their release builds are switched off in `release.yml`. `docs/agents/releasing.md` says how to turn them back on.
- One job, `CI passed`, sums up the others; it's the check a ruleset on `main` requires.
- Runner time is still wall time: push intermediate commits with `[skip ci]` and the final one without it, and open no extra PRs.

## Maintainer preferences

- **Workflow:** Matt Pocock's flow: domain model (GLOSSARY.md + ADRs) → prototype → `/to-spec` → `/to-tickets` → implement with TDD, review, PR. When a choice depends on how others solved it, offer research first. Before asking for approval of a plan, offer a grilling pass.
- **Follow-ups and bugs go to GitHub Issues** (`enhancement`/`bug` + `needs-triage`), not only into docs. Don't pull new ideas into v0.1 without asking.
- The owner is a product designer and cares about seeing UI. The UI rules are in AGENTS.md (light theme, text ≥12px, no purple "AI" styling, strings in `copy/en.ts`, axe 0).
- Report plainly what was checked and what wasn't. Never claim something passed on an OS it didn't run on.

## Safety rules that always apply

- Never run iskillo's writing commands (`off`/`on`/`undo`, the app's switches) against a real home. Use a throwaway: `env -i HOME=/tmp/<fake> target/debug/iskillo …`.
- Never run Claude Code, Codex or OpenCode, not even `--version`. Read their source/binaries as text, or their repos via `gh api`.
- No test reaches the network or runs a Harness.
- No error, Finding or UI string quotes file contents; settings hold secrets (#51). Parse only through `crate::parse`.
- Don't push to `main`, don't force-push, don't delete `integration/v0.1`.

## Setting up a fresh machine (e.g. a remote server)

A new machine may not have all of this. Run `scripts/preflight.sh` first: it checks each piece and says what's missing, without changing anything. Then install what it lists:

```sh
rustup toolchain install stable            # plus clippy and rustfmt components
# Tauri's Linux packages (needed to build app/src-tauri, which is part of the workspace):
sudo apt-get update && sudo apt-get install -y libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
# UI: Node 24 and pnpm (CI uses pnpm/action-setup and Node 24)
cd app/ui && pnpm install --frozen-lockfile && pnpm exec playwright install --with-deps chromium
gh auth status                              # issues, PRs and CI logs all go through gh
git config core.hooksPath .githooks         # the commit and push hooks (replaces .git/hooks); in Claude Code the SessionStart hook sets it (#121)
```

- The hooks refuse pushes to `integration/*`, `batch/*` and `verify/*` unless `ISKILLO_COORDINATOR=1` is set: the coordinator pushes those as `ISKILLO_COORDINATOR=1 git push origin verify/batch-<n>`. Implementers never set it. No one, coordinator included, pushes `main` or force-pushes.
- `pre-push` also refuses commits by a GitHub App identity that aren't on any remote-tracking ref yet. If it refuses a batch push over a Dependabot commit, run `git fetch origin` first. If its `dependabot/*` branch is gone, fetch its pull request ref into a remote-tracking ref: `git fetch origin refs/pull/<n>/head:refs/remotes/origin/pr/<n>` (a plain `git fetch origin refs/pull/<n>/head` only fills `FETCH_HEAD`, which the hook doesn't count). Never `--no-verify`.

- If `gh` isn't available or authenticated, say so to the owner. The whole issue/PR/CI loop depends on it.
- If the server can't install the Tauri packages, the core can still be built and tested alone with `cargo test -p iskillo-core -p iskillo-cli`. Say clearly that the app crate wasn't built.
- Check free memory (`free -g`) before running several builds at once.
- Never run the dev server on port 5173 if something else is already using it. Playwright picks a port per checkout.
