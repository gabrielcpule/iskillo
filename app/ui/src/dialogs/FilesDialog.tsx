import { useEffect, useMemo, useRef, useState } from "react";
import { readCheckedFile } from "../bridge/core";
import type { CheckResult, FileContents, Finding } from "../bridge/safety";
import { Modal } from "../components/Modal";
import { Severity } from "../components/Severity";
import { copy } from "../copy";

/** A Finding at one place; `primary` is its own place rather than an "also in". */
type Pin = { finding: Finding; line: number | null; primary: boolean };
type Loaded = { state: "loading" } | { state: "failed" } | { state: "loaded"; contents: FileContents };

/** Where each Finding points: its own place and any "also in" places. */
function pinsByFile(findings: Finding[]): Map<string, Pin[]> {
  const pins = new Map<string, Pin[]>();
  for (const finding of findings) {
    for (const [i, loc] of (finding.location ? [finding.location, ...finding.also_in] : []).entries()) {
      const list = pins.get(loc.file) ?? [];
      list.push({ finding, line: loc.line, primary: i === 0 });
      pins.set(loc.file, list);
    }
  }
  return pins;
}

/**
 * "View all files": a read-only explorer of the checked copy. Files on the
 * left, the open file in the middle with Findings pinned to their lines,
 * and the Findings on the right, each jumping to its line.
 */
export function FilesDialog({ result, name, startAt, onClose }: { result: CheckResult; name: string; startAt: string | null; onClose: () => void }) {
  const { report, files } = result;
  const pins = useMemo(() => pinsByFile(report.findings), [report.findings]);
  const located = report.findings.filter((f) => f.location);
  const wholeRepo = report.findings.filter((f) => !f.location);

  const start = report.findings.find((f) => f.id === startAt)?.location ?? null;
  const [file, setFile] = useState(() => start?.file ?? located[0]?.location?.file ?? files[0] ?? "");
  const [focus, setFocus] = useState<{ id: string; line: number | null } | null>(() =>
    start && startAt ? { id: startAt, line: start.line } : null,
  );
  const [loaded, setLoaded] = useState<Record<string, Loaded>>({});
  const codeRef = useRef<HTMLOListElement>(null);
  const current = loaded[file];

  useEffect(() => {
    if (!file || loaded[file]) return;
    setLoaded((l) => ({ ...l, [file]: { state: "loading" } }));
    readCheckedFile(result.id, file).then(
      (contents) => setLoaded((l) => ({ ...l, [file]: { state: "loaded", contents } })),
      () => setLoaded((l) => ({ ...l, [file]: { state: "failed" } })),
    );
  }, [file, loaded, result.id]);

  // Bring the focused Finding's line into view once its file is showing.
  // Only the code scrolls: scrollIntoView would also scroll the dialog.
  useEffect(() => {
    const code = codeRef.current;
    if (!focus || focus.line === null || current?.state !== "loaded" || !code) return;
    const target = code.querySelector<HTMLElement>(`[data-line="${focus.line}"]`);
    if (target) code.scrollTop = target.offsetTop - code.clientHeight / 3;
  }, [focus, current, file]);

  const jump = (finding: Finding) => {
    if (!finding.location) return;
    setFile(finding.location.file);
    setFocus({ id: finding.id, line: finding.location.line });
  };

  const filePins = pins.get(file) ?? [];
  const fileFindingCount = new Set(filePins.map((p) => p.finding.id)).size;
  const t = copy.files;

  return (
    <Modal
      title={t.title(name)}
      onClose={onClose}
      size="wide"
      actions={
        <button type="button" className="btn" onClick={onClose}>
          {t.back}
        </button>
      }
    >
      <p className="files-intro">
        {t.intro(copy.safety.displayLink(report.source.link))}
        <code>{report.source.commit}</code>. {t.readOnly}
      </p>
      <div className="files-panes">
        <nav className="files-tree" aria-label={t.treeLabel}>
          <h3 className="pane-heading">{t.treeLabel}</h3>
          <ul>
            {files.map((path) => {
              const n = new Set((pins.get(path) ?? []).map((p) => p.finding.id)).size;
              const slash = path.lastIndexOf("/");
              return (
                <li key={path}>
                  <button
                    type="button"
                    className={`file-node${path === file ? " is-active" : ""}`}
                    aria-current={path === file ? "true" : undefined}
                    onClick={() => {
                      setFile(path);
                      setFocus(null);
                    }}
                  >
                    <span className="file-node-path">
                      {slash >= 0 && <span className="file-node-folder">{path.slice(0, slash + 1)}</span>}
                      <span className="file-node-name">{path.slice(slash + 1)}</span>
                    </span>
                    {n > 0 && (
                      <span className="file-node-count">
                        <span aria-hidden="true">{n}</span>
                        <span className="sr-only">{t.findingsCount(n)}</span>
                      </span>
                    )}
                  </button>
                </li>
              );
            })}
          </ul>
          {wholeRepo.length > 0 && (
            <div className="files-whole">
              <h3 className="pane-heading">{t.wholeRepo}</h3>
              {wholeRepo.map((f) => (
                <p key={f.id}>
                  <Severity level={f.severity}>{f.title}</Severity>
                </p>
              ))}
            </div>
          )}
        </nav>

        <section className="files-file" aria-label={file}>
          <div className="files-file-bar">
            <span className="mono files-file-path">{file}</span>
            <span className="muted">{t.findingsInFile(fileFindingCount)}</span>
          </div>
          {(!current || current.state === "loading") && (
            <p className="files-message" role="status">
              {t.opening}
            </p>
          )}
          {current?.state === "failed" && <p className="files-message">{t.couldNotOpen}</p>}
          {current?.state === "loaded" && current.contents.kind !== "text" && (
            <>
              {filePins.map((p) => (
                <PinNote key={p.finding.id} pin={p} />
              ))}
              <p className="files-message">{current.contents.kind === "binary" ? t.binary(current.contents.bytes) : t.tooLarge(current.contents.bytes)}</p>
            </>
          )}
          {current?.state === "loaded" && current.contents.kind === "text" && (
            <ol ref={codeRef} className="code" tabIndex={0} aria-label={t.contents(file)}>
              {current.contents.text.replace(/\n$/, "").split("\n").map((text, i) => {
                const n = i + 1;
                const hits = filePins.filter((p) => p.line === n);
                const worst = hits[0]?.finding.severity;
                const focused = hits.some((h) => h.finding.id === focus?.id) && focus?.line === n;
                return (
                  <li
                    key={n}
                    data-line={n}
                    className={[hits.length ? `is-hit hit-${worst}` : "", focused ? "is-focus" : ""].join(" ").trim() || undefined}
                    aria-current={focused ? "true" : undefined}
                  >
                    <span className="code-ln" aria-hidden="true">
                      {n}
                    </span>
                    <code>{text || " "}</code>
                    {hits.map((h) => (
                      <PinNote key={h.finding.id} pin={h} />
                    ))}
                  </li>
                );
              })}
            </ol>
          )}
        </section>

        <aside className="files-findings" aria-label={t.findingsHeading}>
          <h3 className="pane-heading">{t.findingsHeading}</h3>
          {report.findings.length === 0 && <p className="files-clean">{t.noFindings}</p>}
          <ul>
            {located.map((f) => (
              <li key={f.id}>
                <button type="button" className={`finding-jump${focus?.id === f.id ? " is-focus" : ""}`} onClick={() => jump(f)}>
                  <Severity level={f.severity}>{f.title}</Severity>
                  <span className="mono muted">
                    {f.location!.file}
                    {f.location!.line !== null ? `:${f.location!.line}` : ""}
                  </span>
                </button>
              </li>
            ))}
          </ul>
        </aside>
      </div>
    </Modal>
  );
}

/** A Finding pinned under its line. An "also in" place shows just the title; the explanation is at its main place. */
function PinNote({ pin: { finding, primary } }: { pin: Pin }) {
  return (
    <div className={`pin pin-${finding.severity}`}>
      <Severity level={finding.severity}>{finding.title}</Severity>
      {primary && <p>{finding.explanation}</p>}
    </div>
  );
}
