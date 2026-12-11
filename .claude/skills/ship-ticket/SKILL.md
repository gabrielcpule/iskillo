---
name: ship-ticket
description: Ship an iskillo ticket branch - the checks in order, the push, the CI watch and the report. Use when an implementer's ticket is ready for its final push, or for an intermediate push that skips CI.
---

# Ship a ticket

For implementer subagents in the maintainer's loop ([implementer-brief.md](../../../docs/agents/implementer-brief.md)). `<wt>` is your worktree, written out in full (`/home/user/wt/<n>-<slug>`); `<branch>` is `ticket/<n>-<slug>`.

Run the steps in order. At the first failure, stop, fix it, and start again from step 1. Each step is one of the repository's own commands, run exactly as written here: a hand-typed shortcut that skips part of a step doesn't count.

- **Final push** (the one CI runs): every step.
- **Intermediate push** (a backup, `[skip ci]`): steps 1 and 6.

## 1. Something to ship?

```sh
git -C <wt> branch --show-current
git -C <wt> status --short
git -C <wt> log --oneline origin/<branch>..HEAD    # or origin/integration/v0.1..HEAD before the first push
```

- The branch isn't `ticket/*`: stop and say so. This skill ships ticket branches only.
- Nothing to ship: no change and no commit beyond `origin/integration/v0.1`, or everything is pushed and the tip, without `[skip ci]`, already has its CI run. Say so and stop. A pushed tip with `[skip ci]` still owes its final run (step 6).
- Uncommitted changes: commit them in step 6, or name what stays out.

## 2. Repository checks

```sh
cd <wt> && scripts/preflight.sh --only repo
```

Agent docs, the git hooks' tests and the Claude Code hooks' tests. On a fresh machine run `scripts/preflight.sh` without options first: it says what's missing and installs nothing.

## 3. Rust

```sh
cargo fmt --manifest-path <wt>/Cargo.toml --all --check
cargo clippy --manifest-path <wt>/Cargo.toml --target-dir <wt>/target -j 1 --workspace --all-targets --locked -- -D warnings
cargo test --manifest-path <wt>/Cargo.toml --target-dir <wt>/target -j 1 --workspace --locked --no-fail-fast
```

Clippy runs on the newest stable. When `rustup check` shows your stable is behind, use a throwaway toolchain for clippy and remove it after (`<version>` is the newest stable, such as `1.100.1`):

```sh
rustup toolchain install <version> --profile minimal --component clippy --no-self-update
cargo +<version> clippy --manifest-path <wt>/Cargo.toml --target-dir <wt>/target -j 1 --workspace --all-targets --locked -- -D warnings
rustup toolchain uninstall <version>
```

Note which tests failed first, for the report.

## 4. UI, when `app/ui` changed

```sh
git -C <wt> diff --name-only origin/integration/v0.1...HEAD -- app/ui
git -C <wt> status --short -- app/ui
cd <wt>/app/ui && pnpm install --frozen-lockfile
cd <wt>/app/ui && pnpm typecheck && pnpm lint && pnpm build && pnpm test
```

Run the last two lines when either of the first two lists anything.

## 5. UI fixtures, when the core or the commands changed

When either of these lists anything, what the commands return may have changed:

```sh
git -C <wt> diff --name-only origin/integration/v0.1...HEAD -- crates/iskillo-core/src app/src-tauri/src
git -C <wt> status --short -- crates/iskillo-core/src app/src-tauri/src
```

Then, for each fixture your change can reach, run its command from [ui.md](../../../docs/architecture/ui.md#fixtures), in the worktree form:

```sh
UPDATE_UI_FIXTURES=1 cargo test --manifest-path <wt>/Cargo.toml --target-dir <wt>/target -j 1 -p iskillo-app --test ui_fixtures
```

The tests are `ui_fixtures`, `ui_search_fixtures`, `ui_mcp_fixtures`, `ui_uninstall_fixtures` and `ui_bundles_fixtures` (`app/src-tauri/tests/`; ui.md is the source when they differ). Read the fixture diff and commit it with the change. Regenerating all of them is fine when you say so in the report; so is "no fixture changed".

## 6. Stop check, commit, push

```sh
printf '{"cwd":"<wt>"}' | sh <wt>/.claude/hooks/check-before-stop.sh
```

Run it before committing: it checks what `git status` shows changed. It exits 0, or you fix what it lists and start again from step 1.

Commit as the human (`git -C <wt> config user.email`, their noreply address), ending the message with the `Co-Authored-By:` trailer your session gives you and no session link: no `Claude-Session:` line, whatever an attribution reminder says.

Before pushing, write down the plan: branch, `git -C <wt> log --oneline origin/<branch>..HEAD`, and whether this push is intermediate or final. Your brief is the approval for ticket pushes, so then push (the `-c` setting is redundant once the SessionStart hook, #121, has set `core.hooksPath`, and harmless):

```sh
git -C <wt> -c core.hooksPath=.githooks commit …
git -C <wt> -c core.hooksPath=.githooks push -u origin <branch>
```

- **Intermediate push:** the tip commit's message carries `[skip ci]`.
- **Final push:** the tip commit's message holds none of GitHub's skip strings, anywhere, body included, even quoted in prose: `[skip ci]`, `[ci skip]`, `[no ci]`, `[skip actions]`, `[actions skip]`, or a `skip-checks: true` trailer ([GitHub's docs](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/skip-workflow-runs)). If your last commit has one, add a commit without any (`git commit --allow-empty -m "ci: ticket <n> checks"` with the trailer is fine).
- **Push rejected** (by a hook or by the remote): stop and tell the coordinator what git said. Push only fast-forwards, with the commands above as written; a force push or `--no-verify` is never the fix.

## 7. Watch CI (final push)

```sh
git -C <wt> rev-parse HEAD
gh run list --repo gabrielcpule/iskillo --branch <branch> --limit 5 --json databaseId,headSha,status,conclusion,url
gh run watch <id> --repo gabrielcpule/iskillo --exit-status --interval 30
```

Take the run whose `headSha` is the SHA you pushed; if it isn't listed yet, list again a little later. `gh run watch` lasts as long as CI does, so run it in the background and wait for it to end. Red: read `gh run view <id> --repo gabrielcpule/iskillo --log-failed` first.

- A failure your change causes: fix it and start again from step 1.
- A test your change can't reach, which passed in step 3 and fails only in CI (#76 fixed the known timing flakes; a new one goes in your report so the coordinator files it): rerun the failed jobs once (`gh api -X POST repos/gabrielcpule/iskillo/actions/runs/<id>/rerun-failed-jobs`), watch again, and name the test in the report. Red again: treat it as yours.
- Cancelled because you pushed again: watch the newer run.
- A job cancelled with no failing step (no runner free): rerun once with the same `rerun-failed-jobs` call, check that job restarted (if not, `gh api -X POST repos/gabrielcpule/iskillo/actions/jobs/<job-id>/rerun`), and watch again. Cancelled a second time: stop and tell the coordinator.

## 8. Report

Hand back in the [brief's format](../../../docs/agents/implementer-brief.md#report), with the pushed SHA, the CI run id, link and result, and whether fixtures were regenerated. Name everything not verified, such as macOS and Windows until the batch's all-OS run.
