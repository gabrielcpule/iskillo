import { useEffect, useLayoutEffect, useRef, useState, type FocusEvent, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { createPortal } from "react-dom";
import type { BulkPreview, InventoryItem, SkillTurn } from "../bridge/core";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { BulkConfirm, needsNoQuestion, sharedInstead, type BulkTurn } from "./BulkConfirm";

/** Groups bigger than this ask first, with the count, even when all on or all off. */
const ASK_OVER = 5;
/** The popover's width and its distance from the window's edges. */
const POP_WIDTH = 300;
const MARGIN = 8;

type Step =
  | { kind: "closed" }
  | { kind: "choose" }
  | { kind: "working"; on: boolean }
  | { kind: "confirm"; on: boolean; turns: SkillTurn[]; preview: BulkPreview }
  | { kind: "failed"; reason: string };

/**
 * A group row's control for one AI tool: every skill shown in the group that
 * can be switched there (filters apply; skills managed elsewhere and ones the
 * AI tool can't set here aren't counted). It looks like a switch, on, off or
 * mixed, and is a toggle button (pressed, not pressed or mixed) that may open
 * a question. A group of five or fewer that's all on or all off changes at
 * once; a bigger one asks first with the count, and a mixed one asks which
 * way ("Turn on the other 3" / "Turn off the 4 that are on"). It also asks
 * whenever the core says some can't change, others not picked change too, or
 * a file shared through git is written. The question opens over the page,
 * kept inside the window, and closes when focus leaves it.
 */
export function GroupSwitch({ group, harness, items, bulk }: { group: string; harness: HarnessId; items: InventoryItem[]; bulk: BulkTurn }) {
  const [step, setStep] = useState<Step>({ kind: "closed" });
  const [busy, setBusy] = useState(false);
  const [place, setPlace] = useState<{ top: number; left: number; maxHeight: number } | null>(null);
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

  // Under the switch, or over it when there's more room there; always inside
  // the window, scrolling within itself if the window is that short.
  useLayoutEffect(() => {
    if (!open) return;
    const placeIt = () => {
      const anchor = switchRef.current?.getBoundingClientRect();
      const pop = popRef.current;
      if (!anchor || !pop) return;
      const height = pop.scrollHeight;
      const below = window.innerHeight - anchor.bottom - 6 - MARGIN;
      const above = anchor.top - 6 - MARGIN;
      const maxHeight = window.innerHeight - 2 * MARGIN;
      const top =
        height <= below ? anchor.bottom + 6 : height <= above ? anchor.top - 6 - height : Math.max(MARGIN, window.innerHeight - MARGIN - Math.min(height, maxHeight));
      const left = Math.min(Math.max(MARGIN, anchor.left - 8), window.innerWidth - MARGIN - Math.min(POP_WIDTH, window.innerWidth - 2 * MARGIN));
      setPlace((now) => (now && now.top === top && now.left === left && now.maxHeight === maxHeight ? now : { top, left, maxHeight }));
    };
    placeIt();
    window.addEventListener("resize", placeIt);
    window.addEventListener("scroll", placeIt, true);
    return () => {
      window.removeEventListener("resize", placeIt);
      window.removeEventListener("scroll", placeIt, true);
    };
  }, [open, step]);

  // Focus moves into the popover each time it shows something new to act on.
  useEffect(() => {
    if (step.kind === "choose" || step.kind === "confirm" || step.kind === "failed") popRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
  }, [step]);

  /**
   * The popover sits at the end of the page, away from the group control in
   * Tab order: Tab past its last control, or Shift+Tab before its first,
   * closes it and goes back to the group control.
   */
  const onPopKey = (event: ReactKeyboardEvent<HTMLDivElement>) => {
    if (event.key !== "Tab") return;
    const controls = [...(popRef.current?.querySelectorAll<HTMLElement>("button, a[href], input, select") ?? [])];
    const edge = event.shiftKey ? controls[0] : controls[controls.length - 1];
    if (!edge || document.activeElement === edge) {
      event.preventDefault();
      close();
    }
  };

  /** Focus went somewhere outside the switch and its popover: the question goes. */
  const onFocusOut = (event: FocusEvent) => {
    const to = event.relatedTarget as Node | null;
    if (!to || popRef.current?.contains(to) || switchRef.current?.contains(to)) return;
    setStep({ kind: "closed" });
  };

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
   * Works out turning `turns` on or off. When the person already saw what
   * it does (`asked`, for `count` skills) and it's exactly that, makes it at
   * once; otherwise asks with the core's count. A small group's own press
   * (`quiet`) shows nothing until there's something to ask.
   */
  const start = async (turns: SkillTurn[], on: boolean, asked: boolean, quiet = false) => {
    if (!quiet) setStep({ kind: "working", on });
    setBusy(true);
    try {
      const preview = await bulk.preview(turns, on);
      if (asked && needsNoQuestion(preview, turns.length)) {
        setBusy(false);
        await apply(turns, on, preview);
        return;
      }
      setStep({ kind: "confirm", on, turns, preview });
    } catch (error) {
      const failure = error as { message?: string };
      setStep({ kind: "failed", reason: copy.bulk.planFailed(failure.message ?? String(error)) });
    } finally {
      setBusy(false);
    }
  };
  const turnsOf = (chosen: InventoryItem[]) => chosen.map((i) => ({ itemId: i.id, harness }));

  const press = () => {
    if (busy) return;
    if (open) return close(false);
    if (state === "mixed") return setStep({ kind: "choose" });
    // A small group all one way changes at once: the switch says what it does.
    void start(turnsOf(items), state !== "on", !asks, !asks);
  };

  const shared = step.kind === "confirm" ? sharedInstead(step.turns, step.preview) : null;
  const popover = open && (
    <div
      ref={popRef}
      className="setup-gs-pop"
      role="dialog"
      aria-label={copy.bulk.groupDialog(group, tool)}
      style={place ? { top: place.top, left: place.left, maxHeight: place.maxHeight } : { top: 0, left: 0, opacity: 0 }}
      onBlur={onFocusOut}
      onKeyDown={onPopKey}
    >
      {step.kind === "choose" && (
        <>
          <p>{copy.bulk.mixed(group, tool, bulk.where, onItems.length, offItems.length)}</p>
          <div className="bulk-actions">
            <button type="button" className="btn btn-sm btn-on" onClick={() => void start(turnsOf(offItems), true, true)}>
              {copy.bulk.turnOnOthers(offItems.length)}
            </button>
            <button type="button" className="btn btn-sm" onClick={() => void start(turnsOf(onItems), false, true)}>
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
      {step.kind === "confirm" && (
        <BulkConfirm
          preview={step.preview}
          on={step.on}
          where={bulk.where}
          busy={busy}
          onConfirm={() => void apply(step.turns, step.on, step.preview)}
          onCancel={() => close()}
          onShared={shared ? () => void start(shared, step.on, false) : undefined}
        />
      )}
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
  );

  return (
    <>
      <button
        ref={switchRef}
        type="button"
        aria-pressed={state === "mixed" ? "mixed" : state === "on"}
        aria-haspopup={asks ? "dialog" : undefined}
        aria-expanded={asks ? open : undefined}
        aria-busy={busy || undefined}
        aria-label={copy.bulk.groupLabel(items.length, group, tool, onItems.length)}
        className={`setup-gs is-${state}${busy ? " is-busy" : ""}`}
        onClick={press}
        onBlur={open ? onFocusOut : undefined}
      >
        <span className="setup-gs-track" aria-hidden="true">
          <span className="setup-gs-thumb" />
        </span>
        <span className="setup-gs-text">{copy.setup.groupCount(onItems.length, items.length)}</span>
      </button>
      {popover && createPortal(popover, document.body)}
    </>
  );
}
