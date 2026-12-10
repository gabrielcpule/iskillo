import { useEffect, useId, useRef, useState } from "react";
import { install, listProjects, planInstall, type ActivityEntry, type Project, type Sharing, type Step } from "../bridge/core";
import type { HarnessChoice, InstallChoices, InstallFailure, InstallPlan, InstallTarget } from "../bridge/install";
import type { CheckResult } from "../bridge/safety";
import { HarnessLabel } from "../components/HarnessShape";
import { Modal } from "../components/Modal";
import { copy } from "../copy";
import type { HarnessId } from "../harness";

const EVERYWHERE = "everywhere";

/** The words for why an install wasn't planned or made. */
export function installFailureWords(failure: InstallFailure): string {
  const f = copy.install.failure;
  switch (failure.kind) {
    case "unknown-check":
      return f.unknownCheck;
    case "changed-outside":
      return f.changedOutside(failure.harness ? copy.harness[failure.harness] : failure.file);
    case "changed-since-shown":
      return f.changedSinceShown;
    case "already-installed":
      return f.alreadyInstalled(failure.name, failure.folder);
    case "already-in-harness":
      return f.alreadyInHarness(failure.name, copy.harness[failure.harness], failure.at);
    case "plugin-already-installed":
      return f.pluginAlreadyInstalled(failure.name, failure.at);
    case "choose-a-plugin":
      return f.choosePlugin(failure.plugins);
    case "mcp-not-pinned":
      return f.mcpNotPinned(failure.server, failure.version);
    case "mcp-not-supported": {
      const r = failure.reason;
      const reason = r.kind === "registry" ? f.mcpUnsupported.registry(r.registry) : f.mcpUnsupported[r.kind];
      return f.mcpNotSupported(failure.server, reason);
    }
    case "no-off-switch":
      return f.noOffSwitch(copy.harness[failure.harness]);
    case "cant-load":
      return f.cantLoad(copy.harness[failure.harness]);
    case "no-skill":
      return f.noSkill;
    case "choose-a-skill":
      return f.chooseSkill;
    case "nested-skills":
      return f.nestedSkills(failure.skill, failure.nested);
    case "copy-changed":
      return f.copyChanged;
    case "same-file-everywhere":
      return f.sameFileEverywhere(copy.harness[failure.harness], failure.file);
    case "nothing-picked":
      return f.nothingPicked;
    case "sharing-not-possible":
      return f.sharingNotPossible(copy.harness[failure.harness]);
    case "shared-through-git":
      return f.sharedThroughGit;
    case "would-change-others": {
      const tools = [...new Set(failure.conflicts.map((c) => c.harness))];
      const changes = failure.conflicts.map((c) => f.alsoTurns(c.on, c.skills, copy.harness[c.harness], c.project));
      // Left out, an AI tool that reads the library still has the skill turned off there.
      const canLeaveOut = failure.conflicts.every((c) => failure.targets.some((t) => t.harness === c.harness && t.ticked && (c.on || !t.readsLibrary)));
      return f.wouldChangeOthers(failure.skill, changes, tools.length, canLeaveOut);
    }
    case "claude-code-lists-the-name":
      return f.claudeCodeListsTheName(failure.name, copy.setup.listing[failure.listing].toLowerCase(), failure.file);
    case "desktop-only":
      return f.desktopOnly;
    case "other":
      return f.other(failure.message);
  }
}

/** The picked AI tools in `targets`, with `harness` ticked or unticked. */
function withTicked(targets: InstallTarget[], harness: HarnessId, ticked: boolean): HarnessChoice[] {
  return targets
    .filter((t) => (t.harness === harness ? ticked : t.ticked))
    .map((t) => ({ harness: t.harness, sharing: t.sharing }));
}

/**
 * The Install dialog (variant A, single sheet): Where, then which AI tools
 * get it (each with its sharing choice in a project), then "Turn on right
 * after installing" with the one risk confirmation, then a live "What will
 * happen" that leads with the outcome. "Show steps and files" is the review
 * table. Every choice is planned by the core; installing applies exactly the
 * plan shown.
 */
export function InstallDialog({
  result,
  startOn,
  onClose,
  onInstalled,
  onCheckAgain,
}: {
  result: CheckResult;
  startOn: boolean;
  onClose: () => void;
  onInstalled: (entry: ActivityEntry, plan: InstallPlan) => void;
  onCheckAgain: () => void;
}) {
  const report = result.report;
  const highRisk = report.findings.some((f) => f.severity === "high-risk");
  const highTitles = report.findings.filter((f) => f.severity === "high-risk").map((f) => f.title.replace(/\.$/, ""));
  const [choices, setChoices] = useState<InstallChoices>({ skill: null, plugin: null, mcpServer: null, project: null, harnesses: null, turnOn: startOn && !highRisk, riskAcknowledged: false });
  const [plan, setPlan] = useState<InstallPlan | null>(null);
  // The AI tools to choose from: the last plan's, or a refusal's that leaves the choice open.
  const [knownTargets, setKnownTargets] = useState<InstallTarget[]>([]);
  const [planning, setPlanning] = useState(true);
  const [failure, setFailure] = useState<InstallFailure | null>(null);
  // Why the last try at installing was refused; stays next to the plan made again after it.
  const [refused, setRefused] = useState<InstallFailure | null>(null);
  const [projects, setProjects] = useState<Project[]>([]);
  const [busy, setBusy] = useState(false);
  const [again, setAgain] = useState(0);
  const whereId = useId();
  const skillId = useId();
  const toolsId = useId();
  const turnOnId = useId();
  const turnOnHelpId = useId();
  const ackId = useId();
  const whatId = useId();
  const whatRef = useRef<HTMLHeadingElement>(null);

  useEffect(() => {
    let current = true;
    listProjects().then(
      (found) => current && setProjects(found?.projects ?? []),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, []);

  useEffect(() => {
    let current = true;
    setPlanning(true);
    planInstall(result.id, choices).then(
      (planned) => {
        if (!current) return;
        setPlan(planned);
        setKnownTargets(planned.targets);
        setFailure(null);
        setPlanning(false);
      },
      (error: InstallFailure) => {
        if (!current) return;
        setFailure(error);
        if (error.kind === "would-change-others") setKnownTargets(error.targets);
        setPlanning(false);
      },
    );
    return () => {
      current = false;
    };
  }, [result.id, choices, again]);

  const change = (next: Partial<InstallChoices>) => {
    setRefused(null);
    setChoices((now) => ({ ...now, ...next }));
  };
  // Refused as Just me: there's no plan for this project, so the targets are another plan's. Claude Code, the one with a Just me, was asked for it.
  const refusedJustMe = failure?.kind === "shared-through-git";
  const asked = choices.harnesses ?? (refusedJustMe ? [{ harness: "claude" as const, sharing: "justMe" as const }] : null);
  // Ticks and sharing follow what was picked here, even before (or without) a plan for it.
  const targets = knownTargets.map((t) => {
    if (!asked) return t;
    const picked = asked.find((h) => h.harness === t.harness);
    const sharingChoices: Sharing[] = refusedJustMe && t.harness === "claude" ? ["justMe", "sharedViaGit"] : t.sharingChoices;
    return { ...t, ticked: picked !== undefined, sharing: picked?.sharing ?? t.sharing, sharingChoices };
  });
  const shareInstead = () => {
    // The button goes away with the refusal: focus stays by what it explains.
    whatRef.current?.focus();
    change({ harnesses: (asked ?? []).map((h) => (h.harness === "claude" ? { ...h, sharing: "sharedViaGit" } : h)) });
  };
  const project = projects.find((p) => p.folder.path === choices.project) ?? null;
  const projectName = project?.name ?? null;
  const skills = report.inventory.skills;
  const name = plan?.skill ?? skills.find((s) => s.path === choices.skill)?.name ?? (skills[0]?.name || report.source.repository);
  const ready = plan !== null && failure === null && !planning;
  // What it is: the plan says; before one, what the check found.
  const kind = plan?.kind ?? (report.inventory.plugins.length > 0 ? "plugin" : "skill");
  const link = copy.safety.displayLink(report.source.link);
  const lede = kind === "mcpServer" ? copy.install.ledeFor.mcpServer(link, plan?.version ?? null) : copy.install.ledeFor[kind](link);
  const turnedOn = plan?.choices.turnOn ?? choices.turnOn;

  const onInstall = async () => {
    if (!plan || busy) return;
    setBusy(true);
    try {
      const entry = await install(result.id, plan);
      onInstalled(entry, plan);
    } catch (error) {
      // Say why, and show the plan as it is now.
      setRefused(error as InstallFailure);
      setBusy(false);
      setAgain((n) => n + 1);
    }
  };

  return (
    <Modal
      title={copy.install.title(name)}
      onClose={onClose}
      size="wide"
      actions={
        <>
          <button type="button" className="btn btn-quiet" onClick={onClose}>
            {copy.install.cancel}
          </button>
          <button type="button" className={`btn ${turnedOn && highRisk ? "btn-danger" : "btn-primary"}`} disabled={!ready || busy} onClick={() => void onInstall()}>
            {busy ? copy.install.installing : turnedOn ? copy.install.installOn : copy.install.installOff}
          </button>
        </>
      }
    >
      <div className="install">
        <p className="install-lede">
          {lede}
          <code title={report.source.commit}>{report.source.commit.slice(0, 7)}</code>.
          {kind === "mcpServer" && plan && <> {copy.install.mcpNotChecked(plan.version != null)}</>}
        </p>

        <section className="install-sec install-where">
          <label className="install-h" htmlFor={whereId}>
            {copy.install.where}
          </label>
          <select
            id={whereId}
            className="select"
            value={choices.project ?? EVERYWHERE}
            onChange={(e) => change({ project: e.target.value === EVERYWHERE ? null : e.target.value, harnesses: null })}
          >
            <option value={EVERYWHERE}>{copy.install.everywhere}</option>
            {projects.length > 0 && (
              <optgroup label={copy.install.onlyInOneProject}>
                {projects.map((p) => (
                  <option key={p.folder.path} value={p.folder.path}>
                    {p.name}
                  </option>
                ))}
              </optgroup>
            )}
          </select>
          {skills.length > 1 && (
            <>
              <label className="install-h" htmlFor={skillId}>
                {copy.install.whichSkill}
              </label>
              <select id={skillId} className="select" value={choices.skill ?? ""} onChange={(e) => change({ skill: e.target.value || null })}>
                <option value="" disabled>
                  {copy.install.failure.chooseSkill}
                </option>
                {skills.map((s) => (
                  <option key={s.path} value={s.path}>
                    {skills.some((other) => other !== s && other.name === s.name) ? copy.install.skillAt(s.name, s.path) : s.name}
                  </option>
                ))}
              </select>
            </>
          )}
        </section>

        <section className="install-sec" aria-labelledby={toolsId}>
          <h3 id={toolsId} className="install-h">
            {copy.install.whichTools}
          </h3>
          <ul className="install-targets">
            {targets.map((t) => (
              <Target
                key={t.harness}
                target={t}
                project={choices.project ? projectName ?? "" : null}
                onTick={(ticked) => change({ harnesses: withTicked(targets, t.harness, ticked) })}
                onShare={(sharing) => change({ harnesses: targets.filter((x) => x.ticked).map((x) => ({ harness: x.harness, sharing: x.harness === t.harness ? sharing : x.sharing })) })}
              />
            ))}
          </ul>
        </section>

        <section className={`install-sec install-turnon${highRisk ? " is-risky" : ""}`}>
          <div className="install-turnon-row">
            <div>
              <span id={turnOnId} className="install-h">
                {copy.install.turnOn}
              </span>
              <p id={turnOnHelpId} className="install-why">
                {highRisk ? copy.install.turnOnRisky : copy.install.turnOnHelp}
              </p>
            </div>
            <button
              type="button"
              role="switch"
              className="switch"
              aria-checked={choices.turnOn}
              aria-labelledby={turnOnId}
              aria-describedby={turnOnHelpId}
              disabled={highRisk && !choices.riskAcknowledged}
              onClick={() => change({ turnOn: !choices.turnOn })}
            >
              <span className="switch-track">
                <span className="switch-thumb" />
              </span>
            </button>
          </div>
          {highRisk && (
            <label className="install-ack" htmlFor={ackId}>
              <input
                id={ackId}
                type="checkbox"
                className="check"
                checked={choices.riskAcknowledged}
                onChange={(e) => change({ riskAcknowledged: e.target.checked, turnOn: e.target.checked ? choices.turnOn : false })}
              />
              <span>{copy.install.riskAck(highTitles)}</span>
            </label>
          )}
        </section>

        <section className="install-sec install-what" aria-labelledby={whatId}>
          <h3 id={whatId} ref={whatRef} tabIndex={-1} className="install-h">
            {copy.install.whatHappens}
          </h3>
          {refused && !(failure && failure.kind === refused.kind) && (
            <div className="install-problem" role="alert">
              <p>{installFailureWords(refused)}</p>
            </div>
          )}
          <div aria-live="polite">
            {failure ? (
              <div className="install-problem" role="alert">
                <p>{installFailureWords(failure)}</p>
                {(failure.kind === "unknown-check" || failure.kind === "copy-changed") && (
                  <button type="button" className="btn btn-sm" onClick={onCheckAgain}>
                    {copy.install.failure.checkAgain}
                  </button>
                )}
                {refusedJustMe && (
                  <button type="button" className="btn btn-sm" onClick={shareInstead}>
                    {copy.install.failure.shareInstead}
                  </button>
                )}
              </div>
            ) : plan ? (
              <Outcome plan={plan} />
            ) : (
              <p className="muted">{copy.install.planning}</p>
            )}
          </div>
          <p className="install-guarantee">{report.verdict.install_note}</p>
          {plan && !failure && <Review plan={plan} />}
        </section>
      </div>
    </Modal>
  );
}

function Target({ target: t, project, onTick, onShare }: { target: InstallTarget; project: string | null; onTick: (ticked: boolean) => void; onShare: (sharing: Sharing) => void }) {
  const id = useId();
  const tool = copy.harness[t.harness];
  const notes: string[] = [];
  const pinned = t.notes.includes("pinnedThere");
  if (pinned) notes.push(copy.install.notePinnedThere(tool));
  else if (!t.ticked && t.readsLibrary && !(project !== null && t.notes.includes("everywhereOnly"))) notes.push(copy.install.noteTurnedOffThere(tool));
  if (t.notes.includes("everywhereOnly")) notes.push(copy.install.noteEverywhereOnly(project ?? ""));
  if (t.notes.includes("noJustMe")) notes.push(copy.install.noteNoJustMe);
  if (t.notes.includes("cantLoad")) notes.push(copy.install.noteCantLoad(tool));
  if (t.notes.includes("noOffSwitch")) notes.push(copy.install.noteNoOffSwitch(tool));
  return (
    <li className="install-target">
      <div className="install-target-row">
        <input id={id} type="checkbox" className="check" checked={t.ticked} disabled={pinned} onChange={(e) => onTick(e.target.checked)} aria-describedby={notes.length ? `${id}-why` : undefined} />
        <label htmlFor={id} className="install-target-name">
          <HarnessLabel id={t.harness} />
        </label>
      </div>
      {notes.length > 0 && (
        <div id={`${id}-why`}>
          {notes.map((n) => (
            <p key={n} className="install-why install-why-in">
              {n}
            </p>
          ))}
        </div>
      )}
      {t.ticked && t.sharingChoices.length > 1 && (
        <fieldset className="install-share">
          <legend className="sr-only">{copy.install.sharingLegend(tool)}</legend>
          {t.sharingChoices.map((s) => (
            <label key={s} className={`install-seg${t.sharing === s ? " is-on" : ""}`}>
              <input type="radio" name={`${id}-share`} checked={t.sharing === s} onChange={() => onShare(s)} />
              {s === "justMe" ? copy.install.justMe : copy.install.sharedViaGit}
            </label>
          ))}
          {t.sharing === "sharedViaGit" && <p className="install-why install-warn">{copy.install.sharedWarn}</p>}
        </fieldset>
      )}
    </li>
  );
}

/** "What will happen", outcome first. */
function Outcome({ plan }: { plan: InstallPlan }) {
  const o = plan.outcome;
  const w = copy.install.outcome;
  const names = (ids: HarnessId[]) => ids.map((h) => copy.harness[h]);
  const lines: string[] = [];
  if (o.getsIt.length > 0) lines.push(w.getsIt(o.project, names(o.getsIt), o.getsIt.length === 3));
  if (o.everywhereIn.length > 0) lines.push(w.everywhereIn(names(o.everywhereIn)));
  lines.push(o.startsOn ? w.startsOn : o.keptOffForRisk ? w.keptOffForRisk : w.staysOff);
  if (o.turnedOffIn.length > 0) lines.push(w.turnedOff(names(o.turnedOffIn)));
  if (o.sharedSettings > 0) lines.push(w.shared(o.sharedSettings));
  else if (o.project) lines.push(w.nothingShared);
  const variables = (plan.needsSetup ?? []).map((n) => n.variable);
  if (variables.length > 0) lines.push(copy.install.needsSetup(variables, names(o.getsIt)));
  return (
    <ul className="install-outcome">
      {lines.map((line) => (
        <li key={line}>{line}</li>
      ))}
    </ul>
  );
}

function projectOf(step: Step): string | null {
  const path = step.project?.path;
  return path ? (path.split(/[\\/]/).filter(Boolean).pop() ?? path) : null;
}

/** "Show steps and files": the review table, rendered from the core's plan. */
function Review({ plan }: { plan: InstallPlan }) {
  const steps = plan.plan.steps;
  const folders = new Set((plan.plan.folders ?? []).filter((f) => f.kind === "addFolder").map((f) => f.at.path));
  const project = plan.outcome.project;
  const words = (step: Step): string => {
    const s = copy.install.stepWords;
    switch (step.change.kind) {
      case "addToLibrary":
        return s.addToLibrary(step.change.item, folders.has(step.file.path));
      case "link":
        return s.link;
      case "turnOff":
        return s.turnOffEverywhere(project);
      case "turnOn":
        return s.turnOn(projectOf(step));
      case "addItem":
        return s.addItem(step.change.item, folders.has(step.file.path));
      default:
        return step.change.kind;
    }
  };
  const library = steps.filter((s) => s.harness === null);
  const ticked = plan.targets.filter((t) => t.ticked).map((t) => t.harness);
  const tools = plan.targets.map((t) => t.harness);
  const groups = tools
    .map((h) => ({ h, rows: steps.filter((s) => s.harness === h) }))
    .filter((g) => g.rows.length > 0 || ticked.includes(g.h));
  const fileCount = new Set(steps.map((s) => s.file.path)).size;
  const who = (step: Step) => (step.sharing === "sharedViaGit" ? copy.install.sharedViaGit : copy.install.justMe);
  const c = copy.install.columns;
  return (
    <details className="install-files">
      <summary>{copy.install.showSteps(fileCount)}</summary>
      <div className="table-scroll">
        <table className="install-review">
          <caption className="sr-only">{copy.install.reviewCaption}</caption>
          <thead>
            <tr>
              <th scope="col">{c.tool}</th>
              <th scope="col">{c.change}</th>
              <th scope="col">{c.file}</th>
              <th scope="col">{c.who}</th>
            </tr>
          </thead>
          <tbody>
            {library.map((step, i) => (
              <tr key={`library-${i}`}>
                <th scope="row">{copy.install.library}</th>
                <td>{words(step)}</td>
                <td>
                  <code>{step.file.shown}</code>
                </td>
                <td>{who(step)}</td>
              </tr>
            ))}
          </tbody>
          {groups.map(({ h, rows }) => (
            <tbody key={h}>
              {rows.length === 0 ? (
                <tr>
                  <th scope="row">
                    <HarnessLabel id={h} />
                  </th>
                  <td>{copy.install.usesLibrary}</td>
                  <td className="muted">{copy.install.noFile}</td>
                  <td />
                </tr>
              ) : (
                rows.map((step, i) => (
                  <tr key={`${h}-${i}`}>
                    {i === 0 && (
                      <th scope="rowgroup" rowSpan={rows.length}>
                        <HarnessLabel id={h} />
                      </th>
                    )}
                    <td>{words(step)}</td>
                    <td>
                      <code>{step.file.shown}</code>
                    </td>
                    <td>{who(step)}</td>
                  </tr>
                ))
              )}
            </tbody>
          ))}
        </table>
      </div>
    </details>
  );
}
