# Uninstall

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first; folder writes and the Undo order are in [writes.md](writes.md). Core paths are under `crates/iskillo-core/`.

## The core

Uninstall (`uninstall.rs`, #33): `Iskillo::plan_uninstall(item)` returns an `UninstallPlan` (every AI tool affected, every file and folder, `broken_links` in Projects' own files, left alone, and `kept` settings with why: Shared via git, also about other Skills, or leading outside the Project), and `Iskillo::uninstall(&plan)` plans again under the lock and applies only if it's the same change (else `ChangedSincePlanned`). Only a Library Skill (`npx skills` or iskillo's Library) is uninstalled: Orchestra's are refused as `InstalledBy` naming the installer, a Plugin's as `ComesWithPlugin`, an AI tool's own folder or a Project's as `NotInLibrary`.

One Plan, so one Activity entry and one Undo: the lock record (`LockWrite::set_skill(name, None)`), each link to it in an AI tool's global skills folder or inside the Library itself (`FolderWrite::RemoveLink`, keeping its target as written; a Library link's step has no AI tool), each Just-me on/off setting that is only about it (a setting another Skill's state depends on stays: checked with `states_changed`), and the folder itself, `FolderWrite::MoveAside`: renamed whole (never copied or deleted) into `backups/<entry>/folders/<n>-<name>` in iskillo's data folder; the Activity entry records that path as `kept`, and its Undo is `MoveBack`, byte-exact, refused while anything is at the folder's place. That record is the one to read for what an Uninstall removed (steps `Uninstall`/`ClearSetting`/`Unlink`, folders `moveAside` with `kept`). A data folder on another drive is refused, not copied.

A folder write that stops after its folder moved returns what it did with the error (`folders::Stopped`), so the roll-back moves it back or, if it can't, the entry stays unfinished and its Undo finds the folder (an unfinished entry's `MoveBack` takes the kept folder's hash as it is, and so does one whose Undo stopped after moving the folder back: it stays `undoing`, so an Undo refused because the folder changed as it moved back can be tried again). A name two Library Skills share is refused as `Ambiguous` (name it by id).

Uninstall leaves pinned copies and their records, naming them (`UninstallPlan.pinned`), and keeps the Codex path rule a Codex pin depends on (`KeptReason::PinnedThere`); afterwards the copy's page offers Remove the copy (`plan_remove_pinned_copy`, #82); see [pins.md](pins.md). iskillo's own Uninstall drops Make available's record entries for the folder it moves aside in the same Plan (see [make-available.md](make-available.md)). Clear history later removes the folders Uninstall kept ([history.md](history.md)).

## The app and the UI

`src/uninstall.rs` in `app/src-tauri`: `plan_uninstall` / `uninstall` (the shown plan is applied only if unchanged, else `changed-outside`); see [app.md](app.md) for shown plans. Uninstall is the item page's foot ("Uninstall…" → `dialogs/UninstallDialog.tsx`, "Keep it" focused). The dialog's tests answer from `app/ui/tests/fixtures/uninstall-plans.json` (see [ui.md](ui.md)).
