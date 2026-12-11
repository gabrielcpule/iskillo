# Inventory, Projects, switches, MCP Servers, Plugins and the Item page

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first; [writes.md](writes.md) has them in full. Core paths are under `crates/iskillo-core/`.

## Where Codex and OpenCode keep their folders (#84, #46)

Codex keeps everything it keeps in `~/.codex` in `$CODEX_HOME` when that's set, and OpenCode its `~/.config/opencode` in `$XDG_CONFIG_HOME/opencode`; iskillo reads and writes there instead, in every feature (detection, the inventory, switches, MCP Servers, Plugins, Search's marketplace copies, Install, Uninstall, Make available, Pin, Check my setup, Bundles, Item Updates, the Projects list and what the app watches), through `detect::Homes` (see [writes.md](writes.md)); a moved folder is shown by its own path (`~/elsewhere/config.toml`, or absolute outside the home). `Environment::for_this_machine` reads each variable once, the way the tool does (both verified in `environment.rs`): Codex (openai/codex 114057a, `find_codex_home`) treats an empty value, or one that isn't UTF-8 (`std::env::var(..).ok()`), as unset and requires a set one to be an existing folder, which it canonicalizes, and refuses to start otherwise, never falling back to `~/.codex`, so iskillo keeps the value, finds nothing of Codex's there and refuses to write there or where its link led (it never makes the folder); once that folder is there (made while the app runs), `Iskillo::homes` uses its real path, as Codex would on its next start; OpenCode (sst/opencode cc6477a, `global-roots.ts`, `cli-rs/crates/local/src/paths.rs`) treats an empty value as unset and uses any other as it is (`paths.rs` reads it with `var_os`, so one that isn't UTF-8 too), on every OS, existing or not. A relative value is made absolute against iskillo's working folder. Not followed yet: `OPENCODE_CONFIG_DIR` (replaces OpenCode's config folder), `OPENCODE_CONFIG` (an extra settings file) and Claude Code's `CLAUDE_CONFIG_DIR`. `tests/codex_home_and_xdg_config.rs` moves both folders in the machine fixture and checks every read gives what the default folders give, and that writes and Undo land there and never in `~/.codex` or `~/.config/opencode`.

## Claude Code's `~/.claude.json`

Every reader of Claude Code's `~/.claude.json` goes through `claude_state::read`, which hands back only the keys iskillo reads (`mcpServers`, `claudeAiMcpEverConnected`, `projects.<folder>.{mcpServers, disabledMcpServers, lastStartTime}`), so its digest (`Iskillo::watched_digest`) changes exactly when what iskillo shows could; `tests/claude_state.rs` fails when another module names the file.

## Projects and scope

`Scope` is `Global` or `Project(folder)`; `Iskillo::projects()` finds Projects (`projects.rs`), and at Project scope each inventory entry carries a `ProjectSetting` (inherited or the Project's own, Just me / Shared via git, and how a switch saves there). What each Harness can do per Project is verified and written down in `inventory/project.rs` (a Codex Project switch only for a Skill Codex sees nowhere but the Project's own `.agents/skills` and whose real files are in the Project, refused as `AlsoInProject` when another known Project links to the same folder; Claude Code's older Just-me file beside a subfolder Project is a layer every Skill switch and "Use Everywhere" clears).

## Switches

Every switch (Skills, MCP Servers, Plugins) refuses a plan that edits nothing (`Plan::changes_nothing`, `TurnError::NothingToChange` and its MCP/Plugin twins: a bulk change skips those Items), and a Project switch planned without a chosen sharing that would write a Shared-via-git file is refused as `SharedNotChosen` (ADR 0006): the UI asks once per file (`dialogs/ShareDialog.tsx`), the CLI needs `--shared`. "Use Everywhere" that would edit a Shared-via-git file is refused the same way (`plan_use_everywhere_shared` once chosen; the `use_everywhere` command takes `sharing`); Undo never asks. A Claude Code Just-me write that lands in the repository root's file (a subfolder Project, a worktree) carries `PlanNote::AppliesToRepository` and says "applies to all of <repo>" in its summary. An edit refused because OpenCode fills the value in from `{env:…}` is `ValueFromEnv`, not "couldn't read". Every Just-me write first checks git won't commit the file: see [writes.md](writes.md). Bulk plans each Skill through the same switch planner (`plan_turn_with`) over a planning view, so anything the Skill switch's planner (`plan_turn_with` and what it calls) reads must go through `read_planned`/`open_edited`, not `read_optional`/`Edited::open`: see [bulk.md](bulk.md). The MCP and Plugin switches' planners may use `read_optional`, as Bulk plans only Skills; if Bulk ever plans MCP Servers or Plugins, their planners must move to `read_planned`/`open_edited` too.

## The Item page

`Iskillo::item_detail` (`detail.rs`) gives one Item's page: a cell per Harness × Scope (Everywhere, each Project, worktrees following it), the basic v0.1 Compatibility check, how it reaches each Harness, and who else manages it.

An Item can have no Harness entries: a Library Skill every Harness's pinned copy replaced, or one only Claude Code reached before Pin replaced its link (`pins::mark` adds it through `inventory::unseen_library_skill`, #82), so it stays listed with why each Harness doesn't see it ([pins.md](pins.md)). A pinned copy's entry says `library_gone` once that Library Skill is uninstalled (only Remove the copy is left), which a Project's view and `iskillo list --project` use to say so (#82).

## MCP Servers

MCP Servers are `Inventory::mcp_servers` (`mcp/`, one adapter per Harness, verified shapes and off switches in `mcp/mod.rs`), switched with `plan_mcp_turn`; `Environment::claude_code_system` is Claude Code's system folder for the organization's servers (inside the fake home in stand-ins). Installing one is in [install.md](install.md).

## Plugins

Plugins are a separate list, `Iskillo::plugins(scope)` and `plan_turn_plugin(_as)` (`plugins/`): Claude Code `enabledPlugins`, Codex `[plugins."<id>"] enabled`, OpenCode `-<id>` in `plugins` (only where the id its code exports is certain; turning on never adds anything), each verified (with sources) in its adapter's module docs; a Plugin's Skills and MCP Servers show in their own lists as managed elsewhere, with the state the Plugins list gives. Installing one is in [install.md](install.md).

## First launch

`first_launch` / `close_walkthrough` keep the first-launch flag in the data folder.
