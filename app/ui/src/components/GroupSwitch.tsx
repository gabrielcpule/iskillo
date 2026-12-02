import { useEffect, useRef, useState } from "react";
import type { BulkPreview, InventoryItem, SkillTurn } from "../bridge/core";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { BulkConfirm, needsNoQuestion, type BulkTurn } from "./BulkConfirm";

/** Groups bigger than this ask first, with the count, even when all on or all off. */
const ASK_OVER = 5;

type Step =
  | { kind: "closed" }
  | { kind: "choose" }
  | { kind: "working"; on: boolean }
  | { kind: "confirm"; on: boolean; turns: SkillTurn[]; preview: BulkPreview }
  | { kind: "failed"; reason: string };

/**
 * A group row's switch for one AI tool: every skill shown in the group that
 * can be switched there (filters apply; skills managed elsewhere and ones the
 * AI tool can't set here aren't counted). On, off or mixed. A group of five
 * or fewer that's all on or all off changes at once; a bigger one asks first
 * with the count, and a mixed one asks which way ("Turn on the other 3" /
 * "Turn off all 4"). The count asked about is the core's: skills it can't
 * change are listed with why, and files shared through git are named.
 */
export function GroupSwitch({ group, harness, items, bulk }: { group: string; harness: HarnessId; items: InventoryItem[]; bulk: BulkTurn }) {
  const [step, setStep] = useState<Step>({ kind: "closed" });
  const [busy, setBusy] = useState(false);
  const switchRef = useRef<HTMLButtonElement>(null);
  const popRef = useRef<HTMLDivElement>(null);
  const tool = copy.harness[harness];
  const stateOf = (item: InventoryItem) => item.harnesses.find((e) => e.harness === harness)?.state;
  const onItems = items.filter((i) => stateOf(i) === "on");
  const offItems = items.filter((i) => stateOf(i) !== "on");
  const state = onItems.length === items.length ? "on" : onItems.length === 0 ? "off" : "mixed";
  const asks = state === "mixed" || items.length > ASK_OVER;
  const open = step.kind !== "closed";

  const close = (refocus = true) => {
    setStep({ kind: "closed" });
    if (refocus) switchRef.current?.focus();
  };

  useEffect(() => {
    if (!open) return;
    const onDown = (event: MouseEvent) => {
      if (!popRef.current?.contains(event.target as Node) && !switchRef.current?.contains(event.target as Node)) setStep({ kind: "closed" });
    };
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        close();
      }
    };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => {
      document.removeEventListener("mousedown", onDown);
      document.removeEventListener("keydown", onKey);
    };
  }, [open]);

  // Focus moves into the popover each time it shows something new to act on.
  useEffect(() => {
    if (step.kind === "choose" || step.kind === "confirm" || step.kind === "failed") popRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
  }, [step.kind]);

  const apply = async (turns: SkillTurn[], on: boolean, preview: BulkPreview) => {
    setBusy(true);
    try {
      close();
      await bulk.apply(turns, on, preview, switchRef.current);
    } finally {
      setBusy(false);
    }
  };

  /**
   * Works out turning `chosen` on or off. When the person already saw what
   * it does (`asked`) and it's exactly that, makes it at once; otherwise asks
   * with the core's count. A small group's own press (`quiet`) shows nothing
   * until there's something to ask.
   */
  const start = async (chosen: InventoryItem[], on: boolean, asked: boolean, quiet = false) => {
    const turns = chosen.map((i) => ({ itemId: i.id, harness }));
    if (!quiet) setStep({ kind: "working", on });
    setBusy(true);
    try {
      const preview = await bulk.preview(turns, on);
      if (needsNoQuestion(preview, chosen.length) && asked) {
        setBusy(false);
        await apply(turns, on, preview);
        return;
      }
      setStep({ kind: "confirm", on, turns, preview });
    } catch (error) {
      const failure = error as { kind?: string; message?: string };
      setStep({ kind: "failed", reason: copy.bulk.planFailed(failure.message ?? String(error)) });
    } finally {
      setBusy(false);
    }
  };

  const press = () => {
    if (busy) return;
    if (open) return close(false);
    if (state === "mixed") return setStep({ kind: "choose" });
    // A small group all one way changes at once: the switch says what it does.
    void start(items, state !== "on", !asks, !asks);
  };

  return (
    <div className="setup-gs-wrap">
      <button
        ref={switchRef}
        type="button"
        role="switch"
        aria-checked={state === "mixed" ? "mixed" : state === "on"}
        aria-haspopup={asks ? "dialog" : undefined}
        aria-expanded={asks ? open : undefined}
        aria-busy={busy || undefined}
        aria-label={copy.bulk.groupLabel(items.length, group, tool, onItems.length)}
        className={`setup-gs is-${state}${busy ? " is-busy" : ""}`}
        onClick={press}
      >
        <span className="setup-gs-track" aria-hidden="true">
          <span className="setup-gs-thumb" />
        </span>
        <span className="setup-gs-text">{copy.setup.groupCount(onItems.length, items.length)}</span>
      </button>
      {open && (
        <div ref={popRef} className="setup-gs-pop" role="dialog" aria-label={copy.bulk.groupDialog(group, tool)}>
          {step.kind === "choose" && (
            <>
              <p>{copy.bulk.mixed(group, tool, bulk.where, onItems.length, offItems.length)}</p>
              <div className="bulk-actions">
                <button type="button" className="btn btn-sm btn-on" onClick={() => void start(offItems, true, true)}>
                  {copy.bulk.turnOnOthers(offItems.length)}
                </button>
                <button type="button" className="btn btn-sm" onClick={() => void start(onItems, false, true)}>
                  {copy.bulk.turnOffAll(onItems.length)}
                </button>
              </div>
            </>
          )}
          {step.kind === "working" && (
            <p role="status" className="muted">
              {copy.bulk.working}
            </p>
          )}
          {step.kind === "confirm" && <BulkConfirm preview={step.preview} on={step.on} where={bulk.where} busy={busy} onConfirm={() => void apply(step.turns, step.on, step.preview)} onCancel={() => close()} />}
          {step.kind === "failed" && (
            <>
              <p role="alert">{step.reason}</p>
              <div className="bulk-actions">
                <button type="button" className="btn btn-sm btn-quiet" onClick={() => close()}>
                  {copy.modal.close}
                </button>
              </div>
            </>
          )}
        </div>
      )}
    </div>
  );
}
