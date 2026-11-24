# Project-scoped changes are "Just me" by default

When a user Turns an Item on or off for a Project, iskillo stores it for that user only, unless they explicitly choose **Shared via git**. Claude Code has a per-user project file (`.claude/settings.local.json`). Codex and OpenCode only have project files that are usually committed. For those, iskillo warns that the file is shared with the team and offers to write a Just-me equivalent in the user's global config keyed to that Project, or explains that it isn't possible. The main audience is solo, non-expert users, who would otherwise silently commit tool settings into team repos and change teammates' setups.

## Consequences

- Every Project-scoped setting in the UI is labelled Just me or Shared via git.
- Harness adapters need two write targets per Project setting, and must report when a Just-me write isn't possible.
