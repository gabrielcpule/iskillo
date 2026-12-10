import { useEffect, useRef, useState } from "react";
import { clearHistory, planClearHistory, type ClearedHistory, type ClearHistory, type HistoryFailure } from "../bridge/core";
import { Modal } from "../components/Modal";
import { copy } from "../copy";

const words = copy.clearHistory;

type Preview = { state: "loading" } | { state: "found"; shown: ClearHistory } | { state: "failed"; failure: HistoryFailure };

/**
 * "Clear history?": the core works out how many Activity entries lose their
 * backups and about how much that frees, and which unfinished changes keep
 * theirs. It says plainly that cleared changes can no longer be undone and
 * that clearing can't be undone either. "Keep history" has focus when it
 * opens. Clearing sends back exactly this preview; if Activity changed
 * since, nothing is removed and the preview is worked out again.
 */
export function ClearHistoryDialog({ onClose, onCleared }: { onClose: () => void; onCleared: (cleared: ClearedHistory) => void }) {
  const keep = useRef<HTMLButtonElement>(null);
  const [preview, setPreview] = useState<Preview>({ state: "loading" });
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [reload, setReload] = useState(0);

  useEffect(() => {
    let current = true;
    planClearHistory().then(
      (shown) => current && setPreview({ state: "found", shown }),
      (failure: HistoryFailure) => current && setPreview({ state: "failed", failure }),
    );
    return () => {
      current = false;
    };
  }, [reload]);

  const somethingToClear = preview.state === "found" && (preview.shown.entries.length > 0 || preview.shown.bytes > 0);

  const confirm = async () => {
    if (preview.state !== "found" || !somethingToClear || busy) return;
    setBusy(true);
    setProblem(null);
    try {
      onCleared(await clearHistory(preview.shown));
    } catch (error) {
      const failure = error as HistoryFailure;
      setProblem(failureWords(failure));
      if (failure.kind === "changed-since-shown" || failure.kind === "stopped") setReload((n) => n + 1);
      keep.current?.focus();
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title={words.title}
      onClose={onClose}
      initialFocus={keep}
      actions={
        <>
          <button ref={keep} type="button" className="btn btn-quiet" onClick={onClose}>
            {words.keep}
          </button>
          <button type="button" className="btn btn-danger" disabled={!somethingToClear || busy} aria-busy={busy || undefined} onClick={() => void confirm()}>
            {words.confirm}
          </button>
        </>
      }
    >
      {preview.state === "loading" && (
        <p className="muted" role="status">
          {words.loading}
        </p>
      )}
      {preview.state === "failed" && (
        <p className="uninstall-problem" role="alert">
          {failureWords(preview.failure)}
        </p>
      )}
      {preview.state === "found" && <What shown={preview.shown} />}
      {problem && (
        <p className="uninstall-problem" role="alert">
          {problem}
        </p>
      )}
    </Modal>
  );
}

function What({ shown }: { shown: ClearHistory }) {
  return (
    <>
      {shown.entries.length > 0 ? (
        <>
          <p>{words.lede(shown.entries.length, shown.bytes)}</p>
          <p className="clear-history-warning">{words.noUndo}</p>
        </>
      ) : shown.bytes > 0 ? (
        <p>{words.leftovers(shown.bytes)}</p>
      ) : (
        <p>{words.nothing}</p>
      )}
      {shown.left.length > 0 && <p className="muted">{words.kept(shown.left.length)}</p>}
    </>
  );
}

function failureWords(failure: HistoryFailure): string {
  switch (failure.kind) {
    case "changed-since-shown":
      return words.changed;
    case "stopped":
      return words.stopped(failure.notPutBack);
    case "desktop-only":
      return words.desktopOnly;
    case "other":
      return words.failed(failure.message);
  }
}
