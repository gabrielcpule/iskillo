# Install: Skills, Plugins and MCP Servers

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first; folder writes and the Undo order are in [writes.md](writes.md). Core paths are under `crates/iskillo-core/`.

## Skills

Install (`install.rs`): `Iskillo::plan_install(&CheckedCopy, &InstallChoices)` returns an `InstallPlan` (targets, outcome, steps and writes) and `Iskillo::install(&copy, &plan)` plans again and applies only if that's the same change. An install that would change the state of any Skill it doesn't install is refused (`WouldChangeOthers`): every state is worked out again with the planned files in place (`inventory::Paths::planned`). A plan's folders and links (`FolderWrite`: the Library copy, checked by git tree hash, and Claude Code's link or junction) go through the same pipeline as its files (`folders.rs`), and the Activity entry's Undo removes them while they're unchanged. Lock writes go through `library::LockWrite`. A Safety Check's `CheckedCopy` carries its `SafetyReport`.

Install leaves an AI tool with a pinned copy from that Library folder unpicked and off (`TargetNote::PinnedThere`), so a Skill coming back never loads twice (see [pins.md](pins.md)).

## Plugins and MCP Servers

Install Plugins and MCP Servers (`install_plugin.rs`, `install_mcp.rs`, #31): the same `plan_install` / `install`, picked by `InstallChoices.plugin` / `mcp_server` / `skill` or by what the check found (a Plugin manifest first, then Skills, then a root `server.json`, then an OpenCode Plugin folder); `InstallPlan.kind` says which, steps are `Change::AddItem` (Undo `RemoveItem`), and each is checked against the copy's git tree hash. No Harness is ever run, and nothing in what's installed runs.

### Plugins

Plugins: iskillo copies exactly the checked folder (`FolderWrite::AddFolder`, missing parents as `MakeFolder`) where each Harness loads it: Claude Code from iskillo's own local marketplace `~/.claude/iskillo-marketplace` (`.claude-plugin/marketplace.json` lists `./<name>`; registered as `extraKnownMarketplaces.iskillo` with a `directory` source in `~/.claude/settings.json`, switched with `enabledPlugins."<name>@iskillo"`; it loads in place, so no native install runs and nothing is added to it; `plugins::claude_code::records` lists these, as Claude Code records none), Codex from its cache `~/.codex/plugins/cache/iskillo/<name>/<version|local>` with `[plugins."<name>@iskillo"] enabled`, OpenCode from `~/.config/opencode/plugins/<name>` only for a folder whose entry file and exported id are certain (`plugins::opencode::folder_entry` + `declared_id`; kept off with `-<id>`; Everywhere only). In a Project, Claude Code turns it on in the Project's Just-me file (never Shared via git: teammates wouldn't have iskillo's marketplace), Codex in `.codex/config.toml` (Shared via git); kept off there, nothing is written. Sources (Claude Code docs, openai/codex `aa7be69`, anomalyco/opencode `a29add5`) are in the module docs.

### MCP Servers

MCP Servers: from the checked `server.json` only (one `npm` package as `npx -y <id>@<version>`, a `pypi` one as `uvx <id>==<version>`, or one https remote); the version must be one exact version (npm: full `MAJOR.MINOR.PATCH`, as npm reads `10` or `1.2` as ranges; `McpNotPinned` otherwise), and the package must be the checked repository's own (its root `package.json` or `pyproject.toml` `[project]` names it at that version; `McpUnsupported::NotTheCheckedPackage` otherwise; the registry's copy and its dependencies are not checked, and the dialog says so); other registries, arguments and templates are `McpNotSupported`. A server by that name the Harness already has at that scope, anywhere the inventory finds it (the user's, a Project's, a Plugin's, the organization's, OpenCode's older `mcp.<name>`), refuses the install as `AlreadyInHarness`; Codex can't take a package variable filled from another variable (`CantLoad`). A secret (even one the file gives) or required value is written as a reference in each Harness's syntax (Claude Code `${VAR}`, Codex `env_vars` / `bearer_token_env_var` / `env_http_headers`, OpenCode `{env:VAR}`), never a value; `InstallPlan.needs_setup` and the inventory's `McpEntry.needs_setup` (variable names only, for any server, `mcp::tidy_variables`) drive "Needs setup". Claude Code has no off switch for a server everywhere, so it isn't picked when kept off (`NoOffSwitch` if asked); in a Project it's a local server (Just me, `disabledMcpServers` when off), Codex and OpenCode the Project's shared files.

## Undo

`~/.codex` here is `$CODEX_HOME` when that's set, and `~/.config/opencode` is `$XDG_CONFIG_HOME/opencode` (#84, #46): see [core-inventory.md](core-inventory.md). With `$CODEX_HOME` outside the home, the folders a Codex Plugin install makes start there (`Homes::root_of`), so its Undo takes them away again.

An install's Undo removes the folders it made only after the files it put there are put back; the full order (`writes::in_order`, `folders::remove_if_empty`, `writes/install_stopped.rs`) is in [writes.md](writes.md#the-undo-order). Install of a Plugin or MCP Server never looks at Pins (`tests/batch5_where_tickets_meet.rs`).
