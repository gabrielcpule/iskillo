# Pin a copy

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first; folder writes and the Undo order are in [writes.md](writes.md). Core paths are under `crates/iskillo-core/`.

## Pin and Unpin

Pin a copy (`pins.rs`, #26): `Iskillo::plan_pin(item, harness)` / `plan_unpin` (Everywhere only) return one `Plan` with the folder writes, any Codex switch and the Pin record (`<data_dir>/pins.json`, a `FileWrite`, parsed through `parse.rs`), so one Activity entry and one Undo. Claude Code: the link in `~/.claude/skills` is removed and a copy of the Library folder made in its place (`RemoveLink` then `AddFolder`, checked by tree hash). Codex (verified in openai/codex, cited in the module docs): it drops duplicates by `SKILL.md` path only, so the Library entry is turned off by a path rule and the copy goes in `~/.codex/skills` (with a path rule of its own when name rules would switch it too). OpenCode keeps one Skill per name and switches by name, so Pin is unavailable there (`OpenCodeKeysByName`); a Claude Code pin is unavailable while OpenCode reads `~/.claude/skills` (`OpenCodeReadsClaudeFolder`). Unpin moves the copy aside into the data folder (`MoveAside`) and puts the link or switch back.

## How a pinned copy shows

A pinned copy is an Item of its own (`Placement::Pinned`, `Reach::Pinned`); the Library Item says `UnseenReason::Pinned` where the copy replaced it (still Works in Compatibility). `ItemDetail.pins` gives each AI tool's `PinState` (Available / Pinned / Unavailable with the `PinError`), shown under Advanced on the Item page (`pins.ts` words reasons; `pin_skill` / `unpin_skill` in `app/src-tauri/src/pin.rs`).

## With Uninstall, Install and Updates

Uninstall leaves pinned copies and their records, naming them (`UninstallPlan.pinned`), and keeps the Codex path rule a Codex pin depends on (`KeptReason::PinnedThere`); Unpin then refuses as `LibraryGone`. Install leaves an AI tool with a pinned copy from that Library folder unpicked and off (`TargetNote::PinnedThere`), so a Skill coming back never loads twice. `ItemUpdate.pinned` names the AI tools an Update of the Library doesn't reach.

## When `npx skills` replaces a pin

`npx skills update`/`remove` replace a Claude Code pinned copy with the link again (vercel-labs/skills, cited in `pins.rs`; Codex's copy isn't touched): a Claude Code Plan carries `PlanNote::NpxSkillsReplacesPin` and the UI says so before pinning; a record whose copy is gone is a `Problem::PinnedCopyReplaced` and the Skill's `PinState::Replaced`, never dropped silently, with Pin again (`plan_pin` replaces the record) or `plan_forget_pin` (only the record goes, `Change::ForgetPin`; `forget_pin` in the app).

## Folder writes and Undo

`folders::still_possible_after` and `already_done` let a pin free a place and fill it in one plan, and an Undo with folder writes writes its turn-off files first (`writes/pin_stopped.rs` crashes at every write): both are in [writes.md](writes.md).

## Pin and Make available

`~/.codex` here is `$CODEX_HOME` when that's set, and `~/.config/opencode` is `$XDG_CONFIG_HOME/opencode` (#84, #46): see [core-inventory.md](core-inventory.md). `tests/codex_home_and_xdg_config.rs` pins a copy with `$CODEX_HOME` set.

Pin and Make available both put a folder at `~/.codex/skills/<name>`: each is refused (`PinError::InTheWay`, `CantMakeAvailable::InTheWay`) while the other's is there, a Pin record whose place holds a link is a replaced Pin (never a pinned copy), and Make available's dangling-link fix only ever removes a link; Install of a Plugin or MCP Server never looks at Pins (`tests/batch5_where_tickets_meet.rs`).
