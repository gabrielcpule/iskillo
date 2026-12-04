# What headroom, RTK, graphify and caveman install (for #27 Bundles)

Researched 2026-12-03 by reading each repo through `gh api` at the commit SHA given below. Nothing from these repos was run. Line numbers come from greps; "~" means approximate. Links have the form `https://github.com/<repo>/blob/<sha>/<path>#L<n>`.

**Re-check before relying on any detail.** These tools change quickly, and a few points are marked uncertain. The #27 data files should cite the source lines they depend on.

## 1. RTK (`rtk-ai/rtk`, branch develop @ `c089965bb45fab320403b5f560969d92b22b4f65`)

It shortens the output of terminal commands the AI tool runs.

**Binary**
- `rtk` (`Cargo.toml` L24, v0.49.0).
- Installed with brew, winget, `install.sh` or `cargo install`. An Apache-only edition, `rtk-oss`, installs the same binary.
- Optional daemon `rtk-proxy`, which listens on `127.0.0.1:8080` (`src/llm_proxy.rs` L30).

**Claude Code** (`rtk init -g`; no plugin, no Skill, no MCP)
- Hook in `~/.claude/settings.json` (honours `CLAUDE_CONFIG_DIR`): `PreToolUse`, matcher `Bash`, command `rtk hook claude` (`src/hooks/constants.rs` L8/L14/L16; `src/hooks/init/claude.rs` L233-390, L696-704).
- With the engine pipeline it can add a `PostToolUse` entry too (claude.rs L269-270).
- File `~/.claude/RTK.md`, whose heading is `# Command output` (`hooks/rtk-awareness.md` L1).
- Line `@RTK.md` in `~/.claude/CLAUDE.md` (claude.rs L106-110; `src/hooks/init/mod.rs` L114).
- Legacy inline block `<!-- rtk-instructions v2 -->` … `<!-- /rtk-instructions -->` (mod.rs L116-118). `rtk init` without `-g` writes it into the project's CLAUDE.md.
- Legacy hook script `~/.claude/hooks/rtk-rewrite.sh`, which new installs migrate away.
- Optional proxy on-ramp: `env.ANTHROPIC_BASE_URL = "http://127.0.0.1:8080"` (claude.rs L166-182).

**Codex** (`rtk init -g --codex`)
- File `~/.codex/RTK.md` (or under `$CODEX_HOME`). First line: `<!-- rtk-owned: written by \`rtk init --codex\` … -->` (`src/hooks/init/codex.rs` L17-21).
- An `@<absolute path>/RTK.md` line in `~/.codex/AGENTS.md`; in project mode the line is a bare `@RTK.md` (codex.rs L632-640, L726-727).
- Hook in `~/.codex/hooks.json`: `PreToolUse`, matcher `Bash`, command `rtk hook codex` (codex.rs L922-935).
- No MCP entry.

**OpenCode** (`rtk init -g --opencode`)
- Plugin file `~/.config/opencode/plugins/rtk.ts`, exporting `id: "rtk"` (`src/hooks/init/opencode.rs` L6, L83-84; `hooks/opencode/rtk.ts` L292).
- It doesn't edit `opencode.json`.

## 2. Headroom (`headroomlabs-ai/headroom`, branch main @ `fd5e1f5c83481216073d89bcfcda3e2d152fa6dc`)

It runs a local proxy that compresses what the AI tool sends to the model.

**Binary**
- The PyPI package `headroom-ai` provides two commands: `headroom` and `headroom-cache-ttl` (`pyproject.toml` L6, L425-427).
- The npm `headroom-ai` package is an SDK only.
- Default proxy port: 8787.

**Claude Code plugins** (`.claude-plugin/marketplace.json`, `name: "headroom-marketplace"`)
- `headroom@headroom-marketplace` (`./plugins/headroom-agent-hooks`):
  - has a `bin/` folder containing `bin/headroom-hook.sh`;
  - `hooks/hooks.json` registers `SessionStart` (matcher `startup|resume`) and `PreToolUse` (matcher `Bash|PowerShell`).
- `headroom-skill@headroom-marketplace`: Skill `skills/headroom/SKILL.md`, frontmatter `name: headroom`.
- `headroom-snip@headroom-marketplace`: its `hooks/hooks.json` is `{ "modules": ["./register.tsx"] }`, i.e. a mod, not a standard hook.
- `headroom init` installs the first one through `claude plugin marketplace add` + `claude plugin install headroom@headroom-marketplace` (`headroom/cli/init.py` L833-845, L1007-1011).

**`headroom init [-g] claude`**
- With `-g` it writes `~/.claude/settings.json`; otherwise `./.claude/settings.local.json` (init.py L179-182).
- It sets `env.ANTHROPIC_BASE_URL` (+ `ENABLE_TOOL_SEARCH`) (init.py L218-234).
- Hooks: `SessionStart` (matcher `startup|resume`) and `PreToolUse` (matcher `Bash`), both running `<exe> init hook ensure --profile <p> --marker headroom-init-claude` (init.py L236-275).
- MCP server **`headroom`** (`<exe> mcp serve`), added to the top-level `mcpServers` in `~/.claude.json` through `claude mcp add -s user` (`mcp_registry/install.py` L44-49; `mcp_registry/claude.py` L272-275).
- Opt-in: a second MCP server, `serena`.

**`headroom wrap claude`**
- Writes `./.claude/settings.local.json`: `ANTHROPIC_BASE_URL` plus a `SessionStart` hook running `headroom wrap selfheal --marker headroom-wrap-selfheal`.
- Adds the marker file `.claude/.headroom_wrap_marker.json` (`headroom/cli/wrap.py` L1409, L1575, L2030-2088).

**CLAUDE.md**
- Nothing by default.
- `headroom learn` writes a `<!-- headroom:learn:start -->` … `<!-- headroom:learn:end -->` block, by default into `CLAUDE.local.md`/`MEMORY.md` (`headroom/learn/writer.py` L30-31, L501-512).

**Codex** (`headroom init [-g] codex`)
- `config.toml` gets marker blocks:
  - `# --- Headroom init provider ---` … `# --- end Headroom init provider ---`, containing `model_provider = "headroom"` and `[model_providers.headroom]`;
  - `# --- Headroom init features ---` … `# --- end Headroom init features ---`, containing `hooks = true`;
  - `# --- Headroom MCP server ---` … `# --- end Headroom MCP server ---`, containing `[mcp_servers.headroom]` (init.py L84-87, L402-514; `mcp_registry/codex.py` L40-53).
- `~/.codex/hooks.json` gets `SessionStart` and `PreToolUse` hooks with `--marker headroom-init-codex` (init.py L633-680).

**OpenCode** (no `init` target; through `wrap opencode` / `headroom install`)
- `~/.config/opencode/opencode.json` gets `provider.headroom`, between `// --- Headroom proxy provider ---` markers, and `mcp.headroom`, between `// --- Headroom MCP server ---` markers (`providers/opencode/config.py` L19-22; `mcp_registry/opencode.py` L3-4).
- The plugin `headroom-opencode` is passed only through the `OPENCODE_CONFIG_CONTENT` env var at wrap time, never written to disk.
- It leaves a backup, `opencode.json.headroom-backup`.

## 3. Graphify (`Graphify-Labs/graphify`, branch v8 @ `32836e2b92d7e5e65f709f6d920e4c13af5e59f6`)

It builds a knowledge graph of a project, so the AI can find things without reading every file.

**Binary**
- The PyPI package is **`graphifyy`** (two y's). It provides two commands: `graphify` and `graphify-mcp` (`pyproject.toml` L6, L147-149).

**Claude Code plugin** (`.claude-plugin/marketplace.json` `name: "graphify"`; plugin id **`graphify@graphify`**)
- `plugin.json` declares:
  - `skills: "./skills/"`, which holds `skills/graphify/SKILL.md`;
  - `hooks: "./hooks/hooks.json"`;
  - an inline MCP server **`graphify`**, run as `uvx --from graphifyy[sql,mcp]==0.9.126 graphify-mcp`.
- There is no `bin/` folder.
- Hooks: `PreToolUse` `Bash|Grep` → `… graphify hook-guard search`; `PreToolUse` `Read|Glob` → `… hook-guard read`; `SessionStart` `compact` → `… hook-guard compact`.
- The README documents only the CLI route.

**Global `graphify install`** (platform claude)
- Copies `~/.claude/skills/graphify/SKILL.md`, plus `references/` and a `.graphify_version` stamp.
- Adds an H1 section `# graphify` to `~/.claude/CLAUDE.md` (`graphify/install.py` L150-160, L689-697, L1116-1166).
- Writes no global hooks and no MCP entry.

**Per-project `graphify claude install`**
- Adds a `## graphify` section to `./CLAUDE.md`, or to `AGENTS.md` if Claude Code reads that instead.
- Adds hooks to `./.claude/settings.json`: `hook-guard search` / `read` / `compact`, each with `timeout: 10` (install.py L570-622, L2392-2454).

**Codex**
- `graphify install --platform codex` copies `~/.codex/skills/graphify/SKILL.md`.
- `graphify codex install` adds a `## graphify` section to `./AGENTS.md` and a hook to `./.codex/hooks.json`: `PreToolUse`, matcher `Bash`, command `<exe> hook-check` (install.py L757-761, L2053-2140).
- `--platform agents` writes `~/.agents/skills/graphify/SKILL.md`.

**OpenCode**
- The global install adds `~/.config/opencode/skills/graphify/SKILL.md` and the plugin file `~/.config/opencode/plugins/graphify.js`, whose first line is `// graphify OpenCode plugin`. It doesn't add an `opencode.json` entry.
- The per-project install adds an `./AGENTS.md` `## graphify` section and `./.opencode/plugins/graphify.js` (install.py L763-767, L1925-2006).

## 4. Caveman (`JuliusBrussee/caveman`, branch main @ `41d4d9afb04a62a4ced3285326998b44895493b1`)

It makes the assistant answer tersely. The full CLI also compresses what the assistant reads and routes its traffic through a local proxy.

**Binaries**
- `npx @caveman-ai/cli` provides `caveman` and `cave` (`packages/cli/package.json` L19-21).
- The CLI downloads companions into `~/.caveman/bin` (or `$CAVEMAN_HOME`): `caveman-proxy`, `caveman-mcp`, `caveman-engine`, `caveman-browse`, `cavemem`. These names are inferred from the `cmd/` folders.
- There is also a legacy installer, `caveman-install` (`installer/install.js`).

**Claude Code plugin** (`.claude-plugin/marketplace.json` `name: "caveman"`; plugin id **`caveman@caveman`**)
- Inline hooks in `plugin.json`, each running `node "$CLAUDE_PLUGIN_ROOT/src/hooks/<x>.js"`:
  - `SessionStart`: `caveman-activate`
  - `SubagentStart`: `caveman-activate --subagent`
  - `UserPromptSubmit`: `caveman-mode-tracker`
  - `SessionEnd`: `caveman-stats --record`
- No `bin/`, no `.mcp.json`.
- The plugin root is the repo root, so `skills/`, `agents/` and `commands/` are probably part of the plugin. That is inferred from Claude Code's default discovery.

**Fallback** (when the plugin install fails, or with `--with-hooks`)
- Copies `caveman-*.js` and the statusline scripts into `~/.claude/hooks/`.
- Wires the same four events into `~/.claude/settings.json`.
- Sets `statusLine` only if none exists (install.js L60-70, L1832-2016).
- Optional `--with-mcp-shrink` adds `mcpServers["caveman-shrink"]` to `~/.claude.json`.

**CLI native mode**
- `~/.claude/settings.json`:
  - `env.ANTHROPIC_BASE_URL = <gw>/w/claude`;
  - lifecycle hooks running `caveman native-hook claude`, plus `caveman shrink-hook`.
- `~/.claude.json`: `mcpServers.caveman`.
- `--agent-native` adds MCP `caveman-cloud` and Skills `caveman-setup` / `-discover` / `-evidence-review` / `-optimize` / `-manage`.
- Managed block markers start with `<!-- caveman:` (`packages/cli/src/index.ts` L3610-3642, L8209-8470, L9273-9389, L19212-19245). Which file gets them by default is unverified.

**Codex**
- Legacy installer:
  - runs `npx skills add JuliusBrussee/caveman#<ref> --skill '*' -a codex -g` (the target folder is defined outside this repo: uncertain);
  - copies a payload to `~/.codex/caveman/`;
  - adds a `SessionStart` hook to `~/.codex/hooks.json` running `node ~/.codex/caveman/hooks/codex-sessionstart.js`.
- CLI native mode:
  - `config.toml` gets marker blocks `# >>> caveman:native-root` … `# <<< caveman:native-root` (`model_provider = "caveman"`) and `# >>> caveman:native-tables` … `# <<< caveman:native-tables` (`[model_providers.caveman]`, `[mcp_servers.caveman]`);
  - `hooks.json` gets `caveman native-hook codex` hooks.
- `.codex-plugin/plugin.json` has `name: "caveman"`.

**OpenCode**
- Legacy installer, into `~/.config/opencode`:
  - `plugins/caveman/`;
  - `commands/*.md`;
  - `agents/cavecrew-*.md`;
  - several `skills/` folders;
  - a `"plugin": ["./plugins/caveman"]` entry in `opencode.json(c)`, plus an optional `mcp["caveman-shrink"]`;
  - an `AGENTS.md` block between `<!-- caveman-begin -->` and `<!-- caveman-end -->`.
- CLI native mode:
  - in `opencode.json`, `mcp.caveman` plus provider `baseURL`s pointed at the caveman gateway;
  - `plugins/caveman-native.js`, which contains `caveman:native-opencode`, and `plugins/caveman-shrink.js` (index.ts L10143-10236, L19415).

## Uncertain or not found

- RTK and graphify register no MCP server in `~/.claude.json`; graphify's MCP exists only inside its plugin. Neither writes a Codex `config.toml` MCP entry.
- Headroom writes nothing to CLAUDE.md/AGENTS.md by default.
- Caveman: where `npx skills add` places files, and whether the CLI writes its `<!-- caveman:… -->` blocks into CLAUDE.md by default, are both unverified.
