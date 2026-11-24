// VARIANT B "Coverage matrix": every AI tool x every Scope on one grid. Rows are Items, grouped by Source.
import { useMemo, useState } from "react";
import { Shell } from "../../Shell";
import { BUNDLES, HARNESSES, ITEMS, MISSING_PROJECTS, PROJECTS, SOURCES, harnessName, type HarnessId, type Item, type ItemKind, type SourceId } from "../../fixtures";
import { useStore, type ScopeKey } from "../../store";
import { HarnessShape, Severity } from "../../ui";
import { DEFAULT_FILTERS, KIND_TABS, filterItems, groupBySource, unavailableReason, type Filters } from "./common";
import "./scopeB.css";

const SCOPES: { key: ScopeKey; label: string; full: string }[] = [
  { key: "global", label: "Everywhere", full: "Everywhere (Global)" },
  ...PROJECTS.map((p) => ({ key: p.id, label: p.name, full: p.path })),
];

export function ScopeB() {
  const store = useStore();
  const [tab, setTab] = useState<ItemKind | "bundle">("skill");
  const [f, setF] = useState<Filters>(DEFAULT_FILTERS);
  const [open, setOpen] = useState<Set<string>>(new Set(["manual", "anthropics", "vercel-labs", "other-skills", "npm", "account", "plugin-marketplace"]));
  const [sel, setSel] = useState<Set<string>>(new Set());
  const [hoverCol, setHoverCol] = useState<string | null>(null);
  const [bulk, setBulk] = useState<{ h: HarnessId; s: ScopeKey }>({ h: "claude", s: "global" });

  const kind: ItemKind = tab === "bundle" ? "skill" : tab;
  const items = useMemo(() => filterItems(kind, f, store.get, "global"), [kind, f, store.get]);
  const groups = groupBySource(tab === "bundle" ? ITEMS.filter((i) => i.bundle) : items);

  const cell = (i: Item, h: HarnessId, s: ScopeKey) => {
    const e = store.get(i.id, h, s);
    const col = `${h}:${s}`;
    if (e.on === null)
      return (
        <td key={col} className={`sb-cell is-na ${hoverCol === col ? "is-col" : ""}`} title={unavailableReason(i, h)}>
          <span className="sr-only">{unavailableReason(i, h)}</span>
        </td>
      );
    const managed = i.placement[h] === "managed";
    const state = e.on ? "on" : "off";
    const label = `${i.name}, ${harnessName(h)}, ${s === "global" ? "Everywhere" : PROJECTS.find((p) => p.id === s)!.name}: ${state}${e.storage ? (e.storage === "shared" ? ", Shared via git" : ", Just me") : e.inherited ? ", same as Everywhere" : ""}`;
    return (
      <td key={col} className={`sb-cell ${hoverCol === col ? "is-col" : ""}`} onMouseEnter={() => setHoverCol(col)}>
        <button
          type="button"
          className={`sb-dot is-${state} ${e.inherited ? "is-inherited" : ""} ${e.storage ? `is-${e.storage}` : ""}`}
          aria-pressed={!!e.on}
          aria-label={label}
          title={managed ? `${label}. Managed by ${i.managedBy}` : label}
          disabled={managed}
          onClick={() => store.set([i.id], h, s, !e.on)}
        />
      </td>
    );
  };

  return (
    <Shell active="setup">
      <div className="sb">
        <header className="sb-head">
          <div>
            <h1>What's on where</h1>
            <p className="muted">Each column is one AI tool in one place. Click a square to turn it on or off.</p>
          </div>
          <dl className="sb-legend" aria-label="Legend">
            <div><dt><span className="sb-dot is-on" /></dt><dd>On</dd></div>
            <div><dt><span className="sb-dot is-off" /></dt><dd>Off</dd></div>
            <div><dt><span className="sb-dot is-on is-inherited" /></dt><dd>Same as Everywhere</dd></div>
            <div><dt><span className="sb-dot is-on is-just-me" /></dt><dd>Just me</dd></div>
            <div><dt><span className="sb-dot is-on is-shared" /></dt><dd>Shared via git</dd></div>
            <div><dt><span className="sb-na-key" /></dt><dd>Can't use it</dd></div>
          </dl>
        </header>

        <div className="sb-toolbar">
          <div className="sb-tabs" role="tablist">
            {KIND_TABS.map((t) => (
              <button key={t.kind} role="tab" aria-selected={tab === t.kind} className="sb-tab" onClick={() => setTab(t.kind)}>
                {t.label} <span className="count">{t.kind === "bundle" ? BUNDLES.length : ITEMS.filter((i) => i.kind === t.kind).length}</span>
              </button>
            ))}
          </div>
          <label className="search">
            <span className="sr-only">Search</span>
            <input placeholder="Filter by name" value={f.q} onChange={(e) => setF({ ...f, q: e.target.value })} />
          </label>
          {(["on", "off"] as const).map((s) => (
            <button key={s} type="button" className="chip" aria-pressed={f.status === s} onClick={() => setF({ ...f, status: f.status === s ? "all" : s })}>
              {s === "on" ? "On somewhere" : "Off everywhere"}
            </button>
          ))}
          <button type="button" className="chip" aria-pressed={f.needsLook} onClick={() => setF({ ...f, needsLook: !f.needsLook })}>Needs a look</button>
          <select className="select" aria-label="Source" value={f.source} onChange={(e) => setF({ ...f, source: e.target.value as SourceId | "all" })}>
            <option value="all">Any source</option>
            {Object.entries(SOURCES).map(([k, s]) => (<option key={k} value={k}>{s.label}</option>))}
          </select>
        </div>

        {sel.size > 0 && (
          <div className="sb-bulk" role="region" aria-label="Bulk actions">
            <b>{sel.size} selected</b>
            <select className="select" aria-label="AI tool" value={bulk.h} onChange={(e) => setBulk({ ...bulk, h: e.target.value as HarnessId })}>
              {HARNESSES.map((h) => (<option key={h.id} value={h.id}>{h.name}</option>))}
            </select>
            <select className="select" aria-label="Where" value={bulk.s} onChange={(e) => setBulk({ ...bulk, s: e.target.value })}>
              {SCOPES.map((s) => (<option key={s.key} value={s.key}>{s.label}</option>))}
            </select>
            <button type="button" className="btn btn-sm btn-on" onClick={() => { store.set([...sel], bulk.h, bulk.s, true); setSel(new Set()); }}>Turn on</button>
            <button type="button" className="btn btn-sm" onClick={() => { store.set([...sel], bulk.h, bulk.s, false); setSel(new Set()); }}>Turn off</button>
            <button type="button" className="btn btn-sm btn-quiet" onClick={() => setSel(new Set())}>Clear</button>
          </div>
        )}

        <div className="sb-scroll" onMouseLeave={() => setHoverCol(null)}>
          <table className="sb-grid">
            <thead>
              <tr>
                <th rowSpan={2} className="sb-namecol sb-corner">
                  <span className="muted">{groups.reduce((n, g) => n + g.items.length, 0)} items</span>
                </th>
                {HARNESSES.map((h) => (
                  <th key={h.id} colSpan={SCOPES.length} className="sb-hgroup">
                    <span className="hlabel"><HarnessShape id={h.id} size={13} />{h.name}</span>
                  </th>
                ))}
                <th rowSpan={2} className="sb-notecol"><span className="sr-only">Notes</span></th>
              </tr>
              <tr>
                {HARNESSES.map((h) =>
                  SCOPES.map((s, idx) => (
                    <th key={`${h.id}:${s.key}`} className={`sb-scopehead ${idx === 0 ? "is-first" : ""} ${hoverCol === `${h.id}:${s.key}` ? "is-col" : ""}`} title={s.full}>
                      <span className="sb-vert">{s.label}</span>
                    </th>
                  )),
                )}
              </tr>
            </thead>
            {groups.map((g) => {
              const isOpen = open.has(g.source) || !!f.q;
              const ids = g.items.map((i) => i.id);
              return (
                <tbody key={g.source}>
                  <tr className="sb-group">
                    <th scope="rowgroup" className="sb-namecol"><div className="sb-nw">
                      <input type="checkbox" className="check" aria-label={`Select all in ${g.label}`} checked={ids.every((id) => sel.has(id))} onChange={(e) => setSel((s0) => { const n = new Set(s0); ids.forEach((id) => (e.target.checked ? n.add(id) : n.delete(id))); return n; })} />
                      <button type="button" className="sb-group-btn" aria-expanded={isOpen} onClick={() => setOpen((o) => { const n = new Set(o); n.has(g.source) ? n.delete(g.source) : n.add(g.source); return n; })}>
                        <span className={`sb-caret ${isOpen ? "is-open" : ""}`} aria-hidden="true">▸</span>
                        {g.label} <span className="muted">{g.items.length}</span>
                      </button>
                    </div></th>
                    {HARNESSES.map((h) =>
                      SCOPES.map((s, idx) => {
                        const avail = g.items.filter((i) => i.global[h.id] !== null);
                        const on = avail.filter((i) => store.get(i.id, h.id, s.key).on).length;
                        const pct = avail.length ? on / avail.length : 0;
                        return (
                          <td key={`${h.id}:${s.key}`} className={`sb-agg ${idx === 0 ? "is-first" : ""} ${hoverCol === `${h.id}:${s.key}` ? "is-col" : ""}`} onMouseEnter={() => setHoverCol(`${h.id}:${s.key}`)} title={avail.length ? `${on} of ${avail.length} on` : "Can't use these"} data-na={avail.length ? undefined : "true"}>
                            {avail.length ? (
                              <span className="sb-gauge" aria-label={`${on} of ${avail.length} on in ${h.name}, ${s.label}`}>
                                <span className="sb-gauge-fill" style={{ height: `${Math.max(pct * 100, on ? 12 : 0)}%` }} />
                                <span className="sb-gauge-n">{on}</span>
                              </span>
                            ) : null}
                          </td>
                        );
                      }),
                    )}
                    <td className="sb-notecol" />
                  </tr>
                  {isOpen &&
                    g.items.map((i) => (
                      <tr key={i.id} className={`sb-row ${sel.has(i.id) ? "is-sel" : ""}`}>
                        <th scope="row" className="sb-namecol"><div className="sb-nw">
                          <input type="checkbox" className="check" aria-label={`Select ${i.name}`} checked={sel.has(i.id)} onChange={(e) => setSel((s0) => { const n = new Set(s0); e.target.checked ? n.add(i.id) : n.delete(i.id); return n; })} />
                          <span className="sb-name" title={i.description}>{i.name}</span>
                        </div></th>
                        {HARNESSES.map((h) => SCOPES.map((s) => cell(i, h.id, s.key)))}
                        <td className="sb-notecol">
                          {i.needsLook && <Severity level={i.needsLook.severity}>{" "}</Severity>}
                          {i.update && <span className="sb-upd" title={i.update}>Update</span>}
                        </td>
                      </tr>
                    ))}
                </tbody>
              );
            })}
          </table>
        </div>
        <p className="sb-foot muted">
          Worktrees of iskillo are grouped under it. {MISSING_PROJECTS.length} missing Project folder is hidden.
        </p>
      </div>
    </Shell>
  );
}
