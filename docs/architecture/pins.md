# Pin a copy

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first; folder writes and the Undo order are in [writes.md](writes.md). Core paths are under `crates/iskillo-core/`.

## Pin and Unpin

Pin a copy (`pins.rs`, #26): `Iskillo::plan_pin(item, harness)` / `plan_unpin` (Everywhere only) return one `Plan` with the folder writes, any Codex switch and the Pin record (`<data_dir>/pins.json`, a `FileWrite`, parsed through `parse.rs`), so one Activity entry and one Undo. Claude Code: the link in `~/.claude/skills` is removed and a copy of the Library folder made in its place (`RemoveLink` then `AddFolder`, checked by tree hash). Codex (verified in openai/codex, cited in the module docs): it drops duplicates by `SKILL.md` path only, so the Library entry is turned off by a path rule and the copy goes in `~/.codex/skills` (with a path rule of its own when name rules would switch it too). OpenCode keeps one Skill per name and switches by name, so Pin is unavailable there (`OpenCodeKeysByName`); a Claude Code pin is unavailable while OpenCode reads `~/.claude/skills` (`OpenCodeReadsClaudeFolder`). Unpin moves the copy aside into the data folder (`MoveAside`) and puts the link or switch back.

## Everywhere only, and what a Project's view says (#82)

Pin is Everywhere-only in v0.1; Pin per Project isn't built (the owner's decision on #82), for three reasons:

- Claude Code gives a personal Skill priority over a Project's own with the same name ("Enterprise over personal, and personal over project", [Skills docs, "Resolve skills that share a name"](https://code.claude.com/docs/en/skills)), so a copy pinned for one Project in its `.claude/skills` would lose to the personal link it was meant to freeze.
- Claude Code's `skillOverrides` is keyed by name ("matches entries against skill names only", same page), so a Project can't turn the Library's Skill off and its pinned copy on: one setting reaches both.
- ADR 0008 makes Codex switches Everywhere-only, so Codex can't turn the Library entry off for one Project either.

A Project's view says so instead. A pinned copy's entry is `Placement::Pinned` and the Library Skill's reason is `UnseenReason::Pinned`, in a Project as Everywhere (`tests/pin_in_a_project.rs`); a copy whose Library Skill was uninstalled also says `HarnessEntry::library_gone` (sent as `libraryGone`, set by `pins::mark`), so the view names Remove the copy instead of Unpin. The copy keeps the state and switch a Skill of its name has in that Project (a Project's own Claude Code setting for that name reaches it; Codex's is read-only, ADR 0008). In the app, the cell says "Pinned Everywhere" beside the switch (the copy) or the dash (the Library Skill), a link to the Skill's page, where Unpin (or Remove the copy) is (`InventoryTable.tsx`, [ui.md](ui.md)). `iskillo list --project` adds ", pinned Everywhere" to the copy's cell and a "Pinned Everywhere" block naming each copy and its `iskillo unpin` command (`--remove` once the Library Skill is gone); `--json` carries the same `placement`, `libraryGone` and `unseen` reason.

## How a pinned copy shows

A pinned copy is an Item of its own (`Placement::Pinned`, `Reach::Pinned`; My setup's row says "Pinned copy for …"); the Library Item says `UnseenReason::Pinned` where the copy replaced it (still Works in Compatibility). Where no AI tool finds the Library Skill any more (only Claude Code reached it, through the link Pin replaced), `pins::mark` adds it without AI tools (`inventory::unseen_library_skill`, same id and Source), so it stays in My setup with the reason and its page keeps Unpin (#82). `ItemDetail.pins` gives each AI tool's `PinState` (Available with the plan's notes / Pinned / Unavailable with the `PinError` / Replaced / LibraryGone), shown under Advanced on the Item page (`pins.ts` words reasons; `pin_skill` / `unpin_skill` / `forget_pin` / `remove_pinned_copy` in `app/src-tauri/src/pin.rs`).

## What the copy leaves out

Pin copies plain files only (`AddFolder`, by tree hash; nothing is followed, ADR 0007), so the links inside the Library folder and the folders that hold no file aren't in the copy. `folders::left_out` names them (the topmost empty folder only) and the Pin's plan carries `PlanNote::CopyLeavesOut`; `PinState::Available.notes` (and `Replaced.notes` for Pin again) carry it to the page, which says it before the click.

## Unpin and the data folder's drive

Unpin (and Remove the copy) move the copy aside into iskillo's data folder with one rename, which can't cross drives (`folders::moved`). `folders::same_drive` (the device on Unix, the volume on Windows; unknown counts as the same) refuses it while planning as `PinError::DataFolderOnAnotherDrive`, so `PinState::Pinned.unpin` says so before the click.

## A Library that changed after the Pin was planned

`writes.rs` checks each `AddFolder`'s source by tree hash before anything is written, refusing as `WriteError::FolderChangedSincePlanned` naming the folder (the Library's, for a Pin); the app turns it into `PinFailure::LibraryChanged` and the toast says the library's copy changed while pinning.

## With Uninstall, Install and Updates

Uninstall leaves pinned copies and their records, naming them (`UninstallPlan.pinned`), and keeps the Codex path rule a Codex pin depends on (`KeptReason::PinnedThere`); Unpin then refuses as `LibraryGone`, and the copy's `PinState::LibraryGone` offers Remove the copy instead (#82): `plan_remove_pinned_copy` moves the copy aside into the data folder (`Change::RemovePinnedCopy`, kept for the Undo), removes the record and, in Codex, every switch Pin wrote (`ClearSetting`): the copy's path rules and the Library entry's, even an `enabled = false` one from before the Pin, since left there it would switch off a Skill installed again at that path. That leaves `config.toml` as Uninstall would have without the Pin; a rule by name stays. It's refused as `LibraryThere` while the Library has the Skill (unpin it). Claude Code's `skillOverrides` key for that name stays. The copy's page foot says it's unpinned or removed under Advanced, not uninstalled. Install leaves an AI tool with a pinned copy from that Library folder unpicked and off (`TargetNote::PinnedThere`), so a Skill coming back never loads twice. `ItemUpdate.pinned` names the AI tools an Update of the Library doesn't reach.

## When `npx skills` replaces a pin

`npx skills update`/`remove` replace a Claude Code pinned copy with the link again (vercel-labs/skills, cited in `pins.rs`; Codex's copy isn't touched): a Claude Code Plan carries `PlanNote::NpxSkillsReplacesPin` and the UI says so before pinning; a record whose copy is gone is a `Problem::PinnedCopyReplaced` and the Skill's `PinState::Replaced`, never dropped silently, with Pin again (`plan_pin` replaces the record) or `plan_forget_pin` (the record goes, `Change::ForgetPin`; `forget_pin` in the app).

## A Codex pin whose copy is gone (#82)

Pin's own path rule turns the Library entry off in Codex, so a Codex record keeps the state the Library entry had when it was pinned (`libraryOn`). Pin again gives the new copy that state (not the Library entry's current, Pin-made off), and Forget takes Pin's switches away: the copy's path rules go and the Library entry gets that state back (a `TurnOn`/`ClearSetting` step on `config.toml` in the same plan), so Codex loads the Library's Skill again. A record made before iskillo kept `libraryOn` falls back to Codex's rules for every Skill of that name (`SkillRules::state_by_name`: on unless a rule by name turns it off), and the plan carries `PlanNote::EarlierStateGuessed` saying so. Forget in Codex reads `config.toml`, so it needs a readable one: one it can't read or parse refuses the plan as `PinError::Unreadable` (naming the file and the line and column, never its text) and nothing is written. A record's folders that are gone (the copy deleted, the Library uninstalled) are resolved through any link above them (`folders::real_path_to_be`: `~/.agents` or `~/.codex/skills` linked from dotfiles), the paths Pin wrote its rules by, so Forget and Remove find those rules. A link at the copy's or the Library's place itself is never followed (`real_place`): Pin's copy and the Library folder are plain folders, so a link there is something else's (Make available's link, or the user's own Skill linked in after Uninstall). Forget and Remove leave Codex's rules for it alone, since those rules follow the link and are that Skill's own switch, and the record is never taken for that Skill.

## Folder writes and Undo

`folders::still_possible_after` and `already_done` let a pin free a place and fill it in one plan, and an Undo with folder writes writes its turn-off files first (`writes/pin_stopped.rs` crashes at every write): both are in [writes.md](writes.md).

## Pin and Make available

`~/.codex` here is `$CODEX_HOME` when that's set, and `~/.config/opencode` is `$XDG_CONFIG_HOME/opencode` (#84, #46): see [core-inventory.md](core-inventory.md). `tests/codex_home_and_xdg_config.rs` pins a copy with `$CODEX_HOME` set.

Pin and Make available both put a folder at `~/.codex/skills/<name>`: each is refused (`PinError::InTheWay`, `CantMakeAvailable::InTheWay`) while the other's is there, a Pin record whose place holds a link is a replaced Pin (never a pinned copy), and Make available's dangling-link fix only ever removes a link; Install of a Plugin or MCP Server never looks at Pins (`tests/batch5_where_tickets_meet.rs`).
