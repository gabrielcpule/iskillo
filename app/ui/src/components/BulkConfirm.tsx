import { useCallback } from "react";
import { planSkillsState, type BulkPreview, type SkillTurn } from "../bridge/core";
import { failureReason, useChanges } from "../changes";
import { copy } from "../copy";

/** Skipped skills listed by name before the rest are counted. */
const LISTED = 5;

/** A bulk change for the skills table: work it out, then make exactly that. */
export type BulkTurn = {
  /** What turning `turns` on or off would do. Reads only. */
  preview: (turns: SkillTurn[], on: boolean) => Promise<BulkPreview>;
  /** Makes the change `preview` showed. Resolves true when it was made (the toast says how it went). */
  apply: (turns: SkillTurn[], on: boolean, preview: BulkPreview, from?: HTMLElement | null) => Promise<boolean>;
  /** "everywhere" or "in acme-web", for the questions. */
  where: string;
};

export function useBulkTurn(project: string | null, projectName: string | null): BulkTurn {
  const changes = useChanges();
  const preview = useCallback((turns: SkillTurn[], on: boolean) => planSkillsState(turns, on, project), [project]);
  const { turnMany } = changes;
  const apply = useCallback((turns: SkillTurn[], on: boolean, shown: BulkPreview, from?: HTMLElement | null) => turnMany(turns, on, project, shown.shown, from), [turnMany, project]);
  return { preview, apply, where: projectName ? copy.bulk.inProject(projectName) : copy.bulk.everywhere };
}

/**
 * Whether a change can be made without asking again: it changes exactly the
 * `asked` skills the person already saw counted, leaves none out, switches
 * no skill they didn't pick, and writes no file shared through git.
 */
export function needsNoQuestion(preview: BulkPreview, asked: number): boolean {
  return preview.changes.length > 0 && preview.changes.length === asked && preview.skipped.length === 0 && preview.shared.length === 0 && preview.also.length === 0;
}

/**
 * `turns`, with the skills `preview` left out because their Just-me file is
 * shared through git, or because their AI tool saves a project setting only
 * in a file the team shares and Shared via git wasn't chosen (#57), asked
 * for as Shared via git instead (as a single switch's "Save shared via git
 * instead"); null when there are none. The change planned that way names
 * the shared files and is asked about before it's made.
 */
export function sharedInstead(turns: SkillTurn[], preview: BulkPreview): SkillTurn[] | null {
  const refused = preview.skipped.filter((s) => s.reason.kind === "shared-through-git" || s.reason.kind === "choose-shared");
  if (refused.length === 0) return null;
  return turns.map((t) => (refused.some((s) => s.itemId === t.itemId && s.harness === t.harness) ? { ...t, sharing: "sharedViaGit" } : t));
}

/**
 * The question before a bulk change, with what the core worked out: how many
 * skills change, skills not picked that change too, which are already that
 * way, which can't be changed (and why), and the files teammates get through
 * git. Used in the group switch's popover and the selection bar's dialog.
 */
export function BulkConfirm({ preview, on, where, busy, onConfirm, onCancel, onShared, withButtons = true }: { preview: BulkPreview; on: boolean; where: string; busy?: boolean; onConfirm: () => void; onCancel: () => void; onShared?: () => void; withButtons?: boolean }) {
  const n = preview.changes.length;
  const tools = copy.check.list([...new Set(preview.changes.map((c) => c.harness))].map((h) => copy.harness[h]));
  const listed = preview.skipped.slice(0, LISTED);
  return (
    <div className="bulk-confirm">
      {n > 0 ? <p className="bulk-question">{copy.bulk.question(on, n, tools, where)}</p> : <p className="bulk-question">{copy.bulk.nothing(on)}</p>}
      {preview.also.map((a) => (
        <p key={`${a.harness}|${a.on}|${a.project ?? ""}`} className="bulk-also">
          {copy.bulk.also(a.on, copy.check.list(a.skills), a.skills.length, copy.harness[a.harness], a.project)}
        </p>
      ))}
      {preview.unchanged.length > 0 && n > 0 && <p className="bulk-line">{copy.bulk.already(preview.unchanged.length, on)}</p>}
      {preview.skipped.length > 0 && (
        <div className="bulk-skipped">
          <p className="bulk-line">{copy.bulk.skippedHeading(preview.skipped.length)}</p>
          <ul>
            {listed.map((s) => (
              <li key={`${s.itemId}|${s.harness}`}>
                <b>{copy.bulk.skippedItem(s.name, copy.harness[s.harness])}</b>: {failureReason(s.reason)}
              </li>
            ))}
            {preview.skipped.length > LISTED && <li>{copy.bulk.skippedMore(preview.skipped.length - LISTED)}</li>}
          </ul>
          {onShared && (
            <button type="button" className="link-button" onClick={onShared}>
              {copy.bulk.saveShared}
            </button>
          )}
        </div>
      )}
      {preview.shared.length > 0 && n > 0 && <p className="bulk-shared">{copy.bulk.shared(copy.check.list(preview.shared.map((f) => f.shown)), preview.shared.length)}</p>}
      {withButtons && <BulkButtons n={n} on={on} busy={busy} onConfirm={onConfirm} onCancel={onCancel} />}
      {n > 0 && <p className="bulk-note">{copy.bulk.undoNote}</p>}
    </div>
  );
}

export function BulkButtons({ n, on, busy, onConfirm, onCancel }: { n: number; on: boolean; busy?: boolean; onConfirm: () => void; onCancel: () => void }) {
  return (
    <div className="bulk-actions">
      {n > 0 && (
        <button type="button" className={`btn btn-sm${on ? " btn-on" : " btn-primary"}`} aria-busy={busy || undefined} onClick={() => !busy && onConfirm()}>
          {copy.bulk.confirm(on, n)}
        </button>
      )}
      <button type="button" className="btn btn-sm btn-quiet" onClick={onCancel}>
        {n > 0 ? copy.bulk.cancel : copy.modal.close}
      </button>
    </div>
  );
}
