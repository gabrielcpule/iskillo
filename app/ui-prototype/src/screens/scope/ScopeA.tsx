// VARIANT A "Switchboard list": scope sidebar + one list with a switch column per AI tool.
import { useEffect, useMemo, useRef, useState } from "react";
import { Shell } from "../../Shell";
import { BUNDLES, HARNESSES, ITEMS, MISSING_PROJECTS, PROJECTS, SOURCES, harnessName, type HarnessId, type ItemKind, type SourceId } from "../../fixtures";
import { useStore, type ScopeKey } from "../../store";
import { HarnessShape, SevIcon, Severity, StorageTag, Switch } from "../../ui";
import { DEFAULT_FILTERS, KIND_TABS, filterItems, groupBySource, unavailableReason, type Filters } from "./common";
import "./scopeA.css";

export function ScopeA({ onOpenItem, highlightId }: { onOpenItem?: (id: string) => void; highlightId?: string } = {}) {
  const store = useStore();
  const highlightItem = highlightId ? store.items.find((i) => i.id === highlightId) : undefined;
  const [scope, setScope] = useState<ScopeKey>("global");
  const [tab, setTab] = useState<ItemKind | "bundle">(highlightItem?.kind ?? "skill");
  const [f, setF] = useState<Filters>(DEFAULT_FILTERS);
  const [sel, setSel] = useState<Set<string>>(new Set());
  const [collapsed, setCollapsed] = useState<Set<string>>(new Set(["orchestra"].filter((g) => g !== highlightItem?.source)));
  useEffect(() => {
    if (highlightId) setTimeout(() => document.getElementById(`row-${highlightId}`)?.scrollIntoView({ block: "center" }), 60);
  }, [highlightId]);
  const [bulkH, setBulkH] = useState<HarnessId>("claude");
  const [changedOnly, setChangedOnly] = useState(false);

  const items = useMemo(() => {
    if (tab === "bundle") return [];
    const list = filterItems(tab, f, store.get, scope);
    return changedOnly && scope !== "global" ? list.filter((i) => HARNESSES.some((h) => store.get(i.id, h.id, scope).storage)) : list;
  }, [tab, f, store.get, scope, changedOnly]);
  const changedCount = scope === "global" ? 0 : ITEMS.filter((i) => HARNESSES.some((h) => store.get(i.id, h.id, scope).storage)).length;
  const groups = groupBySource(items);
  const cols = f.harness === "all" ? HARNESSES : HARNESSES.filter((h) => h.id === f.harness);
  const project = PROJECTS.find((p) => p.id === scope);
  const needsCount = ITEMS.filter((i) => (tab === "bundle" ? false : i.kind === tab) && i.needsLook).length;

  const toggleSel = (ids: string[], on: boolean) =>
    setSel((s) => {
      const n = new Set(s);
      ids.forEach((id) => (on ? n.add(id) : n.delete(id)));
      return n;
    });

  return (
    <Shell active="setup">
      <div className="sa">
        <aside className="sa-scopes" aria-label="Where settings apply">
          <h2 className="sa-side-title">Where</h2>
          <button type="button" className={`sa-scope ${scope === "global" ? "is-active" : ""}`} aria-pressed={scope === "global"} onClick={() => setScope("global")}>
            <span className="sa-scope-name">Everywhere</span>
            <span className="sa-scope-sub">Global settings for each AI tool</span>
          </button>
          <h3 className="sa-side-sub">Projects</h3>
          {PROJECTS.map((p) => (
            <div key={p.id}>
              <button type="button" className={`sa-scope ${scope === p.id ? "is-active" : ""}`} aria-pressed={scope === p.id} onClick={() => setScope(p.id)}>
                <span className="sa-scope-name">{p.name}</span>
                <span className="sa-scope-sub mono">{p.path.replace("~/", "")}</span>
              </button>
              {p.worktrees && (
                <ul className="sa-worktrees" aria-label={`Worktrees of ${p.name}`}>
                  {p.worktrees.map((w) => (
                    <li key={w.name}>
                      <span className="mono">{w.name}</span>
                    </li>
                  ))}
                </ul>
              )}
            </div>
          ))}
          <p className="sa-missing">{MISSING_PROJECTS.length} missing folder hidden</p>
          <button type="button" className="btn btn-quiet btn-sm">Add a project folder</button>
        </aside>

        <section className="sa-body" aria-labelledby="sa-title">
          <header className="sa-head">
            <label className="sa-scope-picker">
              <span>Where</span>
              <select className="select" value={scope} onChange={(e) => setScope(e.target.value)}>
                <option value="global">Everywhere</option>
                <optgroup label="Projects">
                  {PROJECTS.map((p) => (<option key={p.id} value={p.id}>{p.name}</option>))}
                </optgroup>
              </select>
            </label>
            <div>
              <h1 id="sa-title">{project ? project.name : "Everywhere"}</h1>
              <p className="muted">
                {project ? (
                  <>Changes here apply only in this project. An outlined switch marked “from Everywhere” follows your Everywhere setting. <span className="sa-path mono">{project.path}</span></>
                ) : (
                  <>What each AI tool loads in every folder, unless a project says otherwise.</>
                )}
              </p>
            </div>
          </header>

          <div className="sa-tabs" role="tablist">
            {KIND_TABS.map((t) => {
              const n = t.kind === "bundle" ? BUNDLES.length : ITEMS.filter((i) => i.kind === t.kind).length;
              return (
                <button key={t.kind} role="tab" aria-selected={tab === t.kind} className="sa-tab" onClick={() => { setTab(t.kind); setSel(new Set()); }}>
                  {t.label} <span className="count">{n}</span>
                </button>
              );
            })}
          </div>

          {tab !== "bundle" && (
            <div className="sa-filters">
              <label className="search">
                <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true"><circle cx="7" cy="7" r="5" fill="none" stroke="currentColor" strokeWidth="1.6" /><path d="m11 11 3.5 3.5" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" /></svg>
                <span className="sr-only">Search</span>
                <input placeholder={`Search ${items.length} items`} value={f.q} onChange={(e) => setF({ ...f, q: e.target.value })} />
              </label>
              <div className="sa-seg" role="group" aria-label="Status">
                {(["all", "on", "off"] as const).map((s) => (
                  <button key={s} type="button" className="chip" aria-pressed={f.status === s} onClick={() => setF({ ...f, status: s })}>
                    {{ all: "All", on: "On somewhere", off: "Off everywhere" }[s]}
                  </button>
                ))}
              </div>
              <label>
                <span className="sr-only">Source</span>
                <select className="select" value={f.source} onChange={(e) => setF({ ...f, source: e.target.value as SourceId | "all" })}>
                  <option value="all">Any source</option>
                  {Object.entries(SOURCES).map(([k, s]) => (<option key={k} value={k}>{s.label}</option>))}
                </select>
              </label>
              <label>
                <span className="sr-only">AI tool</span>
                <select className="select" value={f.harness} onChange={(e) => setF({ ...f, harness: e.target.value as HarnessId | "all" })}>
                  <option value="all">All AI tools</option>
                  {HARNESSES.map((h) => (<option key={h.id} value={h.id}>{h.name}</option>))}
                </select>
              </label>
              {scope !== "global" && (
                <button type="button" className="chip" aria-pressed={changedOnly} onClick={() => setChangedOnly(!changedOnly)}>
                  Changed in this project <span className="count">{changedCount}</span>
                </button>
              )}
              <button type="button" className="chip chip-sev" aria-pressed={f.needsLook} onClick={() => setF({ ...f, needsLook: !f.needsLook })}>
                <SevIcon level="medium" /> Has findings <span className="count">{needsCount}</span>
              </button>
            </div>
          )}

          {sel.size > 0 && (
            <div className="sa-bulk" role="region" aria-label="Bulk actions">
              <b>{sel.size} selected</b>
              <label className="sa-bulk-h">
                <span>For</span>
                <select className="select" value={bulkH} onChange={(e) => setBulkH(e.target.value as HarnessId)}>
                  {HARNESSES.map((h) => (<option key={h.id} value={h.id}>{h.name}</option>))}
                </select>
              </label>
              <button type="button" className="btn btn-sm btn-on" onClick={() => { store.set([...sel], bulkH, scope, true); setSel(new Set()); }}>Turn on</button>
              <button type="button" className="btn btn-sm" onClick={() => { store.set([...sel], bulkH, scope, false); setSel(new Set()); }}>Turn off</button>
              {project && <span className="pill-note">{bulkH === "opencode" ? "Saved as Shared via git, because OpenCode has no Just me" : "Saved as Just me"}</span>}
              <button type="button" className="btn btn-sm btn-quiet" onClick={() => setSel(new Set())}>Clear selection</button>
            </div>
          )}

          {tab === "bundle" ? (
            <BundleList scope={scope} />
          ) : (
            <div className="sa-table-wrap">
            <table className="sa-table">
              <thead>
                <tr>
                  <th className="sa-c-check"><span className="sr-only">Select</span></th>
                  <th className="sa-c-name">Name</th>
                  {cols.map((h) => (
                    <th key={h.id} className="sa-c-h"><span className="htoken"><span className="htoken-tile"><HarnessShape id={h.id} /></span>{h.name}</span></th>
                  ))}
                  <th className="sa-c-note"><span className="sr-only">Notes</span></th>
                </tr>
              </thead>
              {groups.map((g) => {
                const isCollapsed = collapsed.has(g.source) && !f.q && !changedOnly;
                const ids = g.items.map((i) => i.id);
                const allSel = ids.every((id) => sel.has(id));
                return (
                  <tbody key={g.source}>
                    <tr className="sa-group">
                      <td className="sa-c-check">
                        <input type="checkbox" className="check" aria-label={`Select all in ${g.label}`} checked={allSel} onChange={(e) => toggleSel(ids, e.target.checked)} />
                      </td>
                      <th scope="rowgroup" className="sa-c-name">
                        <button type="button" className="sa-group-btn" aria-expanded={!isCollapsed} onClick={() => setCollapsed((c) => { const n = new Set(c); n.has(g.source) ? n.delete(g.source) : n.add(g.source); return n; })}>
                          <span className={`sa-caret ${isCollapsed ? "" : "is-open"}`} aria-hidden="true">▸</span>
                          {g.label}
                          <span className="muted sa-group-n">{g.items.length}</span>
                        </button>
                      </th>
                      {cols.map((h) => {
                        const avail = g.items.filter((i) => i.global[h.id] !== null && i.placement[h.id] !== "managed");
                        return (
                          <td key={h.id} className="sa-c-h">
                            {!avail.length && h.id === "codex" && g.source === "orchestra" && g.items.every((i) => i.global.codex === null) ? (
                              <button type="button" className="btn btn-sm" onClick={() => store.makeAvailable(g.items.map((i) => i.id), "codex")}>Make available in Codex</button>
                            ) : avail.length ? (
                              <GroupSwitch groupLabel={g.label} itemIds={avail.map((i) => i.id)} kindLabel={tabLabel(tab, avail.length)} h={h.id} scope={scope} projectName={project?.name} />
                            ) : (
                              <span className="muted">{g.items.some((i) => i.global[h.id] !== null) ? "Managed elsewhere" : "Not available"}</span>
                            )}
                          </td>
                        );
                      })}
                      <td className="sa-c-note" />
                    </tr>
                    {!isCollapsed &&
                      g.items.map((i) => (
                        <tr key={i.id} id={`row-${i.id}`} className={`sa-row ${sel.has(i.id) ? "is-sel" : ""} ${i.id === highlightId ? "is-new" : ""}`}>
                          <td className="sa-c-check">
                            <input type="checkbox" className="check" aria-label={`Select ${i.name}`} checked={sel.has(i.id)} onChange={(e) => toggleSel([i.id], e.target.checked)} />
                          </td>
                          <td className="sa-c-name">
                            <div className="sa-name">
                              {onOpenItem ? (
                                <button type="button" className="sa-open" onClick={() => onOpenItem(i.id)}>{i.name}</button>
                              ) : (
                                i.name
                              )}
                              {i.isNew && <span className="sa-new">New</span>}
                            </div>
                            <div className="sa-desc">{i.source === "orchestra" ? i.group : i.description}</div>
                          </td>
                          {cols.map((h) => {
                            const e = store.get(i.id, h.id, scope);
                            const managed = i.placement[h.id] === "managed";
                            return (
                              <td key={h.id} className="sa-c-h">
                                {e.on === null ? (
                                  <span className="sa-na" title={unavailableReason(i, h.id)}>
                                    <span aria-hidden="true">–</span>
                                    <span className="sr-only">{unavailableReason(i, h.id)}</span>
                                  </span>
                                ) : (
                                  <div className="sa-cell">
                                    <Switch size="sm" on={e.on} inherited={e.inherited && scope !== "global"} disabled={managed} label={`${i.name} in ${h.name}${e.inherited && scope !== "global" ? ", from Everywhere" : ""}`} onChange={(v) => store.set([i.id], h.id, scope, v)} />
                                    {e.inherited && scope !== "global" && <span className="sa-from" aria-hidden="true">from Everywhere</span>}
                                    {e.storage && (
                                      <span className="sa-override">
                                        <StorageTag storage={e.storage} />
                                        <button type="button" className="sa-reset" onClick={() => store.resetOverride(i.id, h.id, scope)} aria-label={`Use Everywhere setting for ${i.name} in ${h.name}`}>Use Everywhere setting</button>
                                      </span>
                                    )}
                                  </div>
                                )}
                              </td>
                            );
                          })}
                          <td className="sa-c-note">
                            {i.needsLook && <Severity level={i.needsLook.severity} />}
                            {i.update && <span className="sa-update">Update</span>}
                            {i.managedBy && i.placement.claude === "managed" && <span className="pill-note">{i.managedBy.startsWith("Plugin ") ? `Comes with the ${i.managedBy.slice(7)} plugin` : `Managed by ${i.managedBy}`}</span>}
                          </td>
                        </tr>
                      ))}
                  </tbody>
                );
              })}
            </table>
            </div>
          )}
          {tab !== "bundle" && items.length === 0 && <p className="sa-empty">Nothing matches these filters. Try All or clear the search.</p>}
        </section>
      </div>
    </Shell>
  );
}

function tabLabel(tab: ItemKind | "bundle", n: number) {
  const one = { skill: "skill", mcp: "MCP server", plugin: "plugin", bundle: "bundle" }[tab];
  return n === 1 ? one : `${one}s`;
}

// Group-row control: a switch with a mixed state that turns every item in the group on or off
// for one AI tool. Small, unmixed groups change at once; big or mixed groups confirm with the count first.
const CONFIRM_OVER = 5;
function GroupSwitch({ groupLabel, itemIds, kindLabel, h, scope, projectName }: { groupLabel: string; itemIds: string[]; kindLabel: string; h: HarnessId; scope: ScopeKey; projectName?: string }) {
  const store = useStore();
  const [open, setOpen] = useState(false);
  const popRef = useRef<HTMLDivElement>(null);
  const btnRef = useRef<HTMLButtonElement>(null);
  const onIds = itemIds.filter((id) => store.get(id, h, scope).on);
  const offIds = itemIds.filter((id) => !store.get(id, h, scope).on);
  const state: "on" | "off" | "mixed" = onIds.length === itemIds.length ? "on" : onIds.length === 0 ? "off" : "mixed";
  const hn = harnessName(h);

  useEffect(() => {
    if (!open) return;
    popRef.current?.querySelector<HTMLButtonElement>("button")?.focus();
    const onDown = (e: MouseEvent) => { if (!popRef.current?.contains(e.target as Node) && !btnRef.current?.contains(e.target as Node)) setOpen(false); };
    const onKey = (e: KeyboardEvent) => { if (e.key === "Escape") { setOpen(false); btnRef.current?.focus(); } };
    document.addEventListener("mousedown", onDown);
    document.addEventListener("keydown", onKey);
    return () => { document.removeEventListener("mousedown", onDown); document.removeEventListener("keydown", onKey); };
  }, [open]);

  const apply = (ids: string[], v: boolean) => { store.set(ids, h, scope, v); setOpen(false); btnRef.current?.focus(); };
  const click = () => {
    if (state !== "mixed" && itemIds.length <= CONFIRM_OVER) apply(itemIds, state !== "on");
    else setOpen((o) => !o);
  };
  const where = projectName ? `in ${projectName}` : "everywhere";

  return (
    <div className="sa-gs">
      <button
        ref={btnRef}
        type="button"
        role="switch"
        aria-checked={state === "mixed" ? "mixed" : state === "on"}
        aria-haspopup={state === "mixed" || itemIds.length > CONFIRM_OVER ? "dialog" : undefined}
        aria-expanded={open || undefined}
        aria-label={`All ${itemIds.length} ${kindLabel} in ${groupLabel} for ${hn}: ${onIds.length} on`}
        className={`sa-gs-btn is-${state}`}
        onClick={click}
      >
        <span className="sa-gs-track"><span className="sa-gs-thumb" /></span>
        <span className="sa-gs-text">{onIds.length} of {itemIds.length} on</span>
      </button>
      {open && (
        <div className="sa-gs-pop" role="dialog" aria-label={`Change all ${kindLabel} in ${groupLabel} for ${hn}`} ref={popRef}>
          {state === "mixed" ? (
            <>
              <p><b>{groupLabel}</b> in {hn}, {where}: {onIds.length} on, {offIds.length} off.</p>
              <div className="sa-gs-act">
                <button type="button" className="btn btn-sm btn-on" onClick={() => apply(offIds, true)}>Turn on the other {offIds.length}</button>
                <button type="button" className="btn btn-sm" onClick={() => apply(onIds, false)}>Turn off all {onIds.length}</button>
              </div>
            </>
          ) : (
            <>
              <p><b>Turn {state === "on" ? "off" : "on"} {itemIds.length} {kindLabel} in {hn}?</b> {groupLabel}, {where}.</p>
              <div className="sa-gs-act">
                <button type="button" className={`btn btn-sm ${state === "on" ? "" : "btn-on"}`} onClick={() => apply(itemIds, state !== "on")}>Turn {state === "on" ? "off" : "on"} {itemIds.length}</button>
                <button type="button" className="btn btn-sm btn-quiet" onClick={() => setOpen(false)}>Cancel</button>
              </div>
            </>
          )}
          <p className="sa-gs-note">{projectName ? (h === "opencode" ? "Saved as Shared via git, because OpenCode has no Just me. " : "Saved as Just me. ") : ""}You can undo this right after, or later in Activity.</p>
        </div>
      )}
    </div>
  );
}

function BundleList({ scope }: { scope: ScopeKey }) {
  const store = useStore();
  return (
    <div className="sa-bundles">
      {BUNDLES.map((b) => (
        <section key={b.id} className="sa-bundle">
          <div className="sa-bundle-head">
            <h3>{b.name}</h3>
            <p className="muted">{b.description}</p>
          </div>
          <ul>
            {b.parts.map((p) => {
              const item = p.itemId ? ITEMS.find((i) => i.id === p.itemId) : undefined;
              return (
                <li key={p.label}>
                  <span className="sa-bundle-kind">{p.kind}</span>
                  <span>{p.label}</span>
                  {item ? (
                    <span className="sa-bundle-sw">
                      {HARNESSES.filter((h) => item.global[h.id] !== null).map((h) => {
                        const e = store.get(item.id, h.id, scope);
                        return (
                          <span key={h.id} className="hlabel">
                            <HarnessShape id={h.id} />
                            <Switch size="sm" on={!!e.on} label={`${p.label} in ${harnessName(h.id)}`} disabled={item.placement[h.id] === "managed"} onChange={(v) => store.set([item.id], h.id, scope, v)} />
                          </span>
                        );
                      })}
                    </span>
                  ) : (
                    <span className="pill-note sa-bundle-sw">Managed outside iskillo</span>
                  )}
                </li>
              );
            })}
          </ul>
        </section>
      ))}
    </div>
  );
}
