// The evidence explorer from Safety Check B: what's inside, the file with Findings pinned to lines,
// and a Findings list that jumps to them. Used by variant B and behind "View all files" in the Final flow.
import { useState, type ReactNode } from "react";
import type { SafetyFixture } from "../../fixtures";
import { Severity } from "../../ui";
import "./safetyB.css";

export function EvidencePanes({ fx, railExtra }: { fx: SafetyFixture; railExtra?: ReactNode }) {
  const firstFlagged = fx.findings.find((f) => fx.files.some((x) => x.path === f.file))?.file ?? fx.files[0].path;
  const [file, setFile] = useState(firstFlagged);
  const [focus, setFocus] = useState<string | null>(null);
  const cur = fx.files.find((f) => f.path === file)!;
  const inFile = (f: SafetyFixture["findings"][number], path: string) => f.file === path || f.alsoIn?.file === path;
  const lineOf = (f: SafetyFixture["findings"][number], path: string) => (f.file === path ? f.line : f.alsoIn?.line);
  const fileFindings = fx.findings.filter((f) => inFile(f, file));
  const repoFindings = fx.findings.filter((f) => f.line === 0);

  const jump = (id: string) => {
    const f = fx.findings.find((x) => x.id === id)!;
    if (fx.files.some((x) => x.path === f.file)) setFile(f.file);
    setFocus(id);
    setTimeout(() => document.getElementById(`line-${f.line}`)?.scrollIntoView({ block: "center", behavior: "smooth" }), 30);
  };

  return (
    <div className="sfb-panes">
      <nav className="sfb-tree" aria-label="What's inside">
        <h2 className="sfb-pane-h">What's inside</h2>
        <ul>
          {fx.inventory.map((i) => {
            const n = i.path ? fx.findings.filter((f) => inFile(f, i.path!)).length : 0;
            const hasFile = fx.files.some((x) => x.path === i.path);
            return (
              <li key={i.kind + i.name}>
                <button type="button" className={`sfb-node ${i.path === file ? "is-active" : ""}`} disabled={!hasFile} aria-current={i.path === file ? "true" : undefined} onClick={() => i.path && setFile(i.path)}>
                  <span className="sfb-node-kind">{i.kind}</span>
                  <span className="sfb-node-name">{i.name}</span>
                  <span className="sfb-node-detail">{i.detail}</span>
                  {n > 0 && <span className="sfb-node-n" aria-label={`${n} findings`}>{n}</span>}
                </button>
              </li>
            );
          })}
        </ul>
        {repoFindings.length > 0 && (
          <div className="sfb-repo">
            {repoFindings.map((f) => (<p key={f.id}><Severity level={f.severity}>{f.title}</Severity></p>))}
          </div>
        )}
      </nav>

      <section className="sfb-file" aria-label={`File ${cur.path}`}>
        <div className="sfb-file-bar">
          <span className="mono">{cur.path}</span>
          <span className="muted">{fileFindings.length ? `${fileFindings.length} finding${fileFindings.length > 1 ? "s" : ""} in this file` : "No findings in this file"}</span>
        </div>
        <ol className="sfb-code" tabIndex={0} aria-label={`Contents of ${cur.path}`}>
          {cur.lines.map((ln, idx) => {
            const n = idx + 1;
            const hits = fileFindings.filter((f) => lineOf(f, file) === n);
            return (
              <li key={n} id={`line-${n}`} className={hits.length ? `is-hit is-${hits[0].severity} ${hits.some((h) => h.id === focus) ? "is-focus" : ""}` : ""}>
                <span className="sfb-ln" aria-hidden="true">{n}</span>
                <code>{ln || " "}</code>
                {hits.map((h) => (
                  <div key={h.id} className={`sfb-note is-${h.severity}`}>
                    <Severity level={h.severity}>{h.title}</Severity>
                    <p>{h.plain}</p>
                  </div>
                ))}
              </li>
            );
          })}
        </ol>
      </section>

      <aside className="sfb-rail">
        <section>
          <h2 className="sfb-pane-h">Findings</h2>
          {fx.findings.length === 0 && <p className="sfb-clean">No warning signs in any file.</p>}
          <ul className="sfb-flist">
            {fx.findings.map((f) => (
              <li key={f.id}>
                <button type="button" className={`sfb-fitem ${focus === f.id ? "is-focus" : ""}`} onClick={() => jump(f.id)}>
                  <Severity level={f.severity}>{f.title}</Severity>
                  <span className="mono muted">{f.file}{f.line ? `:${f.line}` : ""}</span>
                </button>
              </li>
            ))}
          </ul>
        </section>
        {railExtra}
      </aside>
    </div>
  );
}
