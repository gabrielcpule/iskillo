// PROTOTYPE pieces shared by the first-launch variants: the detection simulation,
// the one-at-a-time fix state, and a plain Home page to host B and C.
import { useEffect, useState, type ReactNode } from "react";
import { DETECTED, HARNESSES, ITEMS, PROJECTS, SETUP_FINDINGS, UNSUPPORTED_HARNESSES, counts, harnessName, type HarnessId, type SetupFinding } from "../../fixtures";
import { useStore } from "../../store";
import { HarnessShape } from "../../ui";

export const DETECT_STEPS = [
  ...DETECTED.map((d) => `Found ${harnessName(d.id)} ${d.version}`),
  `Found ${UNSUPPORTED_HARNESSES.join(" and ")} (not supported yet)`,
  `Read ${counts.skills} skills, ${counts.mcp} MCP servers, ${counts.plugins} plugins`,
  `Found ${PROJECTS.length} projects`,
  "Checked everything for warning signs",
];

export function useDetection(ms = 380) {
  const reduced = typeof window !== "undefined" && window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const fast = new URLSearchParams(window.location.search).has("instant");
  const [n, setN] = useState(reduced || fast ? DETECT_STEPS.length : 0);
  useEffect(() => {
    if (n >= DETECT_STEPS.length) return;
    const t = setTimeout(() => setN(n + 1), ms);
    return () => clearTimeout(t);
  }, [n, ms]);
  return { n, done: n >= DETECT_STEPS.length, replay: () => setN(0) };
}

export type FixState = "open" | "fixed" | "skipped";
export function useFixes() {
  const store = useStore();
  const [state, setState] = useState<Record<string, FixState>>({});
  const apply = (f: SetupFinding) => {
    setState((s) => ({ ...s, [f.id]: "fixed" }));
    if (f.id === "drift") {
      // Real change in the Final flow: turn the drifted skills off in Codex and OpenCode (undoable).
      const ids = store.items.filter((i) => i.kind === "skill" && store.get(i.id, "claude", "global").on === false && store.get(i.id, "codex", "global").on).map((i) => i.id);
      store.set(ids, "codex", "global", false);
      store.set(ids, "opencode", "global", false);
      return;
    }
    if (f.id === "dupes") {
      store.fixOpenCodeDupes(() => setState((s) => ({ ...s, [f.id]: "open" })));
      return;
    }
    if (f.fix?.file === "No file changes") {
      store.notify("Opened the steps.");
      return;
    }
    // Other fixes write a file: log them so Undo in the toast and in Activity really works.
    store.logChange(`${f.fix?.label}.`, [f.fix!.file], () => setState((s) => ({ ...s, [f.id]: "open" })), "A backup was saved first.");
  };
  const skip = (f: SetupFinding) => setState((s) => ({ ...s, [f.id]: "skipped" }));
  const reopen = (f: SetupFinding) => setState((s) => ({ ...s, [f.id]: "open" }));
  const get = (f: SetupFinding): FixState => state[f.id] ?? "open";
  const remaining = SETUP_FINDINGS.filter((f) => get(f) === "open");
  return { get, apply, skip, reopen, remaining };
}

export const COUNT_TILES = [
  { n: counts.skills, label: "Skills", sub: `${counts.offInClaude} turned off in Claude Code` },
  { n: counts.mcp, label: "MCP servers", sub: "4 come from your claude.ai account" },
  { n: counts.plugins, label: "Plugins", sub: "All in Claude Code" },
  { n: counts.bundles, label: "Bundles", sub: "headroom, RTK, graphify" },
  { n: PROJECTS.length, label: "Projects", sub: "Worktrees grouped, 1 missing hidden" },
];

// AI tool x skills / MCP servers / plugins, read live from the store so fixes show up.
const STATUS_KINDS = [
  { k: "skill", label: "Skills" },
  { k: "mcp", label: "MCP servers" },
  { k: "plugin", label: "Plugins" },
] as const;
export function ToolStatusTable({ compact, dupesFixed, withVersions }: { compact?: boolean; dupesFixed?: boolean; withVersions?: boolean }) {
  const store = useStore();
  return (
    <table className={`tst ${compact ? "is-compact" : ""}`}>
      <thead>
        <tr>
          <th>AI tool</th>
          {STATUS_KINDS.map((k) => (<th key={k.k}>{k.label}</th>))}
        </tr>
      </thead>
      <tbody>
        {HARNESSES.map((h) => (
          <tr key={h.id}>
            <th scope="row">
              <span className="hlabel"><HarnessShape id={h.id} size={13} />{h.name}</span>
              {withVersions && (() => { const d = DETECTED.find((x) => x.id === h.id)!; return <span className="tst-ver">Version {d.version}<span className="mono">{d.config}</span></span>; })()}
            </th>
            {STATUS_KINDS.map((k) => {
              const avail = ITEMS.filter((i) => i.kind === k.k && i.global[h.id] !== null);
              const on = avail.filter((i) => store.get(i.id, h.id, "global").on).length;
              const off = avail.length - on;
              return (
                <td key={k.k}>
                  {avail.length ? (
                    <>
                      <span className="tst-bar" aria-hidden="true"><span style={{ width: `${(on / avail.length) * 100}%` }} /></span>
                      <b>{on} on</b>
                      {off > 0 && <span className="muted">, {off} off</span>}
                      {h.id === "opencode" && k.k === "skill" && !(dupesFixed || store.opencodeDupesFixed) && <span className="tst-dupe">57 seen twice</span>}
                    </>
                  ) : (
                    <span className="muted">None</span>
                  )}
                </td>
              );
            })}
          </tr>
        ))}
      </tbody>
    </table>
  );
}

export const SEV_ORDER = { high: 0, medium: 1, low: 2, info: 3 } as const;
export const sortedFindings = [...SETUP_FINDINGS].sort((a, b) => SEV_ORDER[a.severity] - SEV_ORDER[b.severity]);

// compact (Final flow): the check results and the AI tool table carry the page, so the
// separate tool cards and "Turned on now" go.
export function HomeBase({ setupSlot, compact }: { setupSlot?: ReactNode; compact?: boolean }) {
  const store = useStore();
  const onCount = (h: HarnessId) => store.items.filter((i) => i.kind === "skill" && store.get(i.id, h, "global").on).length;
  return (
    <div className="home">
      <header className="home-head">
        <h1>Home</h1>
        <p className="muted">Your AI tools and what they load.</p>
      </header>
      {setupSlot}
      {!compact && <section className="home-sec" aria-labelledby="home-tools">
        <h2 id="home-tools">AI tools on this computer</h2>
        <ul className="home-tools">
          {DETECTED.map((d) => (
            <li key={d.id}>
              <span className="hlabel home-tool-name"><HarnessShape id={d.id} size={14} />{harnessName(d.id)}</span>
              <span className="muted">Version {d.version}</span>
              <span className="mono muted home-tool-cfg">{d.config}</span>
            </li>
          ))}
          {UNSUPPORTED_HARNESSES.map((u) => (
            <li key={u} className="is-unsupported">
              <span className="home-tool-name">{u}</span>
              <span className="muted">Found, not supported yet</span>
            </li>
          ))}
        </ul>
      </section>}
      <div className={`home-row ${compact ? "is-two" : ""}`}>
        <section className="home-sec" aria-labelledby="home-projects">
          <h2 id="home-projects">Recent projects</h2>
          <ul className="home-list">
            {PROJECTS.map((p) => (
              <li key={p.id}><b>{p.name}</b><span className="muted">{p.lastUsed}</span></li>
            ))}
          </ul>
        </section>
        <section className="home-sec" aria-labelledby="home-updates">
          <h2 id="home-updates">Updates</h2>
          <ul className="home-list">
            {["frontend-design", "firecrawl-scrape", "firecrawl-search", "vercel plugin", "playwright-chromium"].map((u) => (
              <li key={u}><b>{u}</b><span className="muted">Review changes</span></li>
            ))}
          </ul>
        </section>
        {!compact && <section className="home-sec" aria-labelledby="home-on">
          <h2 id="home-on">Turned on now</h2>
          <ul className="home-list">
            {HARNESSES.map((h) => (
              <li key={h.id}><span className="hlabel"><HarnessShape id={h.id} />{h.name}</span><span className="muted">{onCount(h.id)} skills</span></li>
            ))}
          </ul>
        </section>}
      </div>
    </div>
  );
}
