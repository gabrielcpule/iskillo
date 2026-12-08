import { useEffect, useId, useState, type ReactNode } from "react";
import { inDesktopApp, planInstall } from "../../bridge/core";
import type { CheckResult, Finding, Location, SafetyReport } from "../../bridge/safety";
import { worstSeverity } from "../../bridge/safety";
import { RatingLabel, Severity, SeverityIcon } from "../../components/Severity";
import { copy } from "../../copy";
import { FilesDialog } from "../../dialogs/FilesDialog";
import { InstallDialog } from "../../dialogs/InstallDialog";
import { useChanges } from "../../changes";
import { hrefFor } from "../../routes";
import { PageFrame } from "../../shell/PageFrame";
import { SecondOpinion } from "./SecondOpinion";

/** What the check is about, as people would call it: the plugin, the one skill, or the repository. */
export function itemName(report: SafetyReport): string {
  const { plugins, skills, mcp_servers } = report.inventory;
  if (plugins.length === 1) return plugins[0].name;
  if (plugins.length === 0 && skills.length === 1) return skills[0].name;
  if (plugins.length === 0 && skills.length === 0 && mcp_servers.length === 1) return mcp_servers[0].name;
  const path = report.source.subfolder ?? report.source.repository;
  return path.split("/").pop() || report.source.repository;
}

function kindLabel(report: SafetyReport): string {
  const { plugins, skills, mcp_servers } = report.inventory;
  const k = copy.safety.kind;
  if (plugins.length > 0) return k.plugin;
  if (skills.length === 1) return k.skill;
  if (skills.length > 1) return k.skills;
  if (mcp_servers.length > 0) return k.mcp;
  return k.repository;
}

/** Text with `backtick` spans shown as code. */
function withCode(text: string): ReactNode {
  return text.split("`").map((part, i) => (i % 2 === 1 ? <code key={i}>{part}</code> : part));
}

/** The verdict-first Safety Report: verdict, what it can do, Findings, what's inside, who made it, and a second opinion. */
export function SafetyReportView({ result, crumbs, onCheckAgain }: { result: CheckResult; crumbs: ReactNode; onCheckAgain: () => void }) {
  const { report } = result;
  const [files, setFiles] = useState<{ startAt: string | null } | null>(null);
  const [installing, setInstalling] = useState<{ startOn: boolean } | null>(null);
  const changes = useChanges();
  const name = itemName(report);
  const link = copy.safety.displayLink(report.source.link);
  const shortCommit = report.source.commit.slice(0, 7);
  const highRisk = report.findings.some((f) => f.severity === "high-risk");
  const target = useTargetLine(result.id);
  const openInstall = (startOn: boolean) => setInstalling({ startOn });

  const lede = (
    <>
      {copy.safety.source(kindLabel(report), link)}
      <code className="commit" title={report.source.commit}>
        {shortCommit}
      </code>
      . <strong className="exact-version">{copy.safety.exactVersion}</strong>
    </>
  );

  return (
    <PageFrame title={name} lede={lede} crumbs={crumbs}>
      <div className="report">
        <Verdict report={report} />

        <div className="report-cols">
          <div className="report-main">
            <CanDo report={report} />
            {report.findings.length > 0 && <Findings findings={report.findings} onOpen={(id) => setFiles({ startAt: id })} />}
            <Inside report={report} onViewAll={() => setFiles({ startAt: null })} />
          </div>
          <aside className="report-side">
            <WhoMadeIt report={report} />
            <SecondOpinion checkId={result.id} onCheckAgain={onCheckAgain} />
          </aside>
        </div>
      </div>

      <div className="decision" role="region" aria-label={copy.safety.decisionLabel}>
        <p className="decision-target">
          {target}{" "}
          <button type="button" className="link-button" aria-label={copy.safety.changeLabel} aria-haspopup="dialog" onClick={() => openInstall(!highRisk)}>
            {copy.safety.change}
          </button>
        </p>
        {highRisk ? (
          <>
            <button type="button" className="btn" aria-haspopup="dialog" onClick={() => openInstall(false)}>
              {copy.safety.installOff}
            </button>
            <a className="btn btn-primary" href={hrefFor("add")}>
              {copy.safety.dontInstall}
            </a>
          </>
        ) : (
          <>
            <button type="button" className="btn" aria-haspopup="dialog" onClick={() => openInstall(false)}>
              {copy.safety.installOff}
            </button>
            <button type="button" className="btn btn-primary" aria-haspopup="dialog" onClick={() => openInstall(true)}>
              {copy.safety.installOn}
            </button>
          </>
        )}
      </div>

      {files && <FilesDialog result={result} name={name} startAt={files.startAt} onClose={() => setFiles(null)} />}
      {installing && (
        <InstallDialog
          result={result}
          startOn={installing.startOn}
          onClose={() => setInstalling(null)}
          onCheckAgain={() => {
            setInstalling(null);
            onCheckAgain();
          }}
          onInstalled={(entry, plan) => {
            setInstalling(null);
            changes.installed(entry);
            const project = plan.choices.project;
            const tab = plan.kind === "plugin" ? "plugins" : plan.kind === "mcpServer" ? "mcp" : null;
            window.location.hash = hrefFor("setup", { highlight: plan.itemId, ...(project ? { project } : {}), ...(tab ? { tab } : {}) });
          }}
        />
      )}
    </PageFrame>
  );
}

/**
 * The footer's target line from the core's default plan: "Installs for
 * Claude Code, Codex and OpenCode, everywhere." Until it's planned (or when
 * it can't be, such as for a plugin), the general line.
 */
function useTargetLine(checkId: string): string {
  const [line, setLine] = useState<string>(copy.safety.target);
  useEffect(() => {
    if (!inDesktopApp()) return;
    let current = true;
    planInstall(checkId, { skill: null, project: null, harnesses: null, turnOn: false, riskAcknowledged: false }).then(
      (plan) => current && setLine(copy.install.target(plan.targets.filter((t) => t.ticked).map((t) => copy.harness[t.harness]), null)),
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, [checkId]);
  return line;
}

function Verdict({ report }: { report: SafetyReport }) {
  const worst = worstSeverity(report.findings.map((f) => f.severity));
  const { read, searched, not_checked, unlisted, left_out } = report.coverage;
  const unread = not_checked.length + unlisted;
  const tone = worst === "high-risk" ? "risky" : worst === "check-this" || unread > 0 ? "mixed" : "clean";
  const id = useId();
  return (
    <section className={`verdict verdict-${tone}`} aria-labelledby={id}>
      <div className="verdict-icon" aria-hidden="true">
        {tone === "clean" ? (
          <svg width="30" height="30" viewBox="0 0 28 28">
            <circle cx="14" cy="14" r="13" />
            <path d="m8 14.5 4 4 8-9" fill="none" stroke="#fff" strokeWidth="2.6" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
        ) : (
          <SeverityIcon level={worst!} size={30} />
        )}
      </div>
      <div className="verdict-body">
        <h2 id={id}>{report.verdict.headline}</h2>
        {tone !== "risky" && (
          <p className="verdict-checked">
            {unread > 0 ? copy.safety.checkedPart(read, read + searched + unread, report.checked) : copy.safety.checked(report.checked)}
            {searched > 0 && ` ${copy.safety.searched(searched)}`}
          </p>
        )}
        {unread > 0 && <p className="verdict-checked">{copy.safety.notChecked(not_checked.map((n) => n.file), unread)}</p>}
        {left_out.length > 0 && <p className="verdict-checked">{copy.safety.leftOut(left_out)}</p>}
        <p className="verdict-promise">
          <svg width="16" height="16" viewBox="0 0 16 16" aria-hidden="true">
            <path d="M8 1.5 13.5 3.5v4c0 3.3-2.3 5.9-5.5 7-3.2-1.1-5.5-3.7-5.5-7v-4Z" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinejoin="round" />
            <path d="m5.6 8 1.7 1.7 3.2-3.4" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
          </svg>
          {report.verdict.install_note}
        </p>
      </div>
    </section>
  );
}

function CanDo({ report }: { report: SafetyReport }) {
  const id = useId();
  return (
    <section className="report-section" aria-labelledby={id}>
      <h2 id={id}>{copy.safety.canDoHeading}</h2>
      <ul className="can-do">
        {report.can_do.map((c) => (
          <li key={c.text}>
            <span className="can-do-rating">
              <RatingLabel rating={c.rating} />
            </span>
            <span>{withCode(c.text)}</span>
          </li>
        ))}
      </ul>
    </section>
  );
}

function Findings({ findings, onOpen }: { findings: Finding[]; onOpen: (id: string) => void }) {
  const id = useId();
  return (
    <section className="report-section" aria-labelledby={id}>
      <h2 id={id}>
        {copy.safety.findingsHeading} <span className="muted count">{copy.safety.findingsCount(findings.length)}</span>
      </h2>
      <ol className="findings">
        {findings.map((f) => (
          <FindingCard key={f.id} finding={f} onOpen={() => onOpen(f.id)} />
        ))}
      </ol>
    </section>
  );
}

function FindingCard({ finding: f, onOpen }: { finding: Finding; onOpen: () => void }) {
  const titleId = useId();
  return (
    <li className={`finding finding-${f.severity}`}>
      <div className="finding-head">
        <Severity level={f.severity} />
        <h3 id={titleId}>{f.title}</h3>
      </div>
      <div className="finding-body">
        <p>{f.explanation}</p>
        {f.location && (
          <div className="finding-where">
            <details>
              <summary>{copy.safety.seeIt(f.location.file, f.location.line)}</summary>
              <Snippet location={f.location} />
              {f.also_in.map((loc) => (
                <div key={`${loc.file}:${loc.line}`}>
                  <p className="finding-also">{copy.safety.alsoIn(loc.file, loc.line)}</p>
                  <Snippet location={loc} />
                </div>
              ))}
            </details>
            <button type="button" className="btn btn-sm" aria-describedby={titleId} aria-haspopup="dialog" onClick={onOpen}>
              {copy.safety.openInFiles}
            </button>
          </div>
        )}
      </div>
    </li>
  );
}

function Snippet({ location }: { location: Location }) {
  if (location.snippet === null) return null;
  return (
    <pre className="snippet">
      {location.line !== null && (
        <span className="snippet-line" aria-hidden="true">
          {location.line}
        </span>
      )}
      {location.snippet}
    </pre>
  );
}

type InsideRow = { kind: string; name: string; detail?: string | null; path?: string };

function insideRows(report: SafetyReport): InsideRow[] {
  const k = copy.safety.insideKind;
  const inv = report.inventory;
  return [
    ...inv.plugins.map((p) => ({ kind: k.plugin, name: p.version ? `${p.name} ${p.version}` : p.name, detail: p.description, path: p.manifest })),
    ...inv.skills.map((s) => ({ kind: k.skill, name: s.name, detail: s.description, path: s.path })),
    ...inv.mcp_servers.map((m) => ({ kind: k.mcp, name: m.name, detail: m.command ?? m.url, path: m.file })),
    ...inv.hooks.map((h) => ({ kind: k.hook, name: copy.safety.hookName(h.event, h.matcher), detail: copy.safety.hookDetail(h.command), path: `${h.file}:${h.line}` })),
    ...inv.scripts.map((s) => ({ kind: k.script, name: s.split("/").pop() ?? s, detail: copy.safety.scriptDetail, path: s })),
    ...inv.binaries.map((b) => ({ kind: k.binary, name: b.split("/").pop() ?? b, detail: copy.safety.binaryDetail, path: b })),
  ];
}

function Inside({ report, onViewAll }: { report: SafetyReport; onViewAll: () => void }) {
  const id = useId();
  const rows = insideRows(report);
  const cols = copy.safety.insideColumns;
  return (
    <section className="report-section" aria-labelledby={id}>
      <h2 id={id}>{copy.safety.insideHeading}</h2>
      {rows.length > 0 && (
        <div className="table-scroll">
          <table className="inside">
            <thead className="sr-only">
              <tr>
                <th scope="col">{cols.kind}</th>
                <th scope="col">{cols.name}</th>
                <th scope="col">{cols.file}</th>
              </tr>
            </thead>
            <tbody>
              {rows.map((r) => (
                <tr key={`${r.kind}:${r.path}:${r.name}`}>
                  <td className="inside-kind">{r.kind}</td>
                  <td>
                    <b>{r.name}</b>
                    {r.detail && <div className="muted inside-detail">{withCode(r.detail)}</div>}
                  </td>
                  <td className="mono muted inside-path">{r.path}</td>
                </tr>
              ))}
            </tbody>
          </table>
        </div>
      )}
      <div className="inside-foot">
        <span className="muted">{copy.safety.fileCount(report.inventory.files)}</span>
        <button type="button" className="btn btn-sm" aria-haspopup="dialog" onClick={onViewAll}>
          {copy.safety.viewAllFiles}
        </button>
      </div>
    </section>
  );
}

function WhoMadeIt({ report }: { report: SafetyReport }) {
  const id = useId();
  return (
    <section className="card who" aria-labelledby={id}>
      <h2 id={id}>{copy.safety.whoHeading}</h2>
      <p className="who-reading">{report.signals.reading}</p>
      <dl className="signals">
        {report.signals.rows.map((row) => (
          <div key={row.label} className={row.flagged ? "is-flagged" : undefined}>
            <dt>{row.label}</dt>
            <dd>
              {row.flagged && <SeverityIcon level="check-this" />}
              {row.value}
              {row.flagged && <span className="sr-only"> ({copy.safety.flagged})</span>}
            </dd>
          </div>
        ))}
      </dl>
    </section>
  );
}
