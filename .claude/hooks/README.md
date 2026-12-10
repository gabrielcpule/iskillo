# Claude Code hooks and permissions for iskillo

`.claude/settings.json` wires these hooks for every Claude Code session on this repository, including the maintainer's coordinator and its subagents. They are Node scripts (Node is already needed for the UI), started through small `sh` launchers. The case tables keep this page honest: `node --test .claude/hooks/*.test.mjs` (CI runs them in the build job on Linux and macOS; not yet on Windows, where the tests build POSIX paths).

| Hook | Event (matcher) | What it does |
| :- | :- | :- |
| `guard.sh` → `guard.mjs` (#106) | `PreToolUse` (`Bash`) | Refuses the repository's "never" commands (rules below) by exiting 2 with one line on stderr, which Claude reads. Anything else exits 0 and the normal permission flow applies. |
| `format-file.sh` → `format-file.mjs` (#111) | `PostToolUse` (`Edit\|Write\|MultiEdit`) | For a `.rs` file in an iskillo checkout (not under `target/`): `rustfmt --edition 2024` on that file. Silent when nothing changes; when it reformats, a note to Claude naming the files; when rustfmt can't parse it, exit 2 with rustfmt's error lines and locations (no source lines). |
| `check-before-stop.sh` → `check-before-stop.mjs` (#110) | `Stop`, `SubagentStop`, and `PreToolUse` (`SubagentHandback`) | In each iskillo checkout the agent worked in, for what `git status` shows changed: `rustfmt --edition 2024 --check` on changed `.rs` files, `tsc --noEmit` when `app/ui/src` or `app/ui/tests` changed, and a fixture reminder. Findings keep the agent working once. |

## How they run

- Claude Code runs the hooks from `$CLAUDE_PROJECT_DIR`, the folder the session started in, so a subagent working in `/home/user/wt/<ticket>` runs the main checkout's copy of these scripts. They act only on folders that hold `crates/iskillo-core/Cargo.toml`.
- When `node` isn't on `PATH`, the launcher (`lib/node.sh`) lets the action go ahead and shows a warning once per session (a `systemMessage`). The format and Stop hooks do the same when `rustfmt`, `app/ui/node_modules` or TypeScript is missing. Markers for "once" and the hand-back state go in a per-user folder, `iskillo-claude-hooks-<uid>` in `$XDG_RUNTIME_DIR` or the system temp folder, created owner-only (0700), or tightened to 0700 when it already exists and is ours. It isn't used when it is a link, not a folder, or owned by another user, and markers are never written through a link; without a usable folder the hooks keep no state and fail open (a warning repeats, a hand-back is never denied).
- A hook that fails to start (or crashes) doesn't block anything: Claude Code treats any exit other than 0 and 2 as a non-blocking error, and these hooks don't set `onFailure`.
- The guard matches the `Bash` tool (Claude Code also runs it for `Monitor` commands). It doesn't read `PowerShell` tool commands. On Windows the launchers need Git Bash, which Claude Code uses for shell hooks when it's installed.
- Claude Code doesn't read a repository's hooks, `env` or permission rules in a cloud session that starts above several repositories, or in a cloud thread in a project (see the settings page linked below).

## The guard's rules

It splits the command line into simple commands the way a shell would (`lib/shell.mjs`): quotes, escapes, `;` `&&` `||` `|` `&`, newlines, `( … )`, commands inside `$( … )` (also inside `${ … }`), backticks and `<( … )`, redirections, here-documents and here-strings (their text is data, not commands), array assignments `name=( … )` and `case` patterns (data too; `case`, `in` and `esac` count only unquoted and unescaped). It reads the body of `function name { … }` and `name() { … }`, and the command after `coproc` or `!`, and a group after a wrapper (`time { … }`). It looks through leading `VAR=value` assignments and the wrappers `env`, `sudo`, `doas`, `command` (not `command -v`), `builtin`, `exec`, `nohup`, `noglob`, `setsid`, `time`, `nice`, `ionice`, `stdbuf`, `timeout`, `watch`, `xargs`, `npx`, `pnpx`, `bunx` and `pnpm`/`npm`/`yarn`/`bun` `exec`/`dlx`/`x`. Within one command line it follows `cd <dir>`, `HOME=…` / `export HOME=…`, `export` / `unset ISKILLO_COORDINATOR`, and the identity variables (`GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_EMAIL`, `EMAIL`) set, exported or unset, as a shell would: a change inside `( … )`, `$( … )` or one part of a pipeline doesn't reach the commands after it, while one inside `{ …; }` does.

| Rule | Refused | Let through |
| :- | :- | :- |
| Claude Code, Codex, OpenCode | `claude`, `codex` or `opencode` run as a program (by name or path, through a wrapper, or the npm packages `@anthropic-ai/claude-code`, `@openai/codex`, `opencode-ai`), even `--version` | the words as arguments, in quotes, comments, commit messages, here-documents, arrays or `case` patterns; `command -v`, `which` |
| iskillo writes | `off`, `on`, `undo`, `uninstall`, `pin`, `unpin`, `make-available`, `install`, `clear-history` through `iskillo`, `target/*/iskillo` or `cargo run [-p iskillo-cli] -- <subcommand>` | with `--dry-run` or `--help`; with `HOME=/tmp/…` (or `/private/tmp/…`, no `..`, no variables) as an assignment, through `env [-i] HOME=/tmp/…`, or set or exported earlier in the line; the read-only subcommands |
| `git push` to main | a push whose destination is `main` (`main`, `HEAD:main`, `x:refs/heads/main`, `x:heads/main`, `--delete main`, a bare push, `HEAD` or `@` while on `main`), and `--all`, `--branches`, `--mirror` and `:`, which push every branch | `ticket/*` and any other branch, tags |
| Force push | `--force`, `-f` (also in a bundle such as `-uf`), `--force-with-lease[=…]`, `--force-if-includes`, a `+refspec` | `--dry-run` and other options |
| Protected branches | a push to `integration/*`, `batch/*` or `verify/*` without the opt-in | the same with the opt-in |
| Session links in commits | `git commit` whose arguments (`-m`, `--message`, `--trailer`, …), here-document or here-string, or the text of the commands piped into it (`printf … \| git commit -F -`, also from a `{ …; }` or `( … )` group, nested or not), hold a line starting `Claude-Session:` (spaces allowed, any case; a `\n` or `\r` escape starts a line too, and `--trailer Claude-Session=…` counts) or a `claude.ai/code/session_` link anywhere: the git hooks' patterns (`.githooks/rules.sh`) | `Co-Authored-By:` trailers; the trailer or link named in prose (`no Claude-Session: line`, `the claude.ai/code/session link`), as the git hooks let through; the words in other commands |
| Agent identities | any `git` command run with `GIT_AUTHOR_EMAIL`, `GIT_COMMITTER_EMAIL` or `EMAIL` (assigned, exported earlier in the same shell, not inside an earlier `( … )`, or in the session's environment), or `user.email` / `author.email` / `committer.email` given by `git -c`, `git --config-env` (from a variable followed the same way) or `GIT_CONFIG_KEY_<n>` / `GIT_CONFIG_VALUE_<n>`, set to an AI agent's own address; `git commit --author` (or a prefix git takes, `--au` and longer) naming one; `git config [set] [--global\|-f <file>…] user.email` (or `author.email`, `committer.email`) setting one. The addresses are the git hooks' (`.githooks/rules.sh`): Claude Code's, Codex's, Cursor's and GitHub Copilot's agent addresses and any GitHub App `[bot]` address, any case | the address in a `Co-Authored-By:` trailer; `git log --author=…`; reading `git config user.email` |

git accepts any unambiguous prefix of a long option, so for `git push` a long option of three or more characters that begins one of the refused options counts as it (`--force-w`, `--forc`, `--mir`); an ambiguous prefix makes git refuse the command anyway. A bare `git push [remote]` is judged by the current branch (`git symbolic-ref`), and also by its upstream when `push.default` is `upstream`. Text a shell would refuse (an unterminated quote) runs nothing and is let through.

### The coordinator opt-in

A hook runs with the session's environment, not the command's, so the guard takes the opt-in two ways:

- a leading assignment on the push itself: `ISKILLO_COORDINATOR=1 git push origin HEAD:verify/batch-7` (or `env ISKILLO_COORDINATOR=1 git push …`, or `export ISKILLO_COORDINATOR=1 && git push …`);
- `ISKILLO_COORDINATOR=1` in the environment Claude Code was started with.

The git hooks (#107) read the same variable from their environment, which the prefix form sets for the `git` process. The opt-in never allows a push to `main` or a force push.

### The same rules as the git hooks

The guard refuses what the git hooks (#107, `.githooks/`, turned on with `git config core.hooksPath .githooks`) refuse, so an agent hears it before git does: the same session-link patterns and AI agent addresses (`.githooks/rules.sh`), and pushes to the same branches with the same opt-in (`.githooks/pre-push`). `rules.test.mjs` compares them as text and runs the same cases through both; it fails when one side changes alone. The guard never reads a script's contents, so `sh scripts/test-githooks.sh`, which makes commits with agent addresses and session links in a scratch repository to test the hooks, runs.

### What it doesn't catch

The guard only reads the command text. It catches honest mistakes; it is not a lock. These get past it: `bash -c '…'` and `sh -c '…'` (the quoted text isn't read), `eval`, a script file, a variable or `$( … )` output used as the program name, a git alias, `$( … )` inside an unquoted here-document, `git commit -F <file>` (the file isn't read), a message reaching `git commit -F -` other than through a pipe, here-document or here-string on the same line, and the `PowerShell` tool. For identities: a config file edited or included (`git config --edit`, `-c include.path=…`, an editor). The git hooks (#107) are the backstop for commit messages, including `-F`, identities, and pushes.

## The Stop check

**Which checkouts.** Agents reach a worktree with `cd /home/user/wt/<ticket> && …` or `git -C …`, which leaves the hook input's `cwd` at the folder the session started in. So it reads the agent's transcript, whose path the hook input gives (`agent_transcript_path` on SubagentStop, `transcript_path` on Stop; for a hand-back, `<session>/subagents/agent-<agent_id>.jsonl` beside `transcript_path`, the layout of the hooks reference's example, when that file exists). It reads the last 16 MB, and in each JSON line the `tool_use` blocks (relative paths against the line's `cwd`). Claude Code doesn't document the transcript's line format, so this part is best-effort. At most 12 checkouts.

- **Main session (Stop):** its `cwd`, and the folders of the files it edited (Edit, Write, MultiEdit, NotebookEdit). Not folders it only `cd`ed into: the coordinator reviews worktrees other agents are still writing.
- **Subagent (SubagentStop, hand-back):** the folders of the files it edited, and those where its Bash commands built, tested, formatted or committed: `cargo build|test|clippy|fmt|check|run|bench` (in `cargo -C` or the folder of `--manifest-path` if given, also with `+toolchain` and other global options first), `pnpm`/`rustfmt`/`tsc`/`playwright` (in `pnpm --dir`/`-C` if given), `git add|commit|mv|rm|apply|am|merge|cherry-pick|revert|restore|stash` (in `git -C` if given), and a script in a `scripts/` folder run with `sh`/`bash` or by path (in that script's checkout). It looks through leading assignments, `env`, `timeout`, `time` and `nice`. Each counts in the folder the last `cd` moved to in the same command line (or `env -C`), as a shell would: a `cd` inside `( … )`, `$( … )` or one part of a pipeline stays there, one inside `{ …; }` doesn't. `node`, `npm` and `npx` don't count: agents run them anywhere. Never its `cwd` on its own, which is the coordinator's checkout, nor a folder it only looked at (`git -C … worktree add`, `git log`, `cat`).

**What it checks,** in each checkout, for what `git status --porcelain=v1 -z --untracked-files=all` shows changed (renames as their new path; paths with spaces are fine; deleted files skipped):

- **Rust:** `rustfmt --edition 2024 --check -l` on the changed `.rs` files. The workspace is `edition = "2024"` and has no `rustfmt.toml`, so this matches CI's `cargo fmt --all --check`; like `rustfmt <file>`, it also checks the modules those files declare with `mod`. Any rustfmt error output (a file that doesn't parse) is reported, alongside the unformatted files.
- **UI:** when anything under `app/ui/src` or `app/ui/tests` changed, `tsc --noEmit` in `app/ui` with Node, from `node_modules/@typescript/native/bin/tsc` (TypeScript 7) or else `node_modules/typescript/bin/tsc`, which is what `pnpm typecheck` runs. It doesn't go through pnpm: pnpm can check and install dependencies (running packages' install scripts) before a script. It never installs anything. It skips with a warning when `node_modules` or TypeScript is missing, and warns when `node_modules/.modules.yaml` is older than `pnpm-lock.yaml`.
- **No quoted source** (#51): rustfmt's errors are shown as their `error:` lines, cut before any quoted token, and `-->` locations, without the source excerpt; tsc's as `file(line,col): error TSnnnn: …` lines cut before the first quote. A secret in a file never reaches the findings, Claude's context or the transcript through this hook (tested with planted values). The format hook shows rustfmt's errors the same way.
- **Fixtures:** when something under `crates/iskillo-core/src` or `app/src-tauri/src` changed and nothing under `app/ui/tests/fixtures` did, a reminder naming each `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_*fixtures` command (from the files in `app/src-tauri/tests/`), worded "if the commands' output may have changed". It comes once per set of changed core files: again only when that set changes.

**How it keeps the agent working.**

- `Stop` / `SubagentStop`: `{"decision":"block","reason":…}` with exit 0. Claude Code documents that exit 2 on these events with nothing on stdout and "No such file" or "can't open" on stderr is taken for a missing script, and rustfmt can print such text, so this hook uses the JSON form. When `stop_hook_active` is true (the agent is already continuing because of a stop hook) it lets the stop through without checking.
- `PreToolUse` on `SubagentHandback`: in auto mode a subagent delivers its report through that tool before it stops, so a block at SubagentStop would come after the report. The hooks reference documents that denying a `SubagentHandback` call makes Claude Code tell the subagent, up to three times, that its report wasn't delivered and to call the tool again, and that a subagent denied every time ends without delivering it. So the hook denies a hand-back only when it has findings (the reason lists them), and never twice in a row: the hand-back after a denied one always goes through. It denies only once the denial is saved and read back; if the state folder can't be used or written, it lets the hand-back through and puts the findings in a `systemMessage` instead. The SubagentStop after a hand-back that went through is skipped. A resumed subagent's next hand-back is checked again, and a round that ends without a hand-back is checked at its SubagentStop. The state is one small file per subagent in the markers folder.
- Messages start with `iskillo check-before-stop`, apart from any stop hook the environment adds. No clippy, build or test run. On this repository it takes well under a second on a clean tree or a one-file change, plus `tsc` when the UI changed.

**By hand.** Until the hooks are in the main checkout (and as a check of your own), run it on your worktree before handing back. It prints what it finds and exits 1 when there is something:

```sh
printf '{"cwd":"/home/user/wt/<ticket>"}' | sh /home/user/wt/<ticket>/.claude/hooks/check-before-stop.sh
```

## Formatting after an edit: formats, doesn't only report

Rewriting a file Claude has just edited could make its next `Edit` of that file fail as "modified since read". Claude Code's tools reference says an Edit of a file that changed on disk still applies when its `old_string` matches the current content exactly; otherwise Claude must read the file again. Tried in a session: after rustfmt changed a file, an Edit whose `old_string` came from untouched lines applied (with a note that the file had other changes), and one whose `old_string` held a line rustfmt had rewritten was refused ("File has been modified since read … Read it again"). So only edits that touch lines rustfmt changed need a fresh read, and well-formatted edits change nothing. The hook therefore formats the file, and when it does, tells Claude which files changed (`additionalContext`) so it reads them before such an edit.

## Pre-approved commands (#112)

`permissions.allow` in `.claude/settings.json` lets these run without a prompt (Claude Code applies a project's allow rules once you accept its workspace trust dialog):

- **Read only:** `git status`, `git diff`, `git log`, `git show`, `git branch` (bare, `--show-current`, `--list …`, `--contains …`), `git worktree list`, `gh issue view|list`, `gh run view|list|watch`, `gh pr view|checks`, and the read-only CLI commands `cargo run -p iskillo-cli -- list|projects|plugins|bundles|check-setup|search …` and `-- --version`.
- **Build, test, format:** `cargo build`, `cargo test`, `cargo clippy`, `cargo fmt` (writes files when run without `--check`), `cargo deny check`, and in `app/ui` `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm lint`, `pnpm build`, `pnpm test` (exactly: Playwright's `--config` and `--reporter`, and ESLint's `--config`, `--rulesdir` and `--plugin`, load code).
- **Repository checks, exactly as written:** `scripts/check-agents-docs.sh`, `sh scripts/test-githooks.sh` (commits only in a scratch repository under the temp folder) and `scripts/preflight.sh` (bare or `--only rust|ui|repo`; it installs nothing, not even a toolchain or pnpm, and runs `pnpm lint` without letting pnpm install first).
- **Writes refs only:** `git fetch`.

`ask` rules, which win over allow rules, still prompt for the forms that run or write something else: `cargo … --config …` (a `build.rustc-wrapper` runs any program), `cargo clippy … --fix`, `git diff|log|show … --output…` (writes a file), and `git fetch … --u…` (`--upload-pack` runs a program). The patterns cover option abbreviations where the tool accepts them: git takes `--upl` for `--upload-pack` (tried: it runs the program), hence `--u`; git refuses abbreviations of `--output` for diff, log and show (tried with git 2.43), and cargo refuses abbreviated options (`--conf`, `--fi`).

Left out, so they still ask: every iskillo command that writes, `git push`, `git commit`, `gh issue create|edit|close`, `gh pr create|merge`, `gh api`, and anything that deletes.

**Builds and installs run code.** `cargo build`, `cargo test` and `cargo clippy` run build scripts and proc macros (of whichever workspace `--manifest-path` names), `pnpm install` runs packages' install scripts, `pnpm test` runs the test files, and `pnpm lint`, `sh scripts/test-githooks.sh` and `scripts/preflight.sh` run the repository's ESLint config, git hooks and hook tests. That's fine on the maintainer's branches. When reviewing an untrusted pull request branch, don't pre-approve them: add `ask` rules for them in your `.claude/settings.local.json` (ask rules win over allow rules), or review from a folder whose trust dialog you haven't accepted, where Claude Code holds the project's allow rules; and read the diff, `.claude/` included, before building.

**Making the rules match from a worktree.** A rule matches the command's start, after Claude Code strips only the leading variables it counts as known-safe (its permissions page doesn't list them). So `CARGO_TARGET_DIR=… cargo test …` can still prompt, and `cd /home/user/wt/<ticket> && cargo test` prompts for the `cd` when the worktree is outside the session's working directories. A rule written with a prefix and a wildcard (`Bash(CARGO_TARGET_DIR=* cargo test *)`) would also match `CARGO_TARGET_DIR=x <any program> cargo test`, so none is listed. Instead:

- pass the worktree as arguments, which the rules match without a `cd`:
  ```sh
  cargo test --manifest-path /home/user/wt/<ticket>/Cargo.toml --target-dir /home/user/wt/<ticket>/target -j 1 --workspace --locked --no-fail-fast
  cargo clippy --manifest-path /home/user/wt/<ticket>/Cargo.toml --target-dir /home/user/wt/<ticket>/target -j 1 --workspace --all-targets --locked -- -D warnings
  cargo fmt --manifest-path /home/user/wt/<ticket>/Cargo.toml --all --check
  ```
- or add the worktrees' parent to your working directories in `.claude/settings.local.json`, so a `cd` into them doesn't prompt (the UI checks need it: `pnpm` is approved only as `cd app/ui && pnpm …`):
  ```json
  { "permissions": { "additionalDirectories": ["/home/user/wt"] } }
  ```
  Claude Code still prompts for a `cd` into another folder followed by `git`, since git there can run that folder's hooks.
- `scripts/preflight.sh` (and its `--only …` forms) matches its allow rule only when run as written, from inside the worktree (`cd /home/user/wt/<ticket> && scripts/preflight.sh`, which needs the worktrees' parent in your working directories, above); by absolute path (`/home/user/wt/<ticket>/scripts/preflight.sh`) it prompts. The same goes for `scripts/check-agents-docs.sh` and `sh scripts/test-githooks.sh`.
- the stable variable is in the `env` block: `CARGO_PROFILE_DEV_DEBUG=0` (no debug info, which keeps test binaries small; CI uses `line-tables-only`).

`gh issue …` and `gh pr …` are refused in Claude Code's remote sessions, where only `gh api` works; those rules help on local machines. Personal additions go in `.claude/settings.local.json`, which `.gitignore` ignores.

## Sources

- Claude Code hooks reference: <https://code.claude.com/docs/en/hooks> (events and matchers, input fields `tool_input.command`, `tool_input.file_path`, `cwd`, `session_id`, `transcript_path`, `agent_transcript_path`, `agent_id`, `stop_hook_active`; exit codes 0 and 2 and the non-blocking error; Stop/SubagentStop decision control and the missing-script rule; `SubagentHandback` and what denying it does; `$CLAUDE_PROJECT_DIR` and `cwd` in worktrees; hooks running in subagents and for Monitor commands).
- Claude Code permissions: <https://code.claude.com/docs/en/permissions> (rule syntax, `*` and `:*`, compound commands, wrappers and known-safe variables, deny → ask → allow, workspace trust, read-only commands and `cd`, `additionalDirectories`).
- Claude Code settings: <https://code.claude.com/docs/en/settings> and <https://code.claude.com/docs/en/settings-reference> (`.claude/settings.json` vs `.claude/settings.local.json`, the `env` block).
- Claude Code tools reference: <https://code.claude.com/docs/en/tools-reference> ("Edit tool behavior"; `SubagentHandback`). The `.claude` directory page, <https://code.claude.com/docs/en/claude-directory>, says where transcripts and subagent transcripts are kept.
