# Bundles

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first. Core paths are under `crates/iskillo-core/`.

Bundles (`bundles/`, #27): `Iskillo::bundles(scope)` returns one `Bundle` per tool, from the built-in definitions in `crates/iskillo-core/rules/bundles/` (one TOML file per tool, each citing the tool's repository at a commit; format in `bundles/definitions.rs`) and from heuristics over what no definition claimed (a Plugin with hooks and a `bin/` program; an `@NAME.md` include matching a program, never an AI tool's own instruction file or program such as `@CLAUDE.md` or `claude`).

Skill, MCP server and Plugin parts are the inventory's own entries and switch with `plan_turn` / `plan_mcp_turn` / `plan_turn_plugin` (the app reuses `set_skill_state` / `set_mcp_state` / `set_plugin_state`): Bundles never write. Hooks (Claude Code settings, Codex `hooks.json`, in `$CODEX_HOME` when that's set, like its `AGENTS.md`; #84), instruction lines (`CLAUDE.md`, `AGENTS.md`, a Project's through its `Fence`) and programs are shown as managed outside iskillo; a hook command or instruction text never leaves the core, and a hook's event only when it's one Claude Code or Codex documents (`outside::hook_event`). A program is only looked for (`Environment::program_folders`, the `PATH`, plus `~/.local/bin` and `~/.cargo/bin`; empty in stand-ins), never read or run, and never makes a Bundle alone.

The UI is `components/BundlesView.tsx`; its tests answer from `app/ui/tests/fixtures/bundles-everywhere.json` (regenerate with `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_bundles_fixtures`), built from `iskillo_testkit::bundles::with_bundles()`.
