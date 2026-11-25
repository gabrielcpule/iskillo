import { useEffect, useState } from "react";
import type { PageProps } from "../App";
import { checkSource } from "../bridge/core";
import type { CheckFailure, CheckResult } from "../bridge/safety";
import { copy } from "../copy";
import { hrefFor, hrefForCheck } from "../routes";
import { PageFrame } from "../shell/PageFrame";
import { SafetyReportView } from "./safety/SafetyReportView";

type State = { state: "no-link" } | { state: "checking" } | { state: "failed"; failure: CheckFailure } | { state: "done"; result: CheckResult };

// One request per link and attempt, so React's development double-mount
// doesn't fetch the same repository twice.
const inFlight = new Map<string, Promise<CheckResult>>();

function runCheck(link: string, attempt: number): Promise<CheckResult> {
  const key = `${attempt}\u0000${link}`;
  let request = inFlight.get(key);
  if (!request) {
    request = checkSource(link);
    inFlight.set(key, request);
    const forget = () => inFlight.delete(key);
    request.then(forget, forget);
  }
  return request;
}

let attempts = 0;

/**
 * The Safety Check for one GitHub link (`#/check?link=…`): checking, a
 * failure with a way on, or the verdict-first report.
 */
export function SafetyCheckPage({ params }: PageProps) {
  const link = (params.get("link") ?? "").trim();
  const [attempt, setAttempt] = useState(() => ++attempts);
  const [state, setState] = useState<State>(link ? { state: "checking" } : { state: "no-link" });

  useEffect(() => {
    if (!link) return;
    let live = true;
    setState({ state: "checking" });
    runCheck(link, attempt).then(
      (result) => live && setState({ state: "done", result }),
      (failure: CheckFailure) => live && setState({ state: "failed", failure }),
    );
    return () => {
      live = false;
    };
  }, [link, attempt]);

  const crumbs = (
    <nav className="crumbs" aria-label={copy.safety.crumbLabel}>
      <a href={hrefFor("add")}>{copy.nav.add}</a>
      <span aria-hidden="true">/</span>
      <span>{copy.safety.crumb}</span>
    </nav>
  );

  if (state.state === "done") {
    return <SafetyReportView result={state.result} crumbs={crumbs} onCheckAgain={() => setAttempt(++attempts)} />;
  }

  return (
    <PageFrame title={copy.safety.pageTitle} crumbs={crumbs}>
      {state.state === "no-link" && (
        <div className="empty-state">
          <p className="empty-state-title">{copy.safety.noLinkTitle}</p>
          <p className="muted">{copy.safety.noLinkBody}</p>
          <p>
            <a href={hrefFor("add")}>{copy.safety.noLinkAction}</a>
          </p>
        </div>
      )}
      {state.state === "checking" && (
        <div className="check-progress" role="status">
          <span className="spinner" aria-hidden="true" />
          <div>
            <p className="check-progress-title">{copy.safety.checking(copy.safety.displayLink(link))}</p>
            <p className="muted">{copy.safety.checkingBody}</p>
          </div>
        </div>
      )}
      {state.state === "failed" && <Failure failure={state.failure} link={link} onRetry={() => setAttempt(++attempts)} />}
    </PageFrame>
  );
}

/** A failed check, worded for its kind, with the most useful next step. */
function Failure({ failure, link, onRetry }: { failure: CheckFailure; link: string; onRetry: () => void }) {
  const f = copy.safety.failure;
  const tryAnother = (
    <a className="btn" href={hrefFor("add", { link })}>
      {f.tryAnother}
    </a>
  );
  const retry = (
    <button type="button" className="btn btn-primary" onClick={onRetry}>
      {f.tryAgain}
    </button>
  );
  const goTo = (target: string, label: string) => (
    <button type="button" className="btn btn-primary" onClick={() => (window.location.hash = hrefForCheck(target))}>
      {label}
    </button>
  );

  let title: string;
  let body: string;
  let detail: string | null = null;
  let actions;
  switch (failure.kind) {
    case "not-a-github-link":
      [title, body, actions] = [f.notGitHubTitle, f.notGitHubBody, tryAnother];
      break;
    case "repository-not-found":
      [title, body, actions] = [f.repoNotFoundTitle(failure.repository), f.repoNotFoundBody, tryAnother];
      break;
    case "reference-not-found":
      title = f.refNotFoundTitle(failure.repository, failure.reference);
      body = f.refNotFoundBody;
      actions = (
        <>
          {tryAnother}
          {goTo(`https://github.com/${failure.repository}`, f.checkDefaultBranch)}
        </>
      );
      break;
    case "folder-not-found": {
      title = f.folderNotFoundTitle(failure.folder);
      body = f.folderNotFoundBody;
      const repo = /^(?:https?:\/\/)?(?:www\.)?github\.com\/([^/]+\/[^/]+)/.exec(link)?.[1];
      actions = (
        <>
          {tryAnother}
          {repo && goTo(`https://github.com/${repo}`, f.checkWholeRepo)}
        </>
      );
      break;
    }
    case "network":
      [title, body, detail] = [f.networkTitle, f.networkBody, failure.message];
      actions = (
        <>
          {tryAnother}
          {retry}
        </>
      );
      break;
    case "desktop-only":
      [title, body, actions] = [f.desktopOnlyTitle, f.desktopOnlyBody, tryAnother];
      break;
    default:
      [title, body, detail] = [f.otherTitle, f.otherBody, failure.message];
      actions = (
        <>
          {tryAnother}
          {retry}
        </>
      );
  }

  return (
    <div className="check-failure" role="alert">
      <h2>{title}</h2>
      <p>{body}</p>
      {detail && <p className="muted mono check-failure-detail">{detail}</p>}
      <div className="check-failure-actions">{actions}</div>
    </div>
  );
}
