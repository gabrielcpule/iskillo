import { useRef, useState } from "react";
import type { BulkPreview, SkillTurn } from "../bridge/core";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { BulkButtons, BulkConfirm, needsNoQuestion, type BulkTurn } from "./BulkConfirm";
import { Modal } from "./Modal";

/** More selected skills than this ask first, with the count. */
const ASK_OVER = 5;

type Asking = { on: boolean; turns: SkillTurn[]; preview: BulkPreview } | { failed: string };

/**
 * The bar over the table while skills are selected: how many, the AI tool to
 * change them in, Turn on, Turn off and Clear selection. Up to five that all
 * change as asked change at once; more, or any the core can't change or that
 * would write a file shared through git, ask first in a dialog with the
 * core's count.
 */
export function BulkBar({ selected, tools, tool, onTool, bulk, projectNote, onDone, onClear }: { selected: string[]; tools: HarnessId[]; tool: HarnessId; onTool: (tool: HarnessId) => void; bulk: BulkTurn; projectNote: string | null; onDone: () => void; onClear: () => void }) {
  const [asking, setAsking] = useState<Asking | null>(null);
  const [busy, setBusy] = useState(false);
  const barRef = useRef<HTMLDivElement>(null);
  const from = useRef<HTMLElement | null>(null);

  const apply = async (turns: SkillTurn[], on: boolean, preview: BulkPreview) => {
    setAsking(null);
    setBusy(true);
    try {
      await bulk.apply(turns, on, preview, from.current);
      onDone();
    } finally {
      setBusy(false);
    }
  };

  const turn = async (on: boolean, button: HTMLElement) => {
    if (busy) return;
    from.current = button;
    const turns = selected.map((itemId) => ({ itemId, harness: tool }));
    setBusy(true);
    try {
      const preview = await bulk.preview(turns, on);
      if (selected.length <= ASK_OVER && needsNoQuestion(preview, selected.length)) {
        setBusy(false);
        await apply(turns, on, preview);
        return;
      }
      setAsking({ on, turns, preview });
    } catch (error) {
      const failure = error as { message?: string };
      setAsking({ failed: copy.bulk.planFailed(failure.message ?? String(error)) });
    } finally {
      setBusy(false);
    }
  };

  return (
    <div ref={barRef} className="bulk-bar" role="region" aria-label={copy.bulk.barLabel}>
      <b aria-live="polite">{copy.bulk.selected(selected.length)}</b>
      <label className="bulk-tool">
        <span>{copy.bulk.tool}</span>
        <select className="select" value={tool} onChange={(event) => onTool(event.target.value as HarnessId)}>
          {tools.map((h) => (
            <option key={h} value={h}>
              {copy.harness[h]}
            </option>
          ))}
        </select>
      </label>
      <button type="button" className="btn btn-sm btn-on" aria-busy={busy || undefined} onClick={(event) => void turn(true, event.currentTarget)}>
        {copy.bulk.turnOn}
      </button>
      <button type="button" className="btn btn-sm" aria-busy={busy || undefined} onClick={(event) => void turn(false, event.currentTarget)}>
        {copy.bulk.turnOff}
      </button>
      {projectNote && <span className="bulk-bar-note">{projectNote}</span>}
      <button type="button" className="btn btn-sm btn-quiet" onClick={onClear}>
        {copy.bulk.clear}
      </button>
      {asking && "failed" in asking && (
        <Modal title={copy.bulk.dialogTitle(false)} onClose={() => setAsking(null)} actions={<BulkButtons n={0} on={false} onConfirm={() => undefined} onCancel={() => setAsking(null)} />}>
          <p role="alert">{asking.failed}</p>
        </Modal>
      )}
      {asking && "preview" in asking && (
        <Modal
          title={copy.bulk.dialogTitle(asking.on)}
          onClose={() => setAsking(null)}
          actions={<BulkButtons n={asking.preview.changes.length} on={asking.on} busy={busy} onConfirm={() => void apply(asking.turns, asking.on, asking.preview)} onCancel={() => setAsking(null)} />}
        >
          <BulkConfirm preview={asking.preview} on={asking.on} where={bulk.where} withButtons={false} onConfirm={() => undefined} onCancel={() => setAsking(null)} />
        </Modal>
      )}
    </div>
  );
}
