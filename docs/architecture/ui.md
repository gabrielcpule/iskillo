# The UI (`app/ui`)

Moved from `AGENTS.md` (#114). The UI's rules (strings in `src/copy/en.ts`, Tauri calls only through `src/bridge/core.ts`, tokens, text ≥12px) stay in [AGENTS.md](../../AGENTS.md); this page has the parts particular to one screen, and the fixtures the UI tests answer from. Paths are under `app/ui/` unless they say otherwise; the shell is in [app.md](app.md).

## Layout

`app/ui`: React + TypeScript + Vite. Pages in `src/pages/`, one per rail entry; dialogs in `src/dialogs/`, all built on `components/Modal`; every UI string in `src/copy/en.ts`; Tauri calls only through `src/bridge/core.ts`. Tokens from the prototype in `src/styles/tokens.css`: light theme only, text ≥12px, no purple "AI" styling, no side-stripe accents. `pnpm lint` (`eslint.config.js`, #113) checks the copy and bridge rules. The `typescript` package is TypeScript 6, for ESLint's parser; TypeScript 7 is `@typescript/native`, which `pnpm typecheck` runs.

## Screens

- Uninstall is the item page's foot ("Uninstall…" → `dialogs/UninstallDialog.tsx`, "Keep it" focused). See [uninstall.md](uninstall.md).
- My setup's Skills tab is `components/SkillsView.tsx`: filters (`skillFilters.ts`), the selection bar (`BulkBar`), group switches (`GroupSwitch`) and the question with the core's count (`BulkConfirm`: five or fewer, all as asked, nothing skipped, nothing else switched and no file shared through git change at once; anything else asks; the group control is a toggle button, `aria-pressed` mixed, whose question opens in a portal kept inside the window). See [bulk.md](bulk.md).
- Project switches ask once per Shared-via-git file (`dialogs/ShareDialog.tsx`; [core-inventory.md](core-inventory.md)).
- Bundles: `components/BundlesView.tsx` ([bundles.md](bundles.md)). Check my setup's progress: `components/CheckProgress.tsx` ([check-my-setup.md](check-my-setup.md)). Search's address rule: `pages/searchAddress.ts` ([search.md](search.md)). Pin reasons and failures: `pins.ts`; Pin's Advanced section (Pin, Unpin, Pin again, Forget this pin, Remove the copy, the plan's notes before the click): `ItemDetailPage.tsx`; a pinned copy's "Pinned copy for …" note, and in a Project's view "Pinned Everywhere" beside a pinned Skill's switch or dash, a link to its page where Unpin is, or Remove the copy once its library skill is gone (`libraryGone`; Pin is Everywhere-only, #82): `InventoryTable.tsx` ([pins.md](pins.md)). Update markers: `src/itemUpdates.tsx` ([item-updates.md](item-updates.md)). Clear history: `dialogs/ClearHistoryDialog.tsx` ([history.md](history.md)). Make available's Codex cells: `ItemDetailPage.tsx`, `InventoryTable.tsx` ([make-available.md](make-available.md)).

## Fixtures

UI tests run in a browser and stand in for Tauri's IPC where they need a command. Each fixture below is exactly what the core or the commands return; after changing the core or the app's commands, regenerate them with the `UPDATE_UI_FIXTURES=1` commands here.

- The Safety Check tests answer from `app/ui/tests/fixtures/*.json`, which are exactly what the commands return for `FakeRepo::known_risky()` / `known_clean()`; after changing the engine or the commands, regenerate them with `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_fixtures` (that test fails when they drift).
- Search and add's tests answer from `app/ui/tests/fixtures/search-pdf.json` (the core's results for `iskillo_testkit::catalogs`); regenerate it with `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_search_fixtures`.
- The MCP servers tab's tests answer from `app/ui/tests/fixtures/mcp-*.json`, the core's inventory for `FakeHome::machine()`; regenerate them with `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_mcp_fixtures`.
- The Uninstall dialog's tests answer from `app/ui/tests/fixtures/uninstall-plans.json` (what the `plan_uninstall` command returns for two Library Skills of `FakeHome::machine()`); regenerate it with `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_uninstall_fixtures`.
- Bundles' tests answer from `app/ui/tests/fixtures/bundles-everywhere.json` (regenerate with `UPDATE_UI_FIXTURES=1 cargo test -p iskillo-app --test ui_bundles_fixtures`), built from `iskillo_testkit::bundles::with_bundles()`.
