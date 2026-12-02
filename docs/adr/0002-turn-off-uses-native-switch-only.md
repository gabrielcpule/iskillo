# Turn off uses each Harness's native switch; it never removes links or files

Turning an Item off always writes the Harness's own off setting: Claude Code `skillOverrides: {"<folder name>": "off"}` (keyed by the Skill's folder name, never its SKILL.md `name`; see `inventory/claude_code.rs`), Codex `[[skills.config]] enabled = false`, OpenCode permission `deny`, plugin `enabledPlugins` / equivalent. It never deletes a link, copy or folder. Links and files change only on Install, Uninstall and Pin. The obvious approach (unlink to disable) would destroy links that other installers (Orchestra, `npx skills`) created and would recreate. It also isn't cleanly reversible, and it doesn't match how users already manage this: the author has ~130 skills turned off via `skillOverrides`.

## Consequences

- An Item that is turned off is still on disk, and iskillo must show it as "off" and not hide it.
- Every Harness adapter needs a native off mechanism for each Item type. Where a Harness lacks one, Turn off isn't offered there, and the UI says why.
