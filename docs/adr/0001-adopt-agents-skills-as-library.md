# Adopt `~/.agents/skills` as the Library instead of an iskillo-owned store

The Library is the existing `~/.agents/skills` folder. iskillo reads and writes the `npx skills` lock file (`~/.agents/.skill-lock.json` v3, or `$XDG_STATE_HOME/skills/`) exactly, preserving fields it doesn't understand. It doesn't keep its own store under `~/.iskillo`. Codex and OpenCode already read this folder natively, the `npx skills` CLI owns it, and users (including the author) already have skills there. An iskillo-only store would compete with those installers and Codex wouldn't see it. Skills are Linked only into Harnesses that don't already read the Library, never creating duplicates. On Windows they're Linked with junctions. MCP Servers and Plugins aren't kept in the Library: iskillo edits each Harness's own config for them, because nobody in the ecosystem links those.

## Considered Options

- **Own store (`~/.iskillo/library`) + import**: full control, but it competes with `npx skills` and Orchestra and isn't visible to Codex natively.
- **Per-Harness copies only**: no shared state, but copies drift and every Update has to be applied N times.

## Consequences

- iskillo is never the only writer of the lock file. It must re-read before writing and tolerate edits made by other tools.
- Installing to the Library makes a Skill visible to Native Harnesses at once, so Install has to Turn off the Skill in every Native Harness the user didn't pick.
