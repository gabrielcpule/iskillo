// VARIANT C "One question at a time": pick one AI tool + one place in a sentence,
// then see two shelves: what's on there (cards) and what's installed but off (checklist).
import { useMemo, useState } from "react";
import { Shell } from "../../Shell";
import { BUNDLES, HARNESSES, ITEMS, PROJECTS, SOURCES, harnessName, type HarnessId, type Item, type Storage } from "../../fixtures";
import { useStore, type ScopeKey } from "../../store";
import { HarnessShape, Severity, StorageTag } from "../../ui";
import "./scopeC.css";

const KIND_LABEL = { skill: "Skills", mcp: "MCP Servers", plugin: "Plugins" } as const;

export function ScopeC() {
  const store = useStore();
  const [h, setH] = useState<HarnessId>("claude");
  const [scope, setScope] = useState<ScopeKey>("global");
  const [storage, setStorage] = useState<Storage>("just-me");
  const [q, setQ] = useState("");
  const [onlyLook, setOnlyLook] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const project = PROJECTS.find((p) => p.id === scope);

  const visible = ITEMS.filter((i) => i.global[h] !== null);
  const unavailable = ITEMS.filter((i) => i.global[h] === null && i.kind === "skill").length;
  const on = visible.filter((i) => store.get(i.id, h, scope).on);
  const off = visible.filter((i) => !store.get(i.id, h, scope).on);
  const lookCount = on.filter((i) => i.needsLook || i.update).length;
  const onShown = onlyLook ? on.filter((i) => i.needsLook || i.update) : on;

  const offGroups = useMemo(() => {
    const m = new Map<string, Item[]>();
    for (const i of off) {
      if (q && !`${i.name} ${i.group}`.toLowerCase().includes(q.toLowerCase())) continue;
      const key = i.kind === "skill" ? SOURCES[i.source].label : KIND_LABEL[i.kind];
      if (!m.has(key)) m.set(key, []);
      m.get(key)!.push(i);
    }
    return [...m.entries()];
  }, [off, q]);

  const bundlesOn = BUNDLES.filter((b) => b.parts.some((p) => p.itemId && on.some((i) => i.id === p.itemId)));
  const turn = (ids: string[], v: boolean) => store.set(ids, h, scope, v, storage);

  return (
    <Shell active="setup">
      <div className="sc">
        <header className="sc-head">
          <h1 className="sc-sentence">
            <span>Show what</span>
            <label className="sc-token">
              <span className="sr-only">AI tool</span>
              <HarnessShape id={h} size={18} />
              <select value={h} onChange={(e) => { setH(e.target.value as HarnessId); setPicked(new Set()); }}>
                {HARNESSES.map((x) => (<option key={x.id} value={x.id}>{x.name}</option>))}
              </select>
            </label>
            <span>loads</span>
            <label className="sc-token">
              <span className="sr-only">Where</span>
              <select value={scope} onChange={(e) => { setScope(e.target.value); setPicked(new Set()); }}>
                <option value="global">everywhere</option>
                <optgroup label="In a Project">
                  {PROJECTS.map((p) => (<option key={p.id} value={p.id}>in {p.name}</option>))}
                </optgroup>
              </select>
            </label>
          </h1>
          <p className="sc-summary">
            <b>{(["skill", "mcp", "plugin"] as const).map((k) => `${on.filter((i) => i.kind === k).length} ${KIND_LABEL[k]}`).join(", ")} on</b>, and <b>{off.length} installed but off</b>
            {project ? <> in <span className="mono">{project.path}</span></> : " in every folder"}.
            {unavailable > 0 && <> {unavailable} more Skills can't reach {harnessName(h)} yet.</>}
          </p>
          {project && (
            <div className="sc-storage" role="radiogroup" aria-label="Save changes for">
              <span>Save my changes for</span>
              {(["just-me", "shared"] as Storage[]).map((s) => (
                <label key={s} className={`sc-radio ${storage === s ? "is-on" : ""}`}>
                  <input type="radio" name="sc-storage" checked={storage === s} onChange={() => setStorage(s)} />
                  <StorageTag storage={s} />
                </label>
              ))}
              {storage === "shared" && h !== "claude" && <span className="sc-warn">This writes {h === "codex" ? ".codex/config.toml" : "opencode.json"} in the Project, which teammates get through git.</span>}
            </div>
          )}
        </header>

        <div className="sc-split">
          <section className="sc-on" aria-labelledby="sc-on-title">
            <div className="sc-shelf-head">
              <h2 id="sc-on-title">On {project ? "here" : "everywhere"}</h2>
              {lookCount > 0 && (
                <button type="button" className="chip" aria-pressed={onlyLook} onClick={() => setOnlyLook(!onlyLook)}>
                  {lookCount} need a look
                </button>
              )}
            </div>
            {bundlesOn.length > 0 && !onlyLook && (
              <div className="sc-bundles">
                {bundlesOn.map((b) => (
                  <article key={b.id} className="sc-bundle">
                    <h3>{b.name}</h3>
                    <p className="muted">{b.description}</p>
                    <p className="sc-bundle-parts">{b.parts.map((p) => p.kind).join(", ")}</p>
                  </article>
                ))}
              </div>
            )}
            {(["skill", "mcp", "plugin"] as const).map((k) => {
              const list = onShown.filter((i) => i.kind === k);
              if (!list.length) return null;
              return (
                <div key={k} className="sc-kind">
                  <h3 className="sc-kind-title">{KIND_LABEL[k]} <span className="muted">{list.length}</span></h3>
                  <ul className="sc-cards">
                    {list.map((i) => {
                      const e = store.get(i.id, h, scope);
                      const managed = i.placement[h] === "managed";
                      return (
                        <li key={i.id} className={`sc-card ${i.needsLook ? `is-${i.needsLook.severity}` : ""}`}>
                          <div className="sc-card-top">
                            <span className="sc-card-name">{i.name}</span>
                            {e.storage && <StorageTag storage={e.storage} />}
                          </div>
                          <p className="sc-card-desc">{i.description}</p>
                          {i.needsLook && <p className="sc-card-look"><Severity level={i.needsLook.severity}>{i.needsLook.text}</Severity></p>}
                          <div className="sc-card-foot">
                            <span className="pill-note">{managed ? `Managed by ${i.managedBy}` : i.update ? "Update ready" : SOURCES[i.source].label}</span>
                            {!managed && (
                              <button type="button" className="btn btn-sm btn-quiet" onClick={() => turn([i.id], false)} aria-label={`Turn off ${i.name}`}>Turn off</button>
                            )}
                          </div>
                        </li>
                      );
                    })}
                  </ul>
                </div>
              );
            })}
          </section>

          <aside className="sc-off" aria-labelledby="sc-off-title">
            <div className="sc-shelf-head">
              <h2 id="sc-off-title">Installed, but off</h2>
              <span className="muted">{off.length}</span>
            </div>
            <label className="search sc-search">
              <span className="sr-only">Search turned-off items</span>
              <input placeholder="Find something to turn on" value={q} onChange={(e) => setQ(e.target.value)} />
            </label>
            <div className="sc-off-list">
              {offGroups.map(([label, list]) => (
                <details key={label} className="sc-off-group" open={!!q || list.length < 12}>
                  <summary>
                    <span>{label}</span>
                    <span className="muted">{list.length}</span>
                  </summary>
                  <ul>
                    {list.map((i) => (
                      <li key={i.id}>
                        <label className="sc-off-row">
                          <input type="checkbox" className="check" checked={picked.has(i.id)} onChange={(e) => setPicked((s) => { const n = new Set(s); e.target.checked ? n.add(i.id) : n.delete(i.id); return n; })} />
                          <span className="sc-off-name">{i.name}</span>
                          {i.source === "orchestra" && <span className="sc-off-group-tag">{i.group?.replace(/^\d+ /, "")}</span>}
                        </label>
                      </li>
                    ))}
                  </ul>
                </details>
              ))}
              {offGroups.length === 0 && <p className="muted sc-empty">Nothing turned off matches “{q}”.</p>}
            </div>
            <div className="sc-off-foot">
              <button type="button" className="btn btn-on" disabled={!picked.size} onClick={() => { turn([...picked], true); setPicked(new Set()); }}>
                Turn on {picked.size || ""} {picked.size === 1 ? "item" : "items"}
              </button>
              {picked.size > 0 && <button type="button" className="btn btn-quiet btn-sm" onClick={() => setPicked(new Set())}>Clear</button>}
            </div>
          </aside>
        </div>
      </div>
    </Shell>
  );
}
