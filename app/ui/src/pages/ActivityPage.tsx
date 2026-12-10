import { useEffect, useRef, useState } from "react";
import { listActivity, type ActivityEntry } from "../bridge/core";
import { entryWords, isInstall, isUninstall, useChanges } from "../changes";
import { copy } from "../copy";
import { PageFrame } from "../shell/PageFrame";

type Loaded =
  | { state: "loading" }
  | { state: "outside-desktop-app" }
  | { state: "failed"; reason: string }
  | { state: "found"; entries: ActivityEntry[] };

/**
 * Activity: every change iskillo made, newest first. Each entry shows its
 * files behind "Show files (N)" and has its own Undo, which reverses only
 * that change. An undone entry stays in the list, marked "Undone at …"; one
 * whose backups Clear history removed (Settings) says it can't be undone.
 */
export function ActivityPage() {
  const changes = useChanges();
  const loaded = useActivity(changes.version);
  return (
    <PageFrame title={copy.nav.activity} lede={copy.pages.activity.lede}>
      {loaded.state === "loading" && (
        <p className="muted" role="status">
          {copy.activity.loading}
        </p>
      )}
      {loaded.state === "outside-desktop-app" && <p className="muted">{copy.activity.outsideDesktopApp}</p>}
      {loaded.state === "failed" && (
        <p className="activity-failed" role="alert">
          {copy.activity.failed(loaded.reason)}
        </p>
      )}
      {loaded.state === "found" &&
        (loaded.entries.length === 0 ? (
          <p className="activity-empty">{copy.activity.empty}</p>
        ) : (
          <ol className="activity-list" aria-label={copy.activity.listLabel}>
            {loaded.entries.map((entry) => (
              <Entry key={entry.id} entry={entry} />
            ))}
          </ol>
        ))}
    </PageFrame>
  );
}

/** A change iskillo stopped partway through: an install says so its own way. */
function unfinishedWords(steps: ActivityEntry["steps"]): string {
  if (isUninstall(steps)) return copy.change.uninstallUnfinished(steps[0]?.change.item ?? "");
  if (isInstall(steps)) return copy.change.installUnfinished(steps[0]?.change.item ?? "");
  return copy.change.unfinished(entryWords(steps));
}

function Entry({ entry }: { entry: ActivityEntry }) {
  const { undo } = useChanges();
  const [busy, setBusy] = useState(false);
  const [refused, setRefused] = useState<string | null>(null);
  const undoneRef = useRef<HTMLSpanElement>(null);
  const focusUndone = useRef(false);
  const what = entry.unfinished && !entry.undoneAt ? unfinishedWords(entry.steps) : entryWords(entry.steps);
  const now = new Date();

  // After Undo, the button is replaced by "Undone at …": focus moves there.
  useEffect(() => {
    if (entry.undoneAt && focusUndone.current) {
      focusUndone.current = false;
      undoneRef.current?.focus();
    }
  }, [entry.undoneAt]);

  const onUndo = () => {
    setBusy(true);
    setRefused(null);
    focusUndone.current = true;
    undo(entry.id).then(
      () => setBusy(false),
      (error: Error) => {
        focusUndone.current = false;
        setBusy(false);
        setRefused(error.message);
      },
    );
  };

  return (
    <li className={entry.undoneAt ? "activity-entry is-undone" : "activity-entry"}>
      <time className="activity-when" dateTime={entry.at}>
        {copy.activity.time(new Date(entry.at), now)}
      </time>
      <div className="activity-main">
        <p className="activity-what">{what}</p>
        {entry.files.length + (entry.folders?.length ?? 0) > 0 && (
          <details className="activity-files">
            <summary>{copy.activity.showFiles(entry.files.length + (entry.folders?.length ?? 0))}</summary>
            <ul>
              {(entry.folders ?? []).map((f) => (
                <li key={f.at.path}>
                  <code>{f.at.shown}</code>
                </li>
              ))}
              {entry.files.map((f) => (
                <li key={f.file.path}>
                  <code>{f.file.shown}</code>
                </li>
              ))}
            </ul>
          </details>
        )}
        {entry.undoing && !entry.undoneAt && <p className="activity-stopped">{copy.change.undoUnfinished}</p>}
        {refused && (
          <p className="activity-refused" role="alert">
            {copy.change.undoFailed(refused)}
          </p>
        )}
      </div>
      {entry.undoneAt ? (
        <span ref={undoneRef} tabIndex={-1} className="activity-undone">
          {copy.activity.undoneAt(copy.activity.time(new Date(entry.undoneAt), now))}
        </span>
      ) : entry.historyClearedAt ? (
        <span className="activity-undone activity-cleared">{copy.activity.historyCleared}</span>
      ) : (
        <button type="button" className="btn btn-sm" onClick={onUndo} disabled={busy} aria-label={copy.activity.undoLabel(what)}>
          {copy.activity.undo}
        </button>
      )}
    </li>
  );
}

/** Reads Activity on each visit, and again after every change or undo. */
function useActivity(version: number): Loaded {
  const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });
  useEffect(() => {
    let current = true;
    listActivity().then(
      (entries) => current && setLoaded(entries ? { state: "found", entries } : { state: "outside-desktop-app" }),
      (error: unknown) => current && setLoaded({ state: "failed", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, [version]);
  return loaded;
}
