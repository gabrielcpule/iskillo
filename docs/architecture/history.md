# Clear history

Moved from `AGENTS.md` (#114). Read the [rules every change follows](../../AGENTS.md#rules-every-change-follows) first. Core paths are under `crates/iskillo-core/`.

## The core

Clear history (`history.rs`, #45): iskillo never prunes backups on its own, so every Activity entry stays undoable until the user clears the history. `Iskillo::plan_clear_history()` returns a `ClearHistory` (the finished entries whose `backups/<id>/` goes, oldest first, about how many bytes, and `left`: entries `unfinished` or `undoing`, which keep their backups) and `Iskillo::clear_history(&shown)` works it out again holding the data folder (`start_writing`) and clears only if it's the same (else `ClearHistoryError::ChangedSinceShown`). It removes each entry's files' copies, `undo/` snapshots and the folders Uninstall and Unpin kept, plus folders in `backups/` no entry owns; an entry without backups (links only) is left undoable.

Each folder is renamed aside first (`backups/.clearing-<id>-<n>`, or `.clearing-orphan-<n>` for one no entry owns, so a reused id never counts it; a set-aside folder counts for an entry only if that entry names backups; a refusal moves back what moved and clears nothing, and if it can't move one back that's `ClearHistoryError::Stopped`, naming the folders and marking their entries cleared), then the log marks the entries `historyClearedAt`, then what was set aside is deleted; what can't be is `ClearedHistory.not_removed` and goes at the next clear. Deleting never follows a link (`symlink_metadata`; a symlink or junction is removed as a link, `folders::remove_link`), makes read-only files and (on Unix) folders removable and retries briefly on Windows (`atomic::retried`). A cleared entry's Undo (planned or applied) is refused as `WriteError::HistoryCleared`. Clearing isn't an Activity entry and can't be undone.

## The app and the UI

The app's side is `app/src-tauri/src/history.rs` (`plan_clear_history` / `clear_history`), Settings' History section opens `dialogs/ClearHistoryDialog.tsx` ("Keep history" focused), and Activity labels a cleared entry "Can't be undone: history cleared". `src/history.rs`: `plan_clear_history` / `clear_history` (the shown preview comes back and is cleared only if unchanged, else `changed-since-shown`).
