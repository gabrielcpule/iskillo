# Claude Code hooks and permissions for iskillo

`.claude/settings.json` wires these hooks for every Claude Code session on this repository, including the maintainer's coordinator and its subagents. They are Node scripts (Node is already needed for the UI), started through small `sh` launchers. The case tables keep this page honest: `node --test .claude/hooks/*.test.mjs` (CI runs them in the Linux build job).

| Hook | Event (matcher) | What it does |
| :- | :- | :- |
| `guard.sh` → `guard.mjs` (#106) | `PreToolUse` (`Bash`) | Refuses the repository's "never" commands (rules below) by exiting 2 with one line on stderr, which Claude reads. Anything else exits 0 and the normal permission flow applies. |
| `format-file.sh` → `format-file.mjs` (#111) | `PostToolUse` (`Edit\|Write\|MultiEdit`) | For a `.rs` file in an iskillo checkout (not under `target/`): `rustfmt --edition 2024` on that file. Silent when nothing changes; when it reformats, a note to Claude naming the files; when rustfmt can't parse it, exit 2 with rustfmt's message. |
| `check-before-stop.sh` → `check-before-stop.mjs` (#110) | `Stop` and `SubagentStop` | In the checkout of the hook input's `cwd`, for what `git status` shows changed: `rustfmt --edition 2024 --check` on changed `.rs` files, `pnpm typecheck` when `app/ui/src` or `app/ui/tests` changed, and a fixture reminder. Findings keep the agent working once; the next stop goes through. |

## How they run

- Claude Code runs the hooks from `$CLAUDE_PROJECT_DIR`, the folder the session started in, so a subagent in `/home/user/wt/<ticket>` runs the main checkout's copy of these scripts. The Stop check and the format hook work on the folder in the hook input (`cwd`, `tool_input.file_path`), and act only inside a folder that holds `crates/iskillo-core/Cargo.toml`.
- When `node` isn't on `PATH`, the launcher (`lib/node.sh`) lets the action go ahead and shows a warning once per session (a `systemMessage`). The format and Stop hooks do the same when `rustfmt`, `pnpm` or `app/ui/node_modules` is missing. Markers for "once" go in `<temp>/iskillo-claude-hooks/`.
- A hook that fails to start (or crashes) doesn't block anything: Claude Code treats any exit other than 0 and 2 as a non-blocking error, and these hooks don't set `onFailure`.
- The guard matches the `Bash` tool (Claude Code also runs it for `Monitor` commands). It doesn't read `PowerShell` tool commands. On Windows the launchers need Git Bash, which Claude Code uses for shell hooks when it's installed.
- Claude Code doesn't read a repository's hooks, `env` or permission rules in a cloud session that starts above several repositories, or in a cloud thread in a project (see the settings page linked below).

## The guard's rules

It splits the command line into simple commands the way a shell would (`lib/shell.mjs`): quotes, escapes, `;` `&&` `||` `|` `&`, newlines, `( … )`, commands inside `$( … )`, backticks and `<( … )`, redirections, here-documents and here-strings (their text is data, not commands). It looks through leading `VAR=value` assignments and the wrappers `env`, `sudo`, `doas`, `command` (not `command -v`), `builtin`, `exec`, `nohup`, `noglob`, `setsid`, `time`, `nice`, `ionice`, `stdbuf`, `timeout`, `watch`, `xargs`, `npx`, `pnpx`, `bunx` and `pnpm`/`npm`/`yarn`/`bun` `exec`/`dlx`/`x`. Within one command line it follows `cd <dir>`, `export HOME=…` and `export ISKILLO_COORDINATOR=1`.

| Rule | Refused | Let through |
| :- | :- | :- |
| Claude Code, Codex, OpenCode | `claude`, `codex` or `opencode` run as a program (by name or path, through a wrapper, or the npm packages `@anthropic-ai/claude-code`, `@openai/codex`, `opencode-ai`), even `--version` | the words as arguments, in quotes, comments, commit messages or here-documents; `command -v`, `which` |
| iskillo writes | `off`, `on`, `undo`, `uninstall`, `pin`, `unpin`, `make-available`, `install`, `clear-history` through `iskillo`, `target/*/iskillo` or `cargo run [-p iskillo-cli] -- <subcommand>` | with `--dry-run` or `--help`; with `HOME=/tmp/…` (or `/private/tmp/…`, no `..`, no variables) as an assignment, through `env [-i] HOME=/tmp/…`, or set or exported earlier in the line; the read-only subcommands |
| `git push` to main | a push whose destination is `main` (`main`, `HEAD:main`, `x:refs/heads/main`, `--delete main`, a bare push or `HEAD` while on `main`), and `--all`, `--branches`, `--mirror` and `:`, which push every branch | `ticket/*` and any other branch, tags |
| Force push | `--force`, `-f` (also in a bundle such as `-uf`), `--force-with-lease[=…]`, `--force-if-includes`, a `+refspec` | `--dry-run` and other options |
| Protected branches | a push to `integration/*`, `batch/*` or `verify/*` without the opt-in | the same with the opt-in |
| Session links in commits | `git commit` whose arguments (`-m`, `--message`, `--trailer`, …) or here-document (`-F -`, `"$(cat <<'EOF' … EOF)"`) contain `Claude-Session:` or `claude.ai/code/session` (any case) | `Co-Authored-By:` trailers; the words in other commands |

A bare `git push [remote]` is judged by the current branch (`git symbolic-ref`), and also by its upstream when `push.default` is `upstream`. Text a shell would refuse (an unterminated quote) runs nothing and is let through.

### The coordinator opt-in

A hook runs with the session's environment, not the command's, so the guard takes the opt-in two ways:

- a leading assignment on the push itself: `ISKILLO_COORDINATOR=1 git push origin HEAD:verify/batch-7` (or `env ISKILLO_COORDINATOR=1 git push …`, or `export ISKILLO_COORDINATOR=1 && git push …`);
- `ISKILLO_COORDINATOR=1` in the environment Claude Code was started with.

The git hooks (#107) read the same variable from their environment, which the prefix form sets for the `git` process. The opt-in never allows a push to `main` or a force push.

### What it doesn't catch

The guard only reads the command text. It catches honest mistakes; it is not a lock. These get past it: `bash -c '…'` and `sh -c '…'` (the quoted text isn't read), `eval`, a script file, a variable or `$( … )` output used as the program name, a git alias, `$( … )` inside an unquoted here-document, `git commit -F <file>` (the file isn't read), and the `PowerShell` tool. The git hooks (#107) are the backstop for commit messages, including `-F`, and pushes.

## The Stop check

- Changed files come from `git status --porcelain=v1 -z --untracked-files=all` at the root of the `cwd`'s checkout (renames as their new path; paths with spaces are fine). Deleted files are skipped.
- **Rust:** `rustfmt --edition 2024 --check -l` on the changed `.rs` files. The workspace is `edition = "2024"` and has no `rustfmt.toml`, so this matches CI's `cargo fmt --all --check`; like `rustfmt <file>`, it also checks the modules those files declare with `mod`.
- **UI:** `pnpm typecheck` in `app/ui` when anything under `app/ui/src` or `app/ui/tests` changed, skipped (with a warning) when `app/ui/node_modules` is missing.
- **Fixtures:** when something under `crates/iskillo-core/src` or `app/src-tauri/src` changed and nothing under `app/ui/tests/fixtures` did, a reminder naming each `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_*fixtures` command (from the files in `app/src-tauri/tests/`), worded "if the commands' output may have changed".
- Findings go to Claude as `{"decision":"block","reason":…}` with exit 0, which keeps the agent working. Claude Code documents that exit 2 on `Stop`/`SubagentStop` with nothing on stdout and "No such file" or "can't open" on stderr is taken for a missing script, and rustfmt can print such text, so this hook uses the JSON form. When `stop_hook_active` is true (the agent is already continuing because of a stop hook) it lets the stop through without checking, so it blocks at most once in a row. Messages start with `iskillo check-before-stop`, apart from any stop hook the environment adds.
- No clippy, build or test run. On this repository it takes well under a second on a clean tree or a one-file change, plus the time of `pnpm typecheck` when the UI changed.

## Formatting after an edit: formats, doesn't only report

Rewriting a file Claude has just edited could make its next `Edit` of that file fail as "modified since read". Claude Code's tools reference says an Edit of a file that changed on disk still applies when its `old_string` matches the current content exactly; otherwise Claude must read the file again. Tried in a session: after rustfmt changed a file, an Edit whose `old_string` came from untouched lines applied (with a note that the file had other changes), and one whose `old_string` held a line rustfmt had rewritten was refused ("File has been modified since read … Read it again"). So only edits that touch lines rustfmt changed need a fresh read, and well-formatted edits change nothing. The hook therefore formats the file, and when it does, tells Claude which files changed (`additionalContext`) so it reads them before such an edit.

## Pre-approved commands (#112)

`permissions.allow` in `.claude/settings.json` lets these run without a prompt (Claude Code applies a project's allow rules once you accept its workspace trust dialog):

- **Read only:** `git status`, `git diff`, `git log`, `git show`, `git branch` (bare, `--show-current`, `--list …`, `--contains …`), `git worktree list`, `gh issue view|list`, `gh run view|list|watch`, `gh pr view|checks`, and the read-only CLI commands `cargo run -p iskillo-cli -- list|projects|plugins|bundles|check-setup|search …` and `-- --version`. `ask` rules still prompt for `git diff|log|show … --output…`, which writes a file.
- **Build, test, format:** `cargo build`, `cargo test`, `cargo clippy` (`--fix` asks), `cargo fmt` (writes files when run without `--check`), `cargo deny check`, and in `app/ui` `pnpm install --frozen-lockfile`, `pnpm typecheck`, `pnpm build`, `pnpm test`.
- **Writes refs only:** `git fetch` (`--upload-pack` asks).

Left out, so they still ask: every iskillo command that writes, `git push`, `git commit`, `gh issue create|edit|close`, `gh pr create|merge`, `gh api`, and anything that deletes.

**Builds and installs run code.** `cargo build`, `cargo test` and `cargo clippy` run build scripts and proc macros, `pnpm install` runs packages' install scripts, and `pnpm test` runs the test files. That's fine on the maintainer's branches. When reviewing an untrusted pull request branch, don't pre-approve them: add `ask` rules for them in your `.claude/settings.local.json` (ask rules win over allow rules), or review from a folder whose trust dialog you haven't accepted, where Claude Code holds the project's allow rules; and read the diff, `.claude/` included, before building.

**Variable prefixes don't match.** A rule such as `Bash(cargo test *)` matches past only the leading variables Claude Code counts as known-safe, and its permissions page doesn't list them, so `CARGO_TARGET_DIR=… CARGO_BUILD_JOBS=1 cargo test …` can still prompt. A rule written with the prefix and a wildcard (`Bash(CARGO_TARGET_DIR=* cargo test *)`) would also match `CARGO_TARGET_DIR=x <any program> cargo test`, so it isn't listed. Instead:

- pass the per-worktree values as arguments, which the rules match: `cargo test --target-dir /home/user/wt/<ticket>/target -j 1 …` (also `cargo build`, `cargo clippy`);
- the stable one is in the `env` block: `CARGO_PROFILE_DEV_DEBUG=0` (no debug info, which keeps test binaries small; CI uses `line-tables-only`).

`gh issue …` and `gh pr …` are refused in Claude Code's remote sessions, where only `gh api` works; those rules help on local machines. Personal additions go in `.claude/settings.local.json`, which `.gitignore` ignores.

## Sources

- Claude Code hooks reference: <https://code.claude.com/docs/en/hooks> (events and matchers, input fields `tool_input.command`, `tool_input.file_path`, `cwd`, `session_id`, `stop_hook_active`; exit codes 0 and 2 and the non-blocking error; Stop/SubagentStop decision control and the missing-script rule; `$CLAUDE_PROJECT_DIR` and `cwd` in worktrees; hooks running in subagents and for Monitor commands).
- Claude Code permissions: <https://code.claude.com/docs/en/permissions> (rule syntax, `*` and `:*`, compound commands, wrappers and known-safe variables, deny → ask → allow, workspace trust).
- Claude Code settings: <https://code.claude.com/docs/en/settings> and <https://code.claude.com/docs/en/settings-reference> (`.claude/settings.json` vs `.claude/settings.local.json`, the `env` block).
- Claude Code tools reference, "Edit tool behavior": <https://code.claude.com/docs/en/tools-reference>.
