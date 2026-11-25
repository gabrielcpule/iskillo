import { useEffect, useId, useRef, useState } from "react";
import { explainCheck, explainHarness, savedExplainHarness } from "../../bridge/core";
import type { ExplainFailure, Explanation } from "../../bridge/safety";
import { SparkIcon } from "../../components/SparkIcon";
import { copy } from "../../copy";
import type { HarnessId } from "../../harness";
import { hrefFor } from "../../routes";

type State =
  | { s: "looking" }
  | { s: "ready"; harness: HarnessId; cancelled: boolean }
  | { s: "running"; harness: HarnessId }
  | { s: "done"; explanation: Explanation }
  | { s: "failed"; failure: ExplainFailure; harness: HarnessId | null };

/**
 * Explain this: a second opinion on the checked copy from the user's own AI
 * tool, run read-only with no tools, after a usage notice. Its answer is
 * display-only text in this card, apart from the Findings, which it never
 * changes.
 */
export function SecondOpinion({ checkId, onCheckAgain }: { checkId: string; onCheckAgain: () => void }) {
  const e = copy.explain;
  const headingId = useId();
  const noticeId = useId();
  const [state, setState] = useState<State>({ s: "looking" });
  // The AI tool chosen in Settings, if any (null: the first one found).
  const [chosen, setChosen] = useState<HarnessId | null>(null);
  // Which run is current: a cancelled or superseded run's answer is ignored.
  const run = useRef(0);
  // Focus follows the user's own actions only, never the first load.
  const moveFocus = useRef(false);
  const focusTarget = useRef<HTMLElement | null>(null);
  const setFocusTarget = (el: HTMLElement | null) => {
    focusTarget.current = el;
  };

  const look = () => {
    const mine = ++run.current;
    setState({ s: "looking" });
    savedExplainHarness()
      .then((saved) => {
        if (mine === run.current) setChosen(saved);
        return explainHarness(saved);
      })
      .then(
        (harness) => mine === run.current && setState({ s: "ready", harness, cancelled: false }),
        (failure: ExplainFailure) => mine === run.current && setState({ s: "failed", failure, harness: null }),
      );
  };

  useEffect(() => {
    look();
    return () => {
      run.current++;
    };
    // Looks once per check; `look` only reads refs and setters.
  }, [checkId]);

  useEffect(() => {
    if (!moveFocus.current || state.s === "looking") return;
    focusTarget.current?.focus();
    if (state.s !== "running") moveFocus.current = false;
  }, [state]);

  const explain = (harness: HarnessId) => {
    const mine = ++run.current;
    moveFocus.current = true;
    setState({ s: "running", harness });
    explainCheck(checkId, harness).then(
      (explanation) => mine === run.current && setState({ s: "done", explanation }),
      (failure: ExplainFailure) => mine === run.current && setState({ s: "failed", failure, harness }),
    );
  };

  const cancel = (harness: HarnessId) => {
    run.current++;
    moveFocus.current = true;
    setState({ s: "ready", harness, cancelled: true });
  };

  return (
    <section className="card explain" aria-labelledby={headingId}>
      <h2 id={headingId}>{e.heading}</h2>

      {state.s === "looking" && <p className="muted explain-intro">{e.introLooking}</p>}

      {state.s === "ready" && (
        <>
          {state.cancelled && <p className="explain-cancelled">{e.cancelled}</p>}
          <p className="muted explain-intro">{e.intro(copy.harness[state.harness])}</p>
          <p className="explain-notice" id={noticeId}>
            {e.notice(copy.harness[state.harness])}
          </p>
          <button
            type="button"
            className="btn explain-run"
            aria-describedby={noticeId}
            ref={setFocusTarget}
            onClick={() => explain(state.harness)}
          >
            <SparkIcon /> {e.run}
          </button>
        </>
      )}

      {state.s === "running" && (
        <>
          <p className="explain-running" role="status">
            <span className="spinner" aria-hidden="true" />
            <span>{e.running(copy.harness[state.harness])}</span>
          </p>
          <button type="button" className="btn btn-sm" ref={setFocusTarget} onClick={() => cancel(state.harness)}>
            {e.cancel}
          </button>
        </>
      )}

      {state.s === "done" && (
        <div className="explain-done">
          <h3 tabIndex={-1} ref={setFocusTarget}>
            {e.resultHeading(copy.harness[state.explanation.harness])}
          </h3>
          <div className="explain-text">
            {paragraphs(state.explanation.text).map((p, i) => (
              <p key={i}>{p}</p>
            ))}
          </div>
          <p className="explain-note">{e.resultNote(copy.harness[state.explanation.harness])}</p>
          <button type="button" className="btn btn-sm explain-run" onClick={() => explain(state.explanation.harness)}>
            <SparkIcon /> {e.again}
          </button>
        </div>
      )}

      {state.s === "failed" && (
        <Failure
          failure={state.failure}
          harness={state.harness}
          chosenInSettings={chosen !== null}
          headingRef={setFocusTarget}
          onRetry={state.harness ? () => explain(state.harness!) : look}
          onLookAgain={() => {
            moveFocus.current = true;
            look();
          }}
          onCheckAgain={onCheckAgain}
        />
      )}
    </section>
  );
}

/** The answer's paragraphs, split at blank lines; single line breaks stay within a paragraph. */
function paragraphs(text: string): string[] {
  return text
    .split(/\n\s*\n/)
    .map((p) => p.trim())
    .filter(Boolean);
}

function Failure({
  failure,
  harness,
  chosenInSettings,
  headingRef,
  onRetry,
  onLookAgain,
  onCheckAgain,
}: {
  failure: ExplainFailure;
  harness: HarnessId | null;
  chosenInSettings: boolean;
  headingRef: (el: HTMLElement | null) => void;
  onRetry: () => void;
  onLookAgain: () => void;
  onCheckAgain: () => void;
}) {
  const e = copy.explain;
  const tool = (id: HarnessId | null) => (id ? copy.harness[id] : "");
  const button = (label: string, onClick: () => void) => (
    <button type="button" className="btn btn-sm" onClick={onClick}>
      {label}
    </button>
  );

  let title: string;
  let body: string;
  let detail: string | null = null;
  let action;
  switch (failure.kind) {
    case "no-harness":
      [title, body, action] = [e.noHarnessTitle, e.noHarnessBody, button(e.lookAgain, onLookAgain)];
      break;
    case "unavailable":
      [title, body, action] = chosenInSettings
        ? [
            e.unavailableTitle(tool(failure.harness)),
            e.unavailableChosenBody,
            <a className="btn btn-sm" href={hrefFor("settings")}>
              {e.openSettings}
            </a>,
          ]
        : [e.unavailableTitle(tool(failure.harness)), e.unavailableBody, button(e.lookAgain, onLookAgain)];
      break;
    case "not-offered":
      [title, body, action] = [e.notOfferedTitle(tool(failure.harness)), e.notOfferedBody, button(e.lookAgain, onLookAgain)];
      break;
    case "timed-out":
      [title, body, action] = [e.timedOutTitle(tool(failure.harness)), e.timedOutBody, button(e.tryAgain, onRetry)];
      break;
    case "failed":
      [title, body, detail, action] = [e.failedTitle(tool(failure.harness)), e.failedBody, failure.message, button(e.tryAgain, onRetry)];
      break;
    case "unknown-check":
      [title, body, action] = [e.unknownCheckTitle, e.unknownCheckBody, button(e.checkAgain, onCheckAgain)];
      break;
    case "desktop-only":
      [title, body, action] = [e.desktopOnlyTitle, e.desktopOnlyBody, null];
      break;
    default:
      [title, body, detail, action] = [e.otherTitle, e.failedBody, failure.message, button(harness ? e.tryAgain : e.lookAgain, onRetry)];
  }

  return (
    <div className="explain-failure" role="alert">
      <h3 tabIndex={-1} ref={headingRef}>
        {title}
      </h3>
      <p>{body}</p>
      {detail && <p className="muted mono explain-detail">{detail}</p>}
      {action}
    </div>
  );
}
