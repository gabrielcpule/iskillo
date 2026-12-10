import { useEffect, useRef, useState, type ReactNode } from "react";
import type { ActivityEntry, SetupFinding } from "../bridge/core";
import type { Severity as Level } from "../bridge/safety";
import { undoneWords, useChanges, type ToastMessage } from "../changes";
import { HarnessShape } from "../components/HarnessShape";
import { Modal } from "../components/Modal";
import { Severity } from "../components/Severity";
import { CheckProgress } from "../components/CheckProgress";
import { Body as ToastBody } from "../components/Toast";
import { ToolsTable } from "../components/ToolsTable";
import { copy } from "../copy";
import { coverageWords, findingWords } from "../findingWords";
import type { CheckState } from "../setupCheck";
import type { ToolCounts, Tools } from "../toolFacts";

/** "first-launch" reads, sums up, then walks; "findings" goes straight to the findings left. */
export type WalkthroughMode = "first-launch" | "findings";
type Step = "reading" | "summary" | "walk" | "done";
const LEVELS: readonly Level[] = ["high-risk", "check-this", "minor", "info"];

/**
 * The walkthrough: one finding per screen, each with what fixing it would do
 * and its own Skip. On first launch it opens with what's being read ("Nothing
 * will change") and a summary. It never blocks: closing it at any step leaves
 * what's left on Home. Fixes go through plan, apply and Activity; the toast
 * with Undo is in the dialog, because the page's is out of reach behind it.
 */
export function WalkthroughDialog({ mode, tools, counts, check, onClose }: { mode: WalkthroughMode; tools: Tools; counts: ToolCounts; check: CheckState; onClose: () => void }) {
  const { fixSetup, undo } = useChanges();
  // The findings as they were when the walk began: a fix doesn't move the screens under the user.
  const [findings, setFindings] = useState<SetupFinding[]>(() => (mode === "findings" ? (check.check?.findings ?? []) : []));
  const [step, setStep] = useState<Step>(mode === "findings" ? "walk" : "reading");
  const [index, setIndex] = useState(0);
  const [fixed, setFixed] = useState<ReadonlySet<string>>(new Set());
  const [working, setWorking] = useState(false);
  const [toast, setToast] = useState<ToastMessage | null>(null);
  const body = useRef<HTMLDivElement>(null);
  const toastSeq = useRef(0);
  const madeBy = useRef(new Map<number, string>());

  // The first result is enough: a run after it (the setup changed meanwhile)
  // replaces it when it's done, and never holds the walkthrough back.
  const toolsRead = tools.state !== "loading" && counts.state !== "loading";
  const answered = check.check !== null || check.failed !== null;
  useEffect(() => {
    if (step === "reading" && toolsRead && answered) setStep("summary");
  }, [step, toolsRead, answered]);
  // Until the walk begins, the findings follow the latest result.
  useEffect(() => {
    if (step === "reading" || step === "summary") setFindings(check.check?.findings ?? []);
  }, [step, check.check]);

  // Each screen replaces the dialog's content: focus the dialog, so its new title is read.
  const focusDialog = () => body.current?.closest<HTMLElement>("[role=dialog]")?.focus();
  useEffect(() => focusDialog(), [step, index]);

  const say = (message: { kind: "changed"; entry: ActivityEntry } | { kind: "undone" | "failed"; text: string }) => {
    toastSeq.current += 1;
    setToast({ ...message, id: toastSeq.current } as ToastMessage);
  };
  const next = () => {
    if (index + 1 < findings.length) setIndex(index + 1);
    else setStep("done");
  };
  const fix = async (finding: SetupFinding) => {
    setWorking(true);
    try {
      const entry = await fixSetup(finding.id);
      madeBy.current.set(entry.id, finding.id);
      setFixed((was) => new Set(was).add(finding.id));
      say({ kind: "changed", entry });
      next();
    } catch (error) {
      say({ kind: "failed", text: (error as Error).message });
    } finally {
      setWorking(false);
    }
  };
  const undoFix = async (id: number) => {
    try {
      const entry = await undo(id, false, true);
      const findingId = madeBy.current.get(id);
      setFixed((was) => new Set([...was].filter((f) => f !== findingId)));
      say({ kind: "undone", text: undoneWords(entry.steps) });
    } catch (error) {
      say({ kind: "failed", text: copy.change.undoFailed((error as Error).message) });
    }
    focusDialog();
  };
  const dismissToast = () => {
    setToast(null);
    focusDialog();
  };

  const c = copy.firstLaunch;
  let title: string;
  let content: ReactNode;
  let actions: ReactNode = null;
  if (step === "reading") {
    title = c.readingTitle;
    content = (
      <>
        <p>{c.readingOnly}</p>
        <ul className="walk-reading">
          {readingLines(tools, counts, check).map((line) => (
            <li key={line.key} className={line.done ? "is-done" : undefined}>
              <span className="walk-tick" aria-hidden="true" />
              {line.text}
              <span className="sr-only">, {line.done ? c.done : c.inProgress}</span>
            </li>
          ))}
        </ul>
        {!answered && <CheckProgress check={check} />}
      </>
    );
    actions = (
      <>
        <button type="button" className="btn btn-quiet" onClick={onClose}>
          {c.later}
        </button>
        {toolsRead && !answered && (
          <button type="button" className="btn" onClick={() => setStep("summary")}>
            {c.goOnWhileChecking}
          </button>
        )}
      </>
    );
  } else if (step === "summary") {
    const fixable = findings.filter((f) => f.fix).length;
    title = c.summaryTitle;
    content = (
      <>
        <p id="walk-table">{c.summaryLede}</p>
        {tools.state === "found" && <ToolsTable detection={tools.detection} labelledBy="walk-table" skillCounts={counts.skills} mcpCounts={counts.mcp} pluginCounts={counts.plugins} seenTwice={counts.seenTwice} />}
        {tools.state === "failed" && <p className="tools-failed">{copy.tools.failed(tools.reason)}</p>}
        <p className="muted walk-note">{c.readNothingChanged}</p>
        <div className="walk-callout">
          {!answered ? (
            <>
              <p>{c.checking}</p>
              <CheckProgress check={check} />
              <p className="muted walk-note">{copy.check.progress.background}</p>
            </>
          ) : check.failed !== null ? (
            <p className="tools-failed">{copy.check.failed(check.failed)}</p>
          ) : findings.length === 0 ? (
            <p>{copy.check.nothing}</p>
          ) : (
            <>
              <p className="walk-severities">
                <strong>{c.findings(findings.length)}</strong>
                {LEVELS.map((level) => ({ level, n: findings.filter((f) => f.severity === level).length }))
                  .filter(({ n }) => n > 0)
                  .map(({ level, n }) => (
                    <Severity key={level} level={level}>
                      {c.bySeverity(n, copy.severity[level])}
                    </Severity>
                  ))}
              </p>
              <p>{c.fixable(fixable)}</p>
            </>
          )}
        </div>
        {check.check && (
          <p className="muted walk-note">
            {coverageWords(check.check).count} {coverageWords(check.check).coverage}
          </p>
        )}
      </>
    );
    actions =
      !answered ? (
        <button type="button" className="btn btn-primary" onClick={onClose}>
          {c.goHome}
        </button>
      ) : findings.length === 0 ? (
        <button type="button" className="btn btn-primary" onClick={onClose}>
          {c.goHome}
        </button>
      ) : (
        <>
          <button type="button" className="btn btn-quiet" onClick={onClose}>
            {c.later}
          </button>
          <button type="button" className="btn btn-primary" onClick={() => setStep("walk")}>
            {c.showMe}
          </button>
        </>
      );
  } else if (step === "walk" && findings[index]) {
    const finding = findings[index];
    const words = findingWords(finding);
    title = words.title;
    content = (
      <>
        <p className="walk-progress muted">{c.progress(index + 1, findings.length)}</p>
        <p>
          <Severity level={finding.severity} />
        </p>
        <p>{words.detail}</p>
        {words.secondary.map((line, i) => (
          <p key={i} className="walk-path muted">
            {line}
          </p>
        ))}
        {finding.harnesses.length > 0 && (
          <p className="walk-tools">
            {finding.harnesses.map((harness) => (
              <span key={harness} className="hlabel">
                <HarnessShape id={harness} size={13} />
                {copy.harness[harness]}
              </span>
            ))}
          </p>
        )}
        <div className="walk-callout">
          {words.fix && !fixed.has(finding.id) ? (
            <>
              <p>
                <strong>{copy.check.ifFixed}</strong> {words.fix.outcome}
              </p>
              <details>
                <summary>{copy.check.showSteps}</summary>
                <ul>
                  {words.fix.steps.map((line) => (
                    <li key={line}>{line}</li>
                  ))}
                </ul>
              </details>
              {words.then && (
                <p>
                  <strong>{copy.check.then}</strong> {words.then} {words.fix.first}
                </p>
              )}
            </>
          ) : fixed.has(finding.id) ? (
            <>
              <p>{copy.check.fixedAlready}</p>
              {words.then && (
                <p>
                  <strong>{copy.check.then}</strong> {words.then}
                </p>
              )}
            </>
          ) : (
            <p>
              <strong>{copy.check.whatYouCanDo}</strong> {words.todo}
            </p>
          )}
        </div>
      </>
    );
    actions = (
      <>
        {index > 0 && (
          <button type="button" className="btn btn-quiet walk-back" disabled={working} onClick={() => setIndex(index - 1)}>
            {c.back}
          </button>
        )}
        <button type="button" className="btn" disabled={working} onClick={next}>
          {fixed.has(finding.id) ? c.next : c.skip}
        </button>
        {words.fix && !fixed.has(finding.id) && (
          <button type="button" className="btn btn-primary" disabled={working} onClick={() => void fix(finding)}>
            {words.fix.label}
          </button>
        )}
      </>
    );
  } else {
    title = c.doneTitle;
    content = (
      <>
        <p>{c.doneText(fixed.size, findings.length - fixed.size)}</p>
        <p>{c.doneNote}</p>
      </>
    );
    actions = (
      <button type="button" className="btn btn-primary" onClick={onClose}>
        {c.goHome}
      </button>
    );
  }

  return (
    <Modal title={title} onClose={onClose} actions={actions} size={step === "summary" ? "wide" : "default"}>
      <div ref={body} className="walk">
        {content}
      </div>
      {/* Always present, so what appears in it is announced. */}
      <div aria-live="polite" aria-atomic="true" className="walk-toast">
        {toast && toast.kind !== "failed" && <ToastBody toast={toast} onUndo={(id) => void undoFix(id)} onDismiss={dismissToast} />}
      </div>
      {toast?.kind === "failed" && (
        <div role="alert" className="walk-toast">
          <ToastBody toast={toast} onUndo={() => undefined} onDismiss={dismissToast} />
        </div>
      )}
    </Modal>
  );
}

/** What's being read on first launch, each line done once the core answered. */
function readingLines(tools: Tools, counts: ToolCounts, check: CheckState): { key: string; text: string; done: boolean }[] {
  const c = copy.firstLaunch;
  const lines: { key: string; text: string; done: boolean }[] = [];
  if (tools.state === "found") {
    const installed = tools.detection.harnesses.filter((h) => h.installed);
    for (const h of installed) lines.push({ key: h.harness, text: c.found(copy.harness[h.harness], h.version), done: true });
    if (installed.length === 0) lines.push({ key: "tools", text: c.noTools, done: true });
  } else if (tools.state === "failed") lines.push({ key: "tools", text: copy.tools.failed(tools.reason), done: true });
  else lines.push({ key: "tools", text: c.lookingForTools, done: false });
  if (counts.state === "read") lines.push({ key: "items", text: c.readSkills(counts.totals.skills, counts.totals.mcp), done: true });
  else lines.push({ key: "items", text: c.readingSkills, done: counts.state === "failed" });
  // Done at the first result, even while another run is under way.
  const checked = check.check !== null;
  lines.push({ key: "check", text: checked ? c.checked : c.checking, done: checked });
  return lines;
}
