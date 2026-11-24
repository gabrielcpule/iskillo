# iskillo — Design

> Status: approved 2026-11-23 (brainstorming + prior-art research + 3 grilling rounds). Decision record for `/to-spec` (v0.1). Research: [`docs/research/2026-11-23-prior-art.md`](../../research/2026-11-23-prior-art.md).

## After approval — route (per `/ask-matt`, main flow; user-chosen)
Matt's engineering skills are user-invoked (`disable-model-invocation`): the user types each command, or asks me to follow its SKILL.md (as done for ask-matt). `/to-spec` → `/to-tickets` **replaces** `superpowers:writing-plans`; this design doc remains the decision record.

1. **Persist** (done): Save this design → `docs/superpowers/specs/2026-11-23-iskillo-design.md`, research → `docs/research/2026-11-23-prior-art.md`. Save memory "iskillo scope + Later list + Idea board" (+ `MEMORY.md` pointer). Commit (Co-Authored-By trailer).
2. **GitHub, private**: check `gh auth status`; create private repo `iskillo` under the user's account (`gh repo create --private --source . --push`); public at v0.1. (GitHub MCP is failing this session → use `gh` CLI.)
3. **`/setup-matt-pocock-skills`**: issue tracker = GitHub Issues; doc layout (`GLOSSARY.md` at root, `docs/adr/`); writes the `## Agent skills` section in CLAUDE.md/AGENTS.md.
4. **`domain-modeling`** (the docs half of grill-with-docs; no re-interview): write `GLOSSARY.md` from the Domain model section; ADRs for: adopt `~/.agents` library; Turn off = native switch only; Tauri 2 + Rust core; no lock-in; scanned = installed (+ MCP version pinning); personal-by-default project scope.
5. **Phase boundary** → if context is near the smart-zone limit, `/compact` here ("next: prototype detour then to-spec for v0.1").
6. **Prototype detour**: `/handoff` → fresh session: `/prototype` a throwaway clickable UI (Scope view with ~154 skills + bulk actions/filters, Safety Check screen, first-launch "Check my setup" report) on branch `prototype/ui`, using fixture data shaped like this machine → `/handoff` learnings back into this thread.
7. **`/to-spec`** scoped to **v0.1** (milestones M0–M6) → GitHub issue, `ready-for-agent`. Agree test seams with the user (expected: `iskillo-core` adapter trait over fixture home dirs + CLI as the highest seam).
8. **`/to-tickets`**: tracer-bullet tickets with blocking edges as native GitHub links.
9. **Build**: `/implement` per ticket (with `/clear` between) for the foundation (scaffold/CI, first adapter), then `/implement-spec` once the frontier widens; `/tdd` per slice, `/code-review` per ticket / integration branch; `/pr` for PR bodies; `/retro` after.
No product code before step 9.

## Context / intent
People using AI coding tools (Claude Code, Codex, OpenCode, …) extend them with skills, MCP servers and plugins, but each tool stores these in different files and formats (JSON, JSONC, TOML, symlinked folders), with different install flows. Users who aren't comfortable editing config files, or who find hunting through each tool's install/search flow tedious, have no single, friendly place to see what they have, add new things safely, and turn them on/off per tool or per project.

**iskillo** is a standalone desktop app that discovers installed harnesses and the user's projects and gives one GUI to search, install, update and enable/disable skills, MCP servers and plugins — per harness and per project — with safety checks, compatibility badges and "what changed" previews.

Differentiation (from prior-art research): existing GUIs (cc-switch, Skills Manager — Tauri) target power users syncing configs; nobody offers per-item compatibility badges, update diffs, unified search across skills+MCP+plugins, bundle grouping, or a pre-install safety check with plain-language explanations.

## Goals (v1 = releases v0.1–v0.3; see Release cuts under Grilling decisions)
- Detect Claude Code, Codex, OpenCode and the user's projects on Linux, macOS, Windows.
- Show inventory (skills, MCP servers, plugins, bundles) per harness × scope (global / project).
- Enable/disable items per harness × scope using each harness's native mechanism.
- Unified Search / Add across skills.sh, official MCP Registry, Claude + Codex plugin marketplaces, and pasted GitHub URLs.
- Pre-install (and pre-update) Safety Check, including an optional AI "Explain this" via the user's own harness.
- Per-harness compatibility badge per item: works / partial (why) / unsupported.
- Updates with "what changed": skill text diffs, MCP version + tool-list diff, plugin component summary.
- Bundles (headroom, RTK, graphify, …) recognized and shown as one card.
- Every write is backed up and undoable.

## Non-goals (v1) — "Later" list
Slash commands + subagents; MCP API keys in OS keychain; instruction files (CLAUDE.md/AGENTS.md); hooks management (incl. one-switch full bundle toggle); harnesses beyond the three; iskillo's own marketplace/registry; cloud sync/accounts.

## Anti-goals (failure even if it "works")
- Corrupting or reformatting a user's config (lost comments, reordered keys, broken JSON/TOML).
- Fighting other installers (`npx skills`, Orchestra, `claude plugin`) — clobbering their lock files or state.
- Creating duplicates (linking into folders a harness already reads).
- Making risky things one click away without disclosure (hooks, install scripts, new MCP tool powers).
- Jargon-heavy UI that only power users understand.
- Silent telemetry.

## Constraints
- Cross-platform incl. Windows (no admin rights; symlinks → junctions; copy as last resort).
- iskillo is never the sole owner of state: other tools and humans edit the same files; iskillo must reconcile, not assume.
- Config edits must be format-preserving.
- Harness formats change; adapters must be isolated and versionable. Several native keys are UNVERIFIED (see research) and must be verified against current docs during implementation.

## Approaches considered
| | Chosen? | Trade-off |
|---|---|---|
| **A. Tauri 2 — Rust core lib + React/TS UI** | ✅ **Picked** | ~10–15 MB; best format-preserving editing (`toml_edit`, JSONC CST); mature junction/keychain/watch crates; same stack as comparable apps. Cost: Rust learning curve, WebKitGTK quirks on Linux. |
| B. Electron, TS everywhere | ✗ | Can import `npx skills`/add-mcp directly, but heavy and weaker at TOML preservation. |
| C. Local web app via `npx` | ✗ | Requires a terminal + Node — the exact barrier iskillo removes. |

Storage approaches: **Adopt `~/.agents/skills` + its lock file as the library** (picked) vs own `~/.iskillo` store (competes with other installers; Codex wouldn't read it natively) vs per-harness copies only (drift, N updates).

## Decided design

### Domain model (glossary)
- **Harness** — an AI coding tool (Claude Code, Codex, OpenCode). Has an adapter.
- **Project** — a folder the user works in; discovered from harness state (`~/.claude.json` `projects`, Codex `[projects.*]` in `config.toml`, OpenCode history if available) plus folders the user adds.
- **Scope** — `Global` or `Project(path)` for a given harness. (Claude Code also has `local` = `.claude/settings.local.json`; per-project disables use it so they're not committed.)
- **Item** — `Skill` | `McpServer` | `Plugin`. Has identity, source, version/hash.
- **Bundle** — a group of Items + external parts (CLI binary, hooks, instruction-file lines) that belong to one tool. v1: detected and displayed; only Item parts are toggleable.
- **Source** — where an Item came from: skills.sh, MCP Registry, marketplace, GitHub URL, other installer (Orchestra, manual).
- **Library** — `~/.agents/skills` + `~/.agents/.skill-lock.json` (or `$XDG_STATE_HOME/skills/.skill-lock.json`).
- **Placement** — how a skill reaches a harness: `Native` (harness reads library dir directly — Codex, OpenCode), `Linked` (symlink/junction), `Pinned` (frozen copy), `External` (owned by another installer, e.g. `~/.orchestra`).
- **Compatibility** — per (Item, Harness): `Works` | `Partial(reasons)` | `Unsupported(reason)`.
- **SafetyReport** — inventory + findings + signals + scanner results + optional AI explanation.
- **Change** — a pending update with its diff and a new SafetyReport scoped to what's new.

### Storage & ownership
- Skills: library = `~/.agents/skills`. Read/write `.skill-lock.json` v3 exactly (preserve unknown fields; honor XDG path) and project `skills-lock.json` v2. Link into a harness only if it doesn't already read the library dir (never create duplicates; flag existing duplicates as a fixable issue). Windows: junctions; copy only cross-volume/WSL.
- Pin a copy: per harness × scope, replace link with a frozen copy; recorded in iskillo sidecar; updates skip pinned placements unless the user updates them explicitly.
- MCP servers + plugins: edit each harness's native config in place (format-preserving). For Claude Code plugins prefer the `claude plugin …` CLI when installed; otherwise write `enabledPlugins` keys.
- Other installers' stores (`~/.orchestra`, Claude plugin cache, Codex plugin cache) are read-only sources: visible, togglable per harness, not updated by iskillo.
- iskillo sidecar in the OS app-data dir (`dirs::data_dir()/iskillo/`): bundle definitions, pinned placements, MCP tool-schema pins, backups, settings, activity log.

### Install targeting (user decision)
- Install dialog shows a checkbox per harness (default: all harnesses where the item is `Works`/`Partial`) and a scope (Global or a Project).
- Because Codex/OpenCode read `~/.agents/skills` natively, installing to the library makes the skill visible to them; for any unticked native harness iskillo writes that harness's disable entry so it truly stays off. Linked harnesses (Claude Code) get a link only if ticked.
- Project-scope skills: go into the global library and are enabled per project via each harness's project-level mechanism (personal by default, see below). Installing into the project's own `.agents/skills` + `skills-lock.json` is offered only when the user picks "Share with team".
- Pin a copy (my call): for linked harnesses, replace link with frozen copy. For native readers, pin = disable the library entry in that harness + place the copy in that harness's own skills dir (never two same-named skills visible to one harness). If a harness has no separate dir, Pin is unavailable there and the UI says why.

### Project scope: personal vs shared (user decision)
- Default **Just me**. Claude Code → `.claude/settings.local.json`. Codex/OpenCode have no local-only file → iskillo warns "this file is shared with your team via git" and offers: **Share with team** (write project file) or **Just me** (write the user's global config keyed to that project path, where the harness supports it; otherwise explain it isn't possible).
- UI marks every project-level setting as "Just me" or "Shared via git".

### MCP servers needing secrets (user decision)
- v1 writes env-var references (`${GITHUB_TOKEN}`-style, using each harness's native env expansion syntax) — never the secret value. Server shows **Needs setup** with plain-language steps to set the variable. Health/compat states include "needs credentials". Keychain storage later builds on this.

### Builder-check calls (mine — check these)
- Update checks: on launch, toggle in Settings (default on); fetches only version metadata. App auto-update via Tauri updater + GitHub Releases. Privacy section amended accordingly.
- "What you scanned is what you get": when installing via a native installer (`claude plugin …`), iskillo hashes the installed copy and compares with the scanned one; mismatch → disable + rescan + show diff. Where iskillo installs itself, it installs from the exact scanned local copy pinned to its SHA.
- WSL: out of v1. Windows build detects WSL-hosted harnesses only to show a "WSL support coming" note.
- `iskillo-cli`: dev/test + power-user tool; not bundled in v1 installers; output may change.

### Enable/disable semantics (prefer native mechanism; verify keys during impl)
- **Rule (grilling Q12): "Turn off" always uses the harness's native switch; never removes links/files** (links/files change only on Install/Uninstall). Never touch other installers' links.
- Claude Code: skills → `skillOverrides: { "<name>": "off" }` in settings (VERIFIED on this machine — user already disables ~130 skills this way); MCP → `~/.claude.json` `mcpServers` / project `.mcp.json` (+ per-project disable keys in settings); plugins → `enabledPlugins` at user / project / local scope.
- Codex: skills → `[[skills.config]] enabled=false`; MCP → `[mcp_servers.*]` in `~/.codex/config.toml` / `.codex/config.toml`; plugins → `[plugins."x@mkt"] enabled` (UNVERIFIED).
- OpenCode: skills → permission `deny` in `opencode.json(c)`; MCP → `mcp` key; plugins → `plugin` array / plugins dir.

### Safety Check (runs before install and before update; selling point)
1. **Inventory**: everything the source would add — skills, MCP servers (transport, command), plugins, hooks, scripts, binaries.
2. **Rule-based scan**: `curl|sh`-style download-and-execute, obfuscation/base64 blobs, network exfil patterns, prompt-injection phrases in SKILL.md, embedded secrets, hooks running shell commands.
3. **Source signals**: repo age, stars, last commit, license, owner; MCP Registry namespace verification.
4. **External scanners**: skills.sh audit (Socket/Snyk/Gen), OSV malware lookup for MCP packages.
5. **AI "Explain this"** (optional button): runs the user's harness headless and read-only (`claude -p` with no tools/edits allowed, or `codex exec` read-only sandbox) over the fetched files in a temp dir; returns plain-language summary + concerns.
6. Flagged items default to **Install, disabled**. On update, the same check runs scoped to what changed.
Fetched content is untrusted: download to an isolated temp dir, never execute during scanning.

### Compatibility engine
Per-harness capability table (hooks, `context: fork`, `allowed-tools`, remote MCP/OAuth, plugin format) + item analysis (SKILL.md frontmatter, references to harness-specific tools, `scripts/` runtimes, MCP transport + `runtimeHint`, required runtimes present: node/npx, uv/uvx, docker). Output badge + reasons. Plugins decomposed: skills/MCP portable, hooks/commands native-only.

### Updates & "what changed"
- Detect: skills via `skillFolderHash` (GitHub tree SHA) / content sha256; plugins via version or SHA; MCP via package version.
- Show: skills → file diff (GitHub compare between SHAs, or local diff after fetch) + release notes; MCP → version + changelog + `tools/list` schema diff vs stored pin (flags new capabilities = rug-pull detection); plugins → component summary with hooks highlighted.
- Preview lists every harness × scope affected (linked placements) vs untouched (pinned).

### Bundles (v1)
Detection rules in the sidecar (built-in definitions for headroom, RTK, graphify, caveman + heuristics: same marketplace/repo, plugin with `bin/`+hooks, `@X.md` include in CLAUDE.md, matching binary on PATH). Card lists parts; Item parts toggle; hooks/binaries/instruction lines shown "managed outside iskillo".

### Safety of writes
Every write: snapshot the file to sidecar backups (keep last N), write atomically (temp + rename), re-read to validate parse, log to Activity with one-click Undo. File watcher refreshes UI on external changes; writes check for concurrent modification (mtime/hash) and re-merge or abort.

### Architecture
```
iskillo/
  Cargo.toml (workspace)
  crates/
    iskillo-core/      # domain model, adapters, config editing, library/linker,
                       # sources, compat, safety, updates, bundles, backups
    iskillo-cli/       # `iskillo list|enable|disable|search|check|install|update` — thin over core
  app/
    src-tauri/         # Tauri 2 shell; commands = thin wrappers over core
    ui/                # React + TypeScript + Vite
  docs/ (superpowers/specs, research)
```
Core key traits: `HarnessAdapter { detect, projects, inventory(scope), set_enabled(item, scope, bool), install(item, scope), remove(item, scope), capabilities }`; `Source { search(q), resolve(ref) -> Fetched }`; `Scanner { scan(Fetched) -> Findings }`.
Key crates (builder to confirm): `toml_edit`, a CST JSONC editor (e.g. `jsonc-parser` with CST), `serde_json` (preserve order), `notify`, `junction` (Windows), `reqwest`, `git2` or GitHub API, `dirs`, `similar` (diffs), `tokio`.

### UI (screens)
1. **Home** — detected harnesses + projects, health issues (duplicates, broken links, updates available).
2. **Scope view** — sidebar: harnesses (Global) and Projects; tabs Skills / MCP / Plugins / Bundles; rows with toggle, per-harness badges, update marker.
3. **Item detail** — description, source, version, harness × scope toggle matrix, compatibility reasons, placement (linked/pinned/native/external), pin/unpin.
4. **Search / Add** — one search box across all sources + "paste a GitHub URL"; results show type, source, badges.
5. **Safety Check** — sketch agreed in brainstorming (inventory, can-do, signals, scanners, instruction warnings; View files / Install disabled / Install & enable; Explain this).
6. **Updates** — list + "what changed" view.
7. **Activity** — change log with Undo. **Settings**.
Visual design via `frontend-design` / `design-superpowers:design` at implementation time.

### Privacy
No iskillo telemetry. Network calls for user-initiated search/install/update/scans, plus the launch-time update check (toggle in Settings); send `DO_NOT_TRACK` where supported (skills.sh). Never send user paths or identity.

## Development process (Matt Pocock skills along the way)
- `mattpocock-skills:grilling` — done (21 decisions below).
- `mattpocock-skills:domain-modeling` — lock the glossary above into `GLOSSARY.md` + ADRs before coding.
- `mattpocock-skills:prototype` — throwaway UI spike of Scope view + Safety Check.
- `mattpocock-skills:codebase-design` — module boundaries of `iskillo-core`.
- `mattpocock-skills:tdd` — core adapters & config editing (fixture home dirs, round-trip golden tests).
- `mattpocock-skills:code-review`, `mattpocock-skills:pr`, `mattpocock-skills:writing-for-agents` (repo CLAUDE.md/AGENTS.md).
- `/to-spec` → `/to-tickets` → `/implement` / `/implement-spec` replace superpowers `writing-plans` (user decision); `superpowers:verification-before-completion` still applies.

## Grilling decisions (2026-11-23, all accepted)
- **Q1 Distribution**: open source (MIT), GitHub Releases, signed + notarized on macOS and signed on Windows from first public release; Linux AppImage/.deb/.rpm.
- **Q2 Release cuts**: v0.1 = inventory + toggles + undo + library + Search/Add + Safety Check (inventory, rules, source signals, AI Explain). v0.2 = updates + "what changed" + MCP tool pins. v0.3 = compat badges + bundles + external scanners (skills.sh audit, OSV).
- **Q3 No lock-in**: uninstalling iskillo leaves everything working; all functional state lives in native configs + `~/.agents` lock; sidecar holds extras only.
- **Q4** "Turn off" = one harness × scope (native switch). "Uninstall" = remove from library + all harnesses, always after an impact preview.
- **Q5** claude.ai account connectors, org-managed settings, plugin-provided MCP servers → shown read-only with "managed by …" label.
- **Q6** AI Explain runs with no tools; can add concerns, can never hide/downgrade rule-based findings; fetched content treated as data.
- **Q7** "Check my setup": on-demand rule-based scan of existing inventory; flagged items surface on Home.
- **Q8** Plugin decomposition is info-only in v1 ("contains 2 skills usable in Codex"); no extraction.
- **Q9** Projects list: hide missing paths, group worktrees (e.g. `.claude/worktrees/*`) under main repo, sort by recent, pin + manual add.
- **Q10** After each change show per-harness "takes effect in new sessions / restart X" (verify behavior per harness).
- **Q11** iskillo doesn't install harnesses; shows "not installed" + official link (→ idea board).
- **Q12** Turn off = native switch only (see semantics above).
- **Q13** v0.1 never hard-blocks; high-severity findings force "Install, disabled" + explicit "I understand the risk" before enabling.
- **Q14** First launch: detect → read-only Check my setup → report (counts, needs-a-look, duplicates); no changes without user action; fixes offered one at a time with backups.
- **Q15** v0.1 has multi-select bulk on/off + filters (on/off, source, harness, needs-a-look).
- **Q16** Capability tables, bundle definitions, scanner rules = data files in repo (community-editable), shipped with releases; remote rule updates later.
- **Q17** AI Explain harness: first detected (Claude Code → Codex → OpenCode), changeable in Settings, quota notice before running.
- **Q18** Name: **iskillo**.
- **Q19** Updates notify-only, never auto-applied by iskillo; harness-managed auto-updates labeled ("auto-updates via Claude Code").
- **Q20** MCP servers installed by iskillo are pinned to the exact scanned version (`pkg@1.4.2`); others left as-is.
- **Q21** v0.1 English-only, strings externalized for i18n, fully keyboard-navigable, WCAG AA contrast.

## UI decisions from the prototype (2026-11-24)
Prototype: branch `prototype/ui` (`app/ui-prototype/`, run `npm run proto`), primary source for v0.1 UI; never merged. Alternative variants were explored on `prototype/ui` (`?screen=…&variant=A|B|C`) and `prototype/ui-install-detail` (48f745e).

**Chosen variants (user):**
- **My setup / Scope view** = A, switchboard list: Where column (Everywhere + Projects, worktrees grouped), Items grouped by Source, one switch column per AI tool. Plus a **group switch per AI tool** (on / off / mixed; asks first with a count when >5 Items or mixed; undoable).
- **Safety Check** = A, verdict first, with B's file explorer behind "View all files".
- **First launch** = B, one-Finding-at-a-time modal walkthrough, plus A's **per-AI-tool table** (AI tool × Skills / MCP Servers / Plugins on-off counts). The table appears in the summary step and stays at the top of Home.
- **Install dialog** = A, single sheet with a live "What will happen" summary. B's review table (AI tool / change / file / Just me or Shared via git) is the "Show files" view.
- **Item detail** = A, AI tool × Scope switch matrix (inherited vs override, arrow-key navigation).
- Keep the prototype's visual style.

**Design review (design-superpowers:design + taste + impeccable), all P0–P2 approved for the prototype; they're v0.1 requirements:**
- **Installing never runs code (ADR 0007)**, stated in the Safety Check verdict and the Install dialog.
- Activity has a real per-entry Undo ("Undone at …"). Every "undo in Activity" promise must be true.
- With high-risk Findings the primary action is **Don't install**, "Install, keep it off" is secondary, and there's a single risk gate in the Install dialog (no hard block, Q13).
- One severity scale everywhere: **High risk / Check this / Minor / Info** (one colour + one icon each). "Expected" is a separate, non-severity label. Severities on a page must agree; capability ratings derive from Findings.
- Item detail headers show Compatibility only. Placement goes into plain-language notes, and Pin sits under "Advanced".
- Works at 1024px wide: the Where column collapses to a scope picker, tables scroll in their own container, nothing scrolls the page sideways.
- Real modal focus trapping (Q21). Install dialog order: Where → Which AI tools (with sharing choice).
- Outcome-first "What will happen", with mechanics behind "Show steps". Copy uses lower-case common nouns (glossary capitals stay in code and docs). Paths are secondary text. UI text is ≥12px. No purple "AI" styling or side-stripe accents.

**Behavior settled while prototyping (my calls unless noted; check these):**
- A Project-scope install of a Library Skill writes "off" Global in every Native AI tool plus "on" for that Project. The UI shows this as an outcome ("Only <project> gets it").
- OpenCode has no Just me: at Project scope it defaults to unticked, with an inline explanation. OpenCode Project toggles in My setup save as Shared via git, with a notice.
- Items owned by other installers (Orchestra): Turn on/off is allowed. Uninstall is disabled with "Uninstall it with Orchestra". Account connectors are read-only.
- Orchestra Skills show "Doesn't work" in Codex (Codex can't see Orchestra's folder).
- Worktrees appear as read-only rows that follow their repo, until worktree inheritance is verified per AI tool.
- Check my setup adds a **cross-AI-tool mismatch** Finding ("43 Skills off in Claude Code but on in Codex and OpenCode", which happens because they read the Library natively). My setup filters gain **"Changed in this Project"**.

**Settled after the prototype (user, 2026-11-24):**
- **Fix duplicates (OpenCode)**: one fix, with backup and Undo. First Link every Skill that OpenCode only sees through `~/.claude/skills` (Orchestra and folder Skills) into OpenCode's own skills folder, then turn off OpenCode's reading of `~/.claude/skills`. Result: each Skill is seen exactly once. Verify the exact OpenCode setting during the build. If it doesn't exist, fall back to a warning-only Finding.
- **Make available in Codex** (v0.1): for Skills owned by another installer (e.g. Orchestra) that Codex can't see, offer this action per Skill and per group on the "Doesn't work in Codex" cell. It Links the Skill from the owner's folder into a location Codex reads, without moving or copying it, so the owner keeps updating it. Build-time checks: prefer a Codex-only location over the shared Library folder, so `npx skills` doesn't see untracked entries (ADR 0001). Record these Links in the iskillo sidecar so Uninstall-by-owner leaves no dangling Link.

## Idea board (beyond the Later list)
- **Guided harness setup**: step-by-step walkthrough for installing each harness (correct official links per OS), ending with what's needed for iskillo to start managing its skills/MCP/plugins.
- Remote-updatable scanner rules / bundle definitions.
- Moving plugin parts (skills/MCP) across harnesses.
- WSL-hosted harness support.

## Milestones (detail comes from /to-spec + /to-tickets)
**v0.1**: M0 scaffold (workspace, Tauri+Vite+React, CI on 3 OSes, signing pipeline) · M1 read-only core: detect harnesses/projects/inventory + `iskillo list` · M2 native toggles + bulk + backups + undo · M3 library interop (`~/.agents` lock), linking/junctions, pin, duplicate detection, Uninstall with impact preview · M4 GUI: Home/first-run report, Scope view, Item detail, Activity · M5 Search/Add (skills.sh, MCP Registry, Claude+Codex marketplaces, GitHub URL) with install targeting · M6 Safety Check (inventory, rules, source signals, AI Explain) + Check my setup · release packaging.
**v0.2**: M7 updates + "what changed" + MCP tool-schema pins. **v0.3**: M8 compatibility badges + bundles + external scanners.

## Left to the builder
Exact crate choices; UI component library; internal module layout within core; backup retention N; rule set details for the scanner; how projects are discovered for OpenCode; verifying all UNVERIFIED native keys against current harness docs.

## Verification
- Core: unit + golden tests per adapter using temp fixture home dirs mirroring real layouts (incl. this machine's mixed symlink setup); round-trip tests that comments/formatting survive edits in `config.toml`, `opencode.jsonc`, `settings.json`.
- CLI e2e: `iskillo list/enable/disable/undo` against fixtures; then against a real sandboxed `$HOME` copy; confirm harness picks up change (`claude` `/skills`, `codex`, `opencode`).
- Interop: install via `npx skills`, see it in iskillo; install via iskillo, see it in `npx skills list`.
- Windows CI: junction creation without admin.
- GUI: `/run` / Playwright smoke of main flows; manual check of Safety Check on a known-risky fixture repo.

## Prior-art research summary
(Full doc: `docs/research/2026-11-23-prior-art.md`.) Skills converged on canonical `~/.agents/skills` + links; MCP/plugins edited natively with backups; nobody does per-item compat, update diffs, unified search, bundles, or non-expert UX. Reusable references: vercel `skills` agent model `{projectPath, globalPath, readsCanonical}` and lock formats; add-mcp per-agent MCP paths; MCP Registry `server.json`; `.mcpb` `compatibility` + `user_config.sensitive`. Native path map per harness in research doc (several keys UNVERIFIED).
