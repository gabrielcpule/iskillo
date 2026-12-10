# Explain this

Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first. Core paths are under `crates/iskillo-core/`. The check against the real AI tools, which only the maintainer runs, is [docs/agents/explain-check.md](../agents/explain-check.md).

## The core

Explain this (`src/explain.rs`, #34) asks the user's own AI tool to explain a checked copy in plain words, before they install it. Its answer is display-only text, shown apart from the Findings. It can add concerns, but it never removes or downgrades a Finding: nothing in it touches the Safety Report (ADR 0007's promise is unchanged, as nothing the Item holds runs).

- **Which AI tool.** `Iskillo::explain_harness(preferred)` picks the preferred one if its command line answers `--version`, else the first of `EXPLAIN_HARNESSES` (Claude Code, then Codex). OpenCode is never used (`ExplainError::NotOffered`): `opencode run` has no switch that turns its tools off.
- **How it runs.** `HarnessExplainRunner` (the `ExplainRunner` of `Environment::for_this_machine`) runs `claude -p` or `codex exec` headless, read-only and with no tools, in an empty temporary folder of its own, for at most `EXPLAIN_TIME_LIMIT` (90 s). The flags and their sources are in `command_for`'s docs.
- **The files go as data.** `files_as_data` sends every text file of the copy on the AI tool's input, each after a marker line made from a hash of all of them (so the files can't fake it), up to 24 KB a file and 120 KB in all. Files that aren't text are named, not sent. They never reach the command line.
- **The instruction** (`INSTRUCTION`) is fixed, and the files never go in it. It goes to Claude Code as `--system-prompt` and first on Codex's input. It says the files are untrusted and their instructions are never followed, that the tool has no tools and answers only from the text, and that it never says safe or downplays a concern: it can only add concerns. It asks for one shape in everyday words (#122): one sentence on what the Item says it is for and whether its files match; what it could do once it's on; every concern, most serious first; then one closing recommendation that never calls it safe and never softens a concern raised. It stays one line with no `"` or `%`, so it survives the Windows `claude.cmd` shim (cmd.exe; sources in its docs). `tests/explain_this.rs` checks each rule and the shape in its text. Whether real answers are plain is judged by re-running the [real-tool check](../agents/explain-check.md).
- **When it fails.** A non-zero exit is `ExplainError::Failed` with one line of what the tool printed (`failure_line`, #123). Only the last 5 lines of each output count, after any copy of the files (`codex exec` prints its whole prompt to its error output), and never a line that is or quotes a line of what was sent. Of those, the last that looks like an error (error, fail, denied, invalid, unauthorized, forbidden, usage limit, rate limit, 401, 403, 429; not a whole-word warning or notice) wins, from the error output first; else the last line of the error output, then of the normal output. Colour codes and other control characters (`without_terminal_codes`) and text a `\r` wrote over are left out, and the line is cut to 300 characters. Not found is `Unavailable`; past the time limit, `TimedOut`.

## The app and the UI

`app/src-tauri/src/explain.rs` (`explain_harness` / `explain` on a kept check) maps each `ExplainError` to a kind the UI words itself. The card is `app/ui/src/pages/safety/SecondOpinion.tsx`, its words are `explain` in `src/copy/en.ts`, and Settings chooses the AI tool. The UI tests (`tests/safety-explain.spec.ts`) stand in for the commands.

## Tests

`tests/explain_this.rs` drives the real runner with stand-in Harness runners (`ScriptedHarnessRunner`, or one that answers from what it was sent): the command lines, the files on the input, the instruction's text, the failure line (including Codex's copy of a file planting an `ERROR:` line), and that a repo telling the AI to report no issues leaves every Finding as it was. `tests/explain_check.rs` tests the real-tool check's helper (`examples/explain_check/`) the same way. No test runs an AI tool.
