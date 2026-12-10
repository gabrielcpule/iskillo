---
name: ship-batch
description: Ship an iskillo batch - combine the reviewed ticket branches on batch/N, run the full check, verify on every OS, move integration/v0.1 and open the one pull request to main. Use when the coordinator's tickets for a batch are all reviewed Ready.
---

# Ship a batch

For the maintainer's coordinator session only: steps 3 to 6 of the loop in [handoff.md](../../../docs/agents/handoff.md#how-the-build-runs-the-coordinator-loop). `<n>` is the batch number, `<wt>` is `/home/user/wt/batch-<n>`, each ticket's branch is `ticket/<issue>-<slug>`, the repository is `gabrielcpule/iskillo`.

## Rules

- **One approval per batch plan.** Read-only steps (fetch, log, diff, local checks) run straight away. Before the first write (push, PR, label change), show the plan from step 2 and wait for the user's approval. Then run to the end without asking again, unless the plan changes: a ticket added or dropped, a ticket branch moved past its reviewed SHA, another merge order, another PR title or body. Then show the new plan and wait again. Filling in the body's Decisions, Merge danger and evidence after steps 3 to 5 isn't a change.
- **Merging the PR to `main`** needs the user's own say-so for that PR, in this session. Approving the plan isn't it.
- **Protected pushes** (`batch/*`, `verify/*`, `integration/*`) carry `ISKILLO_COORDINATOR=1` as a prefix on the push command itself, through the git hooks: `ISKILLO_COORDINATOR=1 git -C <wt> -c core.hooksPath=.githooks push …` (the `-c` setting is redundant once the SessionStart hook, #121, has set `core.hooksPath`, and harmless).
- **A rejected push** (a hook or the remote): stop and tell the user what git said. Push only fast-forwards; a force push, `--no-verify` or deleting `integration/v0.1` is never the fix.
- Each step is one of the commands below, run as written: a hand-typed shortcut that skips part of a step doesn't count. At a failure, stop and fix it on `batch/<n>`; the step 3 reviewer re-checks the fix (reviews have found bugs in fixes too), then go back to step 4.

## 1. Something to ship?

```sh
git -C /home/user/iskillo fetch origin
git -C /home/user/iskillo log --oneline origin/integration/v0.1..origin/ticket/<issue>-<slug>   # each ticket branch
```

A ticket goes in only when its reviewer said Ready (handoff step 2) and its branch has commits beyond `integration/v0.1`. None does: say "nothing to ship" and stop. Name each ticket left out and why.

## 2. The plan (show it, wait for approval)

- each ticket: issue number, branch, the head SHA its reviewer said Ready on;
- the merge order (the ticket the others build on first);
- the branches written: `batch/<n>` (local), `verify/batch-<n>`, `integration/v0.1`;
- the PR title and the whole body from step 7, with Decisions, Merge danger and evidence as placeholders filled in after steps 3 to 5.

## 3. Combine on `batch/<n>` (handoff step 3)

```sh
git -C /home/user/iskillo worktree add <wt> -b batch/<n> origin/integration/v0.1
git -C <wt> fetch origin
git -C <wt> rev-parse origin/ticket/<issue>-<slug>
git -C <wt> -c core.hooksPath=.githooks merge --no-ff -m "Merge ticket/<issue>-<slug> into batch/<n>" -m "Co-Authored-By: …" <reviewed-sha>
```

- Merge each ticket in the planned order, by the SHA in the plan, the trailer being your session's `Co-Authored-By:` line.
- `rev-parse` must print that SHA. If the branch moved, stop: that's a plan change, and the new commits need their review.
- Keep both sides of every conflict, then commit the merge through the same hooks with a `Conflicts:` paragraph naming each file and how it was resolved.
- Add **tests where the tickets meet**, as `crates/iskillo-core/tests/batch6_where_tickets_meet.rs` and `app/src-tauri/tests/batch6_where_tickets_meet.rs` do.
- Have a fresh reviewer check your conflict resolutions and the new tests; in batch 3 a resolution introduced an Undo bug. Its must-fixes, then the same reviewer's re-check, come before step 4.

## 4. The full check on the tip (handoff step 4)

```sh
cd <wt>/app/ui && pnpm install --frozen-lockfile
cd <wt> && scripts/preflight.sh
cargo fmt --manifest-path <wt>/Cargo.toml --all --check
cargo clippy --manifest-path <wt>/Cargo.toml --target-dir <wt>/target -j 1 --workspace --all-targets --locked -- -D warnings
cargo test --manifest-path <wt>/Cargo.toml --target-dir <wt>/target -j 1 --workspace --locked --no-fail-fast
cd <wt> && cargo deny check
cd <wt>/app/ui && pnpm typecheck && pnpm lint && pnpm build && pnpm test
printf '{"cwd":"<wt>"}' | sh <wt>/.claude/hooks/check-before-stop.sh
```

Note the test counts for the PR body.

## 5. Every OS on `verify/batch-<n>` (handoff step 5)

The tip commit's message must hold none of GitHub's skip strings, anywhere, body included, even quoted in prose: `[skip ci]`, `[ci skip]`, `[no ci]`, `[skip actions]`, `[actions skip]`, or a `skip-checks: true` trailer ([GitHub's docs](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/skip-workflow-runs)). Otherwise commit `ci: verify batch <n> on every OS` (`--allow-empty`, with your session's `Co-Authored-By:` trailer and no session link) through `git -C <wt> -c core.hooksPath=.githooks commit`.

```sh
ISKILLO_COORDINATOR=1 git -C <wt> -c core.hooksPath=.githooks push origin batch/<n>:verify/batch-<n>
git -C <wt> rev-parse HEAD
gh run list --repo gabrielcpule/iskillo --branch verify/batch-<n> --limit 5 --json databaseId,headSha,status,conclusion,url
gh run watch <id> --repo gabrielcpule/iskillo --exit-status --interval 30
gh run view <id> --repo gabrielcpule/iskillo --json jobs --jq '.jobs[] | [.name, .conclusion] | @tsv'
```

- Take the run whose `headSha` is the tip; if it isn't listed yet, list again a little later. Run `gh run watch` in the background: it lasts as long as CI.
- **Passed** means every job succeeded: Linux, macOS, Windows, UI, cargo deny and `CI passed`. Keep the run's link and SHA.
- **A failure:** read `gh run view <id> --repo gabrielcpule/iskillo --log-failed` before changing anything. The first all-OS run of a batch usually finds something on Windows.
- **A job cancelled with no failing step** (no runner free): rerun once with `gh api -X POST repos/gabrielcpule/iskillo/actions/runs/<id>/rerun-failed-jobs`, then check that job restarted (if not, `gh api -X POST repos/gabrielcpule/iskillo/actions/jobs/<job-id>/rerun`) and watch again. Cancelled a second time: stop and tell the user.

## If `integration/v0.1` moved

The owner can move it mid-batch, for example by merging a Dependabot PR. Before step 6, and whenever a fetch shows it moved:

```sh
git -C <wt> fetch origin
git -C <wt> merge-base --is-ancestor origin/integration/v0.1 HEAD
```

It exits 1 when `integration/v0.1` has commits the batch lacks. Then merge them in, go back to step 4, and verify again in step 5:

```sh
git -C <wt> -c core.hooksPath=.githooks merge --no-ff -m "Merge integration/v0.1 into batch/<n>" -m "Co-Authored-By: …" origin/integration/v0.1
```

If `pre-push` then refuses a Dependabot commit, follow handoff's remedy in [Setting up a fresh machine](../../../docs/agents/handoff.md#setting-up-a-fresh-machine-eg-a-remote-server) (`git fetch origin`, or its pull request ref fetched into a remote-tracking ref).

## 6. Move `integration/v0.1` (handoff step 6)

```sh
ISKILLO_COORDINATOR=1 git -C <wt> -c core.hooksPath=.githooks push origin <verified-sha>:integration/v0.1
```

`<verified-sha>` is exactly the SHA every OS passed on. The hooks let only a fast-forward through.

## 7. One pull request to `main`

Write the body to a file in your scratchpad, under the headings of `.github/pull_request_template.md` (PR #118 is a model):

- `Closes #a, closes #b, …` for every ticket in the batch;
- `## What changed`: a few lines on the batch, a `| Ticket | What it adds |` table, `### Decisions worth knowing`, `### Merge danger` (what the tickets both touched and how it was checked), `### Not in this batch`, and the line **Merge with a merge commit, not a squash.**;
- `## How I tested it`: the template's boxes ticked with what ran and the counts from step 4, then `Tested on:` with the verify run's link and SHA, and anything not verified;
- `## AI assistance`: the template's box;
- last, your session's attribution line without any session link.

```sh
gh api repos/gabrielcpule/iskillo/pulls -f title='<title>' -f head=integration/v0.1 -f base=main -F body=@<body-file>
```

Watch its checks (Linux only; the verify run is the all-OS evidence) with `gh run list --repo gabrielcpule/iskillo --branch integration/v0.1 --event pull_request` and `gh run watch`, or, in a remote session, by subscribing to the PR's activity. Either is fine.

Merge only once the user says so for this PR, and only with a merge commit:

```sh
gh api -X PUT repos/gabrielcpule/iskillo/pulls/<pr>/merge -f merge_method=merge
```

## 8. Report

End with: each ticket's head SHA, the `batch/<n>` tip, the verified SHA and where `integration/v0.1` now points; the verify run's link (and any rerun); the PR's link and its checks; whether it's merged; and everything not verified. Then remove `<wt>/target` and `<wt>/app/ui/node_modules`.
