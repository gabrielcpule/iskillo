# Make available in Codex

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first; folder writes are in [writes.md](writes.md). Core paths are under `crates/iskillo-core/`.

Make available in Codex (`make_available.rs`, #37): `Iskillo::plan_make_available(&[item ids])` returns a `MakeAvailable` (the Skills made available, `skipped` ones with a `CantMakeAvailable` reason, one `Plan`) and `Iskillo::make_available(&shown)` plans again under the lock and applies only if it's the same change (else `SetupChangedSincePlanned`, `changed-since-shown` in the app; the app's toast names each Skill left alone and why). Only a Skill another installer owns (Orchestra) that Codex can't see is eligible.

Verified at openai/codex `aa7be69` and vercel-labs/skills `71e158f` (in the module docs): Codex reads `$CODEX_HOME/skills` and follows directory links (and junctions) there in User scope, while `npx skills` tracks only `~/.agents/skills` for Codex, so the link goes into `~/.codex/skills` (made with `FolderWrite::MakeFolder` if missing; refused when that folder is a link to the Library), as `FolderWrite::AddLink` to the owner's folder (no move, no copy), turned off in Codex in the same Plan (a `[[skills.config]]` path rule), and recorded in `made-available.json` in the data folder (a file write of the Plan, so Undo restores it). `made_available()` reads the record; a recorded link is matched by its real parent folder and name, so a home reached through a link (`/home` → `/usr/home`) still matches what the inventory reports.

A recorded link whose folder is gone is Check my setup's dangling-link Finding with a fix (`plan_setup_fix`: removes the link, its Codex rule and its record entry, one Undo); iskillo's own Uninstall drops the record entries for the folder it moves aside in the same Plan. Crash-at-every-write tests are in `writes/make_available_stopped.rs`.

Pin and Make available both put a folder at `~/.codex/skills/<name>`: how they keep out of each other's way is in [pins.md](pins.md).

`~/.codex` here is `$CODEX_HOME` when that's set, and `~/.config/opencode` is `$XDG_CONFIG_HOME/opencode` (#84, #46): see [core-inventory.md](core-inventory.md). `tests/codex_home_and_xdg_config.rs` makes a Skill available with `$CODEX_HOME` set.

## The app

`src/make_available.rs` in `app/src-tauri`: `make_available(item_ids)` plans and applies Make available in Codex (the Item page's Codex cell, `ItemDetailPage.tsx`, and a My setup group's Codex cell, `InventoryTable.tsx`).
