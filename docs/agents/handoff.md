# Handoff: continuing the v0.1 build

> The maintainer's agent workflow. Contributors don't need it; see [CONTRIBUTING.md](../../.github/CONTRIBUTING.md).

Written 2026-12-03, when work moved from the maintainer's machine to a remote Claude Code session. Read it top to bottom before doing anything. Implementer and reviewer rules are in [implementer-brief.md](implementer-brief.md). How to build and test is in [AGENTS.md](../../AGENTS.md).

## Where things stand

- **Spec:** #12 (v0.1). 36 tickets; **28 are merged into `main`**.
- **`main`** = `60e0820` (PR #68, batch 3, merged with a merge commit). Batches 1+2 came in through PR #40. Those PRs, like every PR before #87, belong to the history before it was rewritten, so they aren't on GitHub; the issues kept their numbers.
- **`integration/v0.1`** = batch 3's tip, plus this handoff. Every ticket branches from here. **Never delete it.**
- **Batch 4 has not started.** Five implementers were launched and then stopped before writing any code. No `ticket/33*`, `ticket/36*`, `ticket/27*`, `ticket/32*` or `ticket/49*` branch exists. Start them fresh.

### Next batches

| Batch | Tickets | Notes |
|---|---|---|
| **4 (next)** | #33 Uninstall with impact preview · #36 Fix OpenCode duplicates · #27 Bundles shown as one card · #32 One search across all catalogs · #49 Detect Item Updates | Little overlap between them. #49's MCP part waits for #31 (the ticket allows that). |
| **5** | #26 Pin a copy · #37 Make available in Codex · #31 Install plugins and MCP servers | #26 and #37 depend on how #33 records what it removes. #31 is large and security-heavy. |
| Needs the owner | #39 release packaging and signing (keys; steps on the issue) · #44 verify Explain this against real Claude Code / Codex runs · #45 decide backup retention (needs-triage) | Don't start these without the owner. |

Open follow-ups, filed on purpose and not part of any batch yet: #56, #60, #61, #63 (remaining items), #64, #65, #66, #67. Older idea-board issues #2–#10 are out of v0.1 unless the owner says otherwise.

### Per-ticket notes for batch 4

- **#33 Uninstall:** ONE Activity entry whose Undo brings the Library folder back byte-exact, so move it aside into the data folder; don't delete it. Lock-file writes go through `library::LockWrite`. Folders go through `folders.rs`. Refuse Items another installer owns ("Uninstall it with Orchestra"). In the preview, say what stops working for Projects/Harnesses that reach the Skill through links.
- **#36 OpenCode duplicates:** read the issue's comment. On a real machine there were 153 doubles, 126 of them in OpenCode's own folder AND the Library AND Claude Code's folder. Preference order: own folder → Library → Claude Code's. Permissions are keyed by folder name. **Verify from OpenCode's own source** (sst/opencode via `gh api`; never run OpenCode) what the "don't read Claude Code's folder" setting hides. If it hides more than Skills (agents, commands, CLAUDE.md), the copy "Nothing gets turned off" would be false: stop and ask the owner. The fix builds on Check my setup's seen-twice Finding and `plan_setup_fix`.
- **#27 Bundles:** start from [docs/research/2026-12-03-bundle-parts.md](../research/2026-12-03-bundle-parts.md): what headroom, RTK, graphify and caveman install per AI tool, with commit-pinned sources (re-check the details marked uncertain). Definitions are data files, following the pattern of `crates/iskillo-core/rules/safety/`. Cite each tool's repo for what it installs. The PATH heuristic only checks whether a file exists; it never runs a binary. Switching reuses `plan_turn` / `plan_mcp_turn` / `plan_turn_plugin`, or bulk (`bulk.rs`). No new writer.
- **#32 Search:** all network access goes through `SourceClient`, allowlisted hosts only. Extend the no-telemetry test's allowlist only with justified hosts. Tests use canned answers. Record each endpoint and its source in the module docs. One failing catalog doesn't hide the others. A result hands off to the existing Safety Check flow.
- **#49 Updates:** follow the issue body. The cache lives in the data folder, written through `write_atomic`, and creates no Activity entry. Run checks in the background from the Tauri side and emit an event. Wire `ItemDetail.update` (`detail.rs`), which is currently always `None`. Never apply updates.

## How the build runs (the coordinator loop)

You are the coordinator: you don't write ticket code yourself, you run subagents. This loop has worked for three batches:

1. **One implementer subagent per ticket**, in parallel, each in its own worktree on `ticket/<n>-<slug>` from `origin/integration/v0.1`. Give each one [implementer-brief.md](implementer-brief.md), the ticket notes above, and the issue (`gh issue view <n> --comments`).
2. **Independent adversarial review** of anything that writes files or decides what's "checked", and a privacy review for anything that touches the network. A fresh reviewer gets the code, not your conclusions. Must-fixes go back to the implementer, then **the same reviewer re-checks**. Edge cases that aren't must-fix go to a follow-up issue (cap the rounds).
3. **Combine** on `batch/<n>` from `origin/integration/v0.1` with `--no-ff` merges, keeping both sides of every conflict. Add **tests where the tickets meet**. Have the merger's own resolutions reviewed too: in batch 3 they introduced a real Undo bug.
4. **Coordinator check:** run the full local suite on the `batch/<n>` tip yourself.
5. **All-OS run:** push the tip to `verify/batch-<n>` in a commit without `[skip ci]` (an empty `ci: verify batch <n> on every OS` commit is fine). If Windows fails, read the log before changing anything. Batch 3 needed three runs: a real "Access is denied" rename bug, a path-escaping test bug, and Windows-only clippy dead code from `#[cfg(not(windows))]` tests.
6. **When every OS passes:** fast-forward `integration/v0.1` to the verified SHA. Open ONE PR `integration/v0.1 → main` for the batch, with a ticket table, `Closes #…`, evidence and Merge Danger. **The owner merges it with a merge commit, never a squash.** Only merge it yourself if the owner asks in this session.

Lessons from three batches:
- Reviews found real write bugs in every round, including in fixes. Never skip the re-check.
- Tests passing on Linux says little about Windows: the first all-OS run of a batch usually finds something.
- Builds are heavy (the Tauri workspace). With several implementers building at once, set `CARGO_BUILD_JOBS` so the machine doesn't run out of memory (2 per implementer on a 31 GB machine).

## CI

- GitHub's standard runners are free for a public repo. `.github/workflows/ci.yml` says which events run what.
- `ticket/**` pushes run Linux + UI + cargo deny, for quick feedback. Pull requests, `main` and `verify/**` pushes run all three OSes + UI + cargo deny. `batch/**`, `integration/**` and other branches run nothing. Draft pull requests run nothing until marked ready.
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

A new machine may not have all of this. Check first, and install what's missing:

```sh
rustup toolchain install stable            # plus clippy and rustfmt components
# Tauri's Linux packages (needed to build app/src-tauri, which is part of the workspace):
sudo apt-get update && sudo apt-get install -y libwebkit2gtk-4.1-dev libxdo-dev libssl-dev libayatana-appindicator3-dev librsvg2-dev
# UI: Node 24 and pnpm (CI uses pnpm/action-setup and Node 24)
cd app/ui && pnpm install --frozen-lockfile && pnpm exec playwright install --with-deps chromium
gh auth status                              # issues, PRs and CI logs all go through gh
```

- If `gh` isn't available or authenticated, say so to the owner. The whole issue/PR/CI loop depends on it.
- If the server can't install the Tauri packages, the core can still be built and tested alone with `cargo test -p iskillo-core -p iskillo-cli`. Say clearly that the app crate wasn't built.
- Check free memory (`free -g`) before running several builds at once.
- Never run the dev server on port 5173 if something else is already using it. Playwright picks a port per checkout.
