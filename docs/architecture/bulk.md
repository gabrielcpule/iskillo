# Bulk Turn on / Turn off

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first; switches are in [core-inventory.md](core-inventory.md). Core paths are under `crates/iskillo-core/`.

## The core

Bulk Turn on / Turn off (`bulk.rs`, #22): `Iskillo::plan_bulk_turn(&[(item, Harness)], scope, on)` (or `plan_bulk_turn_as` with a sharing per Skill) returns a `BulkTurn` (one `Plan`, so one Activity entry and one Undo; `changes`, `unchanged` and `skipped` (with each `TurnError`) counted from the setup as the change found it, `also` naming Skills not asked for that it switches too, `shared_files()`).

It never duplicates a switch's logic: each Skill goes through `plan_turn_with` over a planning view, `Iskillo::planning_over(files, started)`, that reads the files as the Skills before it leave them (`read_planned`, `open_edited`, `with_planned`) and finds Items in the inventory read once at the start (`turn_inventory`), and the parts are merged so each file is written once. A new check in a single switch's planner applies to bulk by itself; anything a planner reads must go through `read_planned`/`open_edited`, not `read_optional`/`Edited::open`.

What else the change switches is worked out once (`Iskillo::states_changed`); where it reaches a Claude Code Skill not asked for, only the Skills asked for that Claude Code knows by one of its keys are planned again with their own check (`turn::Others::RefuseBut`, which lets Skills asked for together switch each other). `tests/bulk_turn.rs` holds a proportionality bound on planning time, timed in the test thread's CPU time (`iskillo_testkit::cpu`, #76).

A switch's refusals reach bulk per Skill: a Project Skill whose AI tool would write a Shared-via-git file without Shared via git chosen is skipped as `SharedNotChosen` (nothing planned for it; the UI's "Save these shared via git instead" plans those again as Shared via git and names the shared files in its question), and in the planning view (`planning_a_bulk_change`) a switch that edits nothing isn't refused on its own, so a Skill an earlier one's setting switches counts as changed and one nothing switches is skipped as `NothingToChange`.

## The app and the UI

`src/bulk.rs` in `app/src-tauri`: `plan_skills_state` previews a bulk change; `set_skills_state` gets that preview's number back, plans again and applies only if it's the same change as the kept plan (else `changed-since-shown`). See [app.md](app.md) for shown plans.

My setup's Skills tab is `components/SkillsView.tsx`: filters (`skillFilters.ts`), the selection bar (`BulkBar`), group switches (`GroupSwitch`) and the question with the core's count (`BulkConfirm`: five or fewer, all as asked, nothing skipped, nothing else switched and no file shared through git change at once; anything else asks; the group control is a toggle button, `aria-pressed` mixed, whose question opens in a portal kept inside the window).
