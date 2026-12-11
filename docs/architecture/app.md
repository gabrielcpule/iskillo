# The Tauri shell (`app/src-tauri`)

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first. Paths here are under `app/src-tauri/`; the UI is in [ui.md](ui.md).

`app/src-tauri` (crate `iskillo-app`, in the Cargo workspace): the Tauri shell. Commands in `src/commands.rs` are thin wrappers over the core.

## Watching the setup

`src/watch.rs` watches `Iskillo::watched_paths()` (every settings file and Skills folder the inventory reads, plus the Library lock) and emits `setup-changed` so the UI reads the setup again (links in watched folders aren't followed: the folder each leads to is watched without its subfolders and only its `SKILL.md` counts, and a Project folder that is a link or leads outside the Project is never walked; a file `Iskillo::watched_digest` gives a digest for, so far only `~/.claude.json`, counts only when that digest changed, so Claude Code rewriting its history and counters about once a minute neither re-reads the setup nor reruns Check my setup, #98); a change refused because a file changed outside iskillo reaches the UI as `changed-outside`.

Its tests (`tests/watch.rs`) use real OS notifications in a fake home, so they don't count on the test's own writes landing less than the quiet time apart, which a busy machine breaks (#76): a burst whose writes must arrive as one is written while the watcher's thread is held in its notification for an earlier edit (and the quiet time itself is checked with a watcher of its own whose quiet time, 2 s, is ten times the gap between two edits), `~/.claude.json` is rewritten the way Claude Code writes it (beside it, then renamed over it, so it's never seen half written), and a test waits for the watcher to go quiet rather than for a fixed time.

## Where the AI tools' folders are (#84, #46)

`AppState::for_this_machine` opens the core over `Environment::for_this_machine()`, which reads `CODEX_HOME` and `XDG_CONFIG_HOME` once, from the app's own environment, when the app starts (see [core-inventory.md](core-inventory.md)); the watcher then watches the folders they name. An app started from the Dock, Finder or a desktop launcher gets the session's environment, not the shell's, so a variable set only in a shell profile doesn't reach it (#100) and the app reads the default folders while the CLI started from that shell reads the moved ones; nothing here works around that yet. A change to either variable takes effect when the app starts again.

## Update checks

`src/updates.rs` runs the launch-time checks in the background when Settings' update check is on, failing closed when the settings file can't be read (iskillo's own, then Item Updates only when `Iskillo::item_updates_due()`, i.e. the last check is older than `ITEM_UPDATES_INTERVAL`, 12 h; emitting `item-updates-changed`); "Check now" is never held back; `item_updates` / `check_item_updates` read or run the Item check for the Updates page and My setup's "Update available" markers (`src/itemUpdates.tsx` in the UI). The core's side is in [item-updates.md](item-updates.md).

## Shown plans and entries (#79)

`src/shown.rs` (#79): `ShownPlans` in `AppState` keeps every plan the webview is shown (Install, Uninstall, bulk) under a number: a newer plan for the same dialog (Install from the same check, Uninstall of the same Item, the same bulk change) replaces all but the one before it (`PER_DIALOG`, 2), at most `MOST_KEPT` (8) in all, since plans hold whole settings files; `plan_install` / `plan_uninstall` return `Shown<T>` (`{ shown, ...plan }`, the plan without any file's text) and `plan_skills_state` a `BulkPreview` with `shown`, and `install(check_id, shown)` / `uninstall(shown)` / `set_skills_state(…, shown)` take only that number back, hand the kept plan to the core (`Iskillo::install`, `Iskillo::uninstall`, `Plan::same_change_as`, unchanged) and forget it once applied; a number no longer kept (or an Install number for another check) is refused as `changed-since-shown`.

Every command returning an Activity entry (switches, Undo, `list_activity`, Install, Uninstall, Pin, fixes, Make available) sends it as `iskillo_core::ShownEntry`, without each file's `edits` (the keys' values); Activity on disk and `iskillo activity --json` keep them. `tests/no_secrets_reach_the_ui.rs` runs the plan commands on `FakeHome::machine()` and fails if what's sent holds a fixture secret (`wx-fixture-secret-0001`, …) or a UI fixture does; `tests/everything_the_ui_gets.rs` does the same for every read, switch, Use Everywhere, Pin, fix, Uninstall, Activity and Undo.

## Command modules

- `src/uninstall.rs`: `plan_uninstall` / `uninstall` (the shown plan is applied only if unchanged, else `changed-outside`). See [uninstall.md](uninstall.md).
- `src/history.rs`: `plan_clear_history` / `clear_history` (the shown preview comes back and is cleared only if unchanged, else `changed-since-shown`). See [history.md](history.md).
- `src/make_available.rs`: `make_available(item_ids)` plans and applies Make available in Codex (the Item page's Codex cell, `ItemDetailPage.tsx`, and a My setup group's Codex cell, `InventoryTable.tsx`). See [make-available.md](make-available.md).
- `src/bulk.rs`: `plan_skills_state` previews a bulk change; `set_skills_state` gets that preview's number back, plans again and applies only if it's the same change as the kept plan (else `changed-since-shown`). See [bulk.md](bulk.md).
- `src/pin.rs`: `pin_skill` / `unpin_skill` (and `forget_pin`, `remove_pinned_copy`; a Library folder that changed after the plan is `library-changed`). See [pins.md](pins.md).
- Bundles reuse `set_skill_state` / `set_mcp_state` / `set_plugin_state` ([bundles.md](bundles.md)); `check_setup` sends Check my setup's progress through a Tauri `Channel` ([check-my-setup.md](check-my-setup.md)).
