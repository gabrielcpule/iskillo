// FINAL Item detail (from install-detail variant A, "Matrix first"): an AI tool x Scope grid of switches.
// Column headers carry only compatibility. Inherited cells show an outlined switch (one legend line
// explains it); only exceptions carry text. Arrow keys move around the grid (roving tabindex).
import { Fragment, useState, type KeyboardEvent } from "react";
import { Shell } from "../Shell";
import { HARNESSES, HARNESS_META, PROJECTS, SOURCES, harnessName, type HarnessId, type Item } from "../fixtures";
import { useNav } from "../nav";
import { useStore, type ScopeKey } from "../store";
import { HarnessLabel, HarnessShape, Kind, Modal, StorageTag } from "../ui";
import { canToggle, compatFor, managedNote, pinAvailability, placementOf, uninstallBlock, uninstallImpact, type Compat } from "./itemFacts";
import "./final.css";

const ROWS: { scope: ScopeKey; label: string; sub?: string; follows?: string }[] = [
  { scope: "global", label: "Everywhere" },
  ...PROJECTS.flatMap((p) => [
    { scope: p.id, label: p.name, sub: p.path },
    ...(p.worktrees ?? []).map((w) => ({ scope: `${p.id}/${w.name}`, label: w.name, sub: "worktree", follows: p.id })),
  ]),
];

function useRovingGrid(rows: number, cols: number) {
  const [pos, setPos] = useState({ r: 0, c: 0 });
  const onKeyDown = (e: KeyboardEvent<HTMLElement>) => {
    const t = e.target as HTMLElement;
    if (t.dataset.r === undefined) return;
    let r = Number(t.dataset.r);
    let c = Number(t.dataset.c);
    if (e.key === "ArrowRight") c = Math.min(cols - 1, c + 1);
    else if (e.key === "ArrowLeft") c = Math.max(0, c - 1);
    else if (e.key === "ArrowDown") r = Math.min(rows - 1, r + 1);
    else if (e.key === "ArrowUp") r = Math.max(0, r - 1);
    else if (e.key === "Home") c = 0;
    else if (e.key === "End") c = cols - 1;
    else return;
    e.preventDefault();
    e.stopPropagation();
    setPos({ r, c });
    e.currentTarget.querySelector<HTMLElement>(`[data-r="${r}"][data-c="${c}"]`)?.focus();
  };
  const cellProps = (r: number, c: number) => ({ "data-r": r, "data-c": c, tabIndex: pos.r === r && pos.c === c ? 0 : -1, onFocus: () => setPos({ r, c }) });
  return { onKeyDown, cellProps };
}

function CompatBadge({ c }: { c: Compat }) {
  const label = { works: "Works", partial: "Partly works", unsupported: "Doesn't work" }[c.level];
  return <span className={`compat compat-${c.level}`}>{label}</span>;
}

export function ItemDetail({ itemId }: { itemId?: string }) {
  const store = useStore();
  const nav = useNav();
  const item = store.items.find((i) => i.id === itemId);
  const grid = useRovingGrid(ROWS.length, HARNESSES.length);
  const [confirm, setConfirm] = useState(false);

  if (!item)
    return (
      <Shell active="setup">
        <div className="fd" role="status">
          <h1>This item isn't installed any more</h1>
          <p className="fd-lede">It was uninstalled from your library and every AI tool. You can undo that in Activity.</p>
          <div className="fd-row-actions">
            <button type="button" className="btn btn-primary" onClick={() => nav?.go("activity")}>Open Activity</button>
            <button type="button" className="btn" onClick={() => nav?.go("setup")}>Back to My setup</button>
          </div>
        </div>
      </Shell>
    );

  const managed = managedNote(item);
  const blocked = uninstallBlock(item);

  const cell = (h: HarnessId, row: (typeof ROWS)[number], r: number, c: number) => {
    const scope = row.follows ?? row.scope;
    const e = store.get(item.id, h, scope);
    const where = row.scope === "global" ? "everywhere" : row.label;
    if (e.on === null && row.scope === "global" && item.source === "orchestra" && h === "codex")
      return (
        <td key={h} className="fd-cell is-na">
          <button type="button" className="btn btn-sm fd-make" {...grid.cellProps(r, c)} onClick={() => store.makeAvailable([item.id], h)}>Make available in Codex</button>
        </td>
      );
    if (e.on === null)
      return (
        <td key={h} className="fd-cell is-na">
          <span {...grid.cellProps(r, c)} role="img" className="fd-na" aria-label={`${harnessName(h)}, ${where}: can't use it`}><span aria-hidden="true">–</span></span>
        </td>
      );
    if (row.follows)
      return (
        <td key={h} className="fd-cell is-follows">
          <span {...grid.cellProps(r, c)} role="img" className="fd-follow" aria-label={`${harnessName(h)}, ${row.label}: ${e.on ? "on" : "off"}, follows ${PROJECTS.find((p) => p.id === row.follows)!.name}`}>
            <span className={`legend-switch ${e.on ? "is-on" : ""}`} aria-hidden="true" />
          </span>
        </td>
      );
    const toggle = canToggle(item, h);
    const inherited = row.scope !== "global" && e.inherited;
    return (
      <td key={h} className={`fd-cell ${inherited ? "is-inherited" : ""} ${e.storage ? "is-exception" : ""}`}>
        <span className="fd-cell-in">
          <button
            type="button"
            role="switch"
            aria-checked={!!e.on}
            aria-disabled={!toggle || undefined}
            aria-label={`${harnessName(h)}, ${where}${inherited ? ", follows Everywhere" : ""}`}
            className={`switch switch-sm ${e.on ? "is-on" : "is-off"} ${inherited ? "is-inherited" : ""} ${toggle ? "" : "is-locked"}`}
            onClick={() => toggle && store.set([item.id], h, row.scope, !e.on)}
            {...grid.cellProps(r, c)}
          >
            <span className="switch-track"><span className="switch-thumb" /></span>
            {!inherited && <span className="switch-text">{e.on ? "On" : "Off"}</span>}
          </button>
          {row.scope !== "global" && e.storage && (
            <span className="fd-exc">
              {HARNESS_META[h].justMe ? (
                <button
                  type="button"
                  className="fd-storage"
                  title="Change who gets this setting"
                  aria-label={`Saved as ${e.storage === "shared" ? "shared via git" : "just me"}. Change to ${e.storage === "shared" ? "just me" : "shared via git"}`}
                  onClick={() => store.setStorage(item.id, h, row.scope, e.storage === "shared" ? "just-me" : "shared")}
                >
                  <StorageTag storage={e.storage} />
                </button>
              ) : (
                <StorageTag storage={e.storage} />
              )}
              <button type="button" className="fd-reset" onClick={() => store.resetOverride(item.id, h, row.scope)} aria-label={`${harnessName(h)} in ${row.label}: use Everywhere setting`}>Use Everywhere setting</button>
            </span>
          )}
        </span>
      </td>
    );
  };

  return (
    <Shell active="setup">
      <div className="fd">
        <nav className="sfa-crumb" aria-label="Breadcrumb">
          <a href="#" onClick={(e) => { e.preventDefault(); nav?.go("setup", { highlight: item.id }); }}>My setup</a> <span aria-hidden="true">/</span> {item.name}
        </nav>
        <header className="fd-head">
          <div>
            <Kind kind={item.kind} />
            <h1>{item.name}</h1>
            <p className="fd-lede">{item.description}</p>
            <p className="fd-meta">
              From {item.group && item.source !== "account" ? item.group : SOURCES[item.source].label}
              {item.version ? `, version ${item.version}` : ""}.
            </p>
          </div>
          {item.update && (
            <div className="fd-head-actions">
              <button type="button" className="btn btn-primary" onClick={() => nav?.go("updates")}>Review update</button>
              <p className="fd-hint">{item.update}. Nothing changes until you review it.</p>
            </div>
          )}
        </header>
        {managed && <p className="fd-managed"><b>Managed elsewhere.</b> {managed}</p>}

        <p className="legend">
          <span><span className="legend-switch" aria-hidden="true" />An outlined switch follows the Everywhere setting.</span>
          <span><StorageTag storage="just-me" /> or <StorageTag storage="shared" /> marks a setting made just for that project.</span>
        </p>
        <div className="fd-matrix-wrap">
          <table className="fd-matrix" onKeyDown={grid.onKeyDown}>
            <caption className="sr-only">Where {item.name} is on, by AI tool and place. Use arrow keys to move between cells.</caption>
            <thead>
              <tr>
                <th scope="col" className="fd-corner">Where</th>
                {HARNESSES.map((h) => (
                  <th key={h.id} scope="col" className="fd-col">
                    <span className="htoken"><span className="htoken-tile"><HarnessShape id={h.id} /></span>{h.name}</span>
                    <CompatBadge c={compatFor(item, h.id)} />
                  </th>
                ))}
              </tr>
            </thead>
            <tbody>
              {ROWS.map((row, r) => (
                <Fragment key={row.scope}>
                  {r === 1 && (
                    <tr className="fd-divider">
                      <th colSpan={4} scope="colgroup">Projects: a setting here overrides Everywhere</th>
                    </tr>
                  )}
                  <tr className={`${row.scope === "global" ? "is-global" : ""} ${row.follows ? "is-child" : ""}`}>
                    <th scope="row" className="fd-rowh">
                      <span className="fd-row-label">{row.label}</span>
                      {row.sub && <span className="fd-row-sub">{row.follows ? `Worktree, follows ${PROJECTS.find((p) => p.id === row.follows)!.name}` : row.sub.replace("~/", "")}</span>}
                    </th>
                    {HARNESSES.map((h, c) => cell(h.id, row, r, c))}
                  </tr>
                </Fragment>
              ))}
            </tbody>
          </table>
        </div>

        <section className="fd-notes" aria-label="How it reaches each AI tool">
          {HARNESSES.map((h) => {
            const since = store.pinnedSince(item.id, h.id);
            const pl = placementOf(item, h.id, since);
            const pa = pinAvailability(item, h.id, since);
            const c = compatFor(item, h.id);
            return (
              <div key={h.id} className="fd-note">
                <HarnessLabel id={h.id} />
                <p>{c.level === "unsupported" ? c.why : pl.text}</p>
                {c.level === "partial" && <p className="fd-hint">{c.why}</p>}
                {canToggle(item, h.id) && <p className="fd-hint">{HARNESS_META[h.id].effectNote}</p>}
                {item.kind === "skill" && c.level !== "unsupported" && (
                  <details className="fd-adv">
                    <summary>Advanced</summary>
                    {since ? (
                      <>
                        <p className="fd-hint">Pinned: {pl.text}</p>
                        <button type="button" className="btn btn-sm" onClick={() => store.unpin(item.id, h.id)}>Unpin</button>
                      </>
                    ) : pa.can ? (
                      <>
                        <p className="fd-hint">Pin a frozen copy so library updates no longer reach {h.name}.</p>
                        <button type="button" className="btn btn-sm" onClick={() => store.pin(item.id, h.id)}>Pin a copy</button>
                      </>
                    ) : (
                      <p className="fd-hint">Pin isn't available here. {pa.why}</p>
                    )}
                  </details>
                )}
              </div>
            );
          })}
        </section>

        <section className="fd-foot" aria-labelledby="fd-remove-h">
          <h2 id="fd-remove-h">Remove from everywhere</h2>
          {blocked ? (
            <p className="fd-hint">{blocked}</p>
          ) : (
            <>
              <p className="fd-hint">To stop using it in one place, turn it off there instead. Uninstall removes it from your library and every AI tool.</p>
              <button type="button" className="btn btn-danger-quiet" aria-haspopup="dialog" onClick={() => setConfirm(true)}>Uninstall…</button>
            </>
          )}
        </section>
      </div>
      {confirm && <UninstallDialog item={item} onClose={() => setConfirm(false)} />}
    </Shell>
  );
}

function UninstallDialog({ item, onClose }: { item: Item; onClose: () => void }) {
  const store = useStore();
  const nav = useNav();
  const rows = uninstallImpact(item, store.get, (h) => store.pinnedSince(item.id, h));
  return (
    <Modal labelledBy="fd-un-h" onClose={onClose} className="fd-dialog" initialFocus=".btn-quiet">
      <h2 id="fd-un-h">Uninstall {item.name} from everywhere?</h2>
      <p className="fd-lede">This removes it from your library and from every AI tool and project that uses it.</p>
      <ul className="fd-impact">
        {rows.map((r, i) => (
          <li key={i}>
            <span className="fd-impact-who">{r.harness ? <HarnessLabel id={r.harness} /> : "Library"}</span>
            <span>{r.text}</span>
            <code>{r.file}</code>
          </li>
        ))}
      </ul>
      <p className="fd-hint">Every file is backed up first, and you can undo this in Activity.</p>
      <div className="frb-actions">
        <button type="button" className="btn btn-quiet" onClick={onClose}>Keep it</button>
        <button type="button" className="btn btn-danger" onClick={() => { store.uninstall(item.id, rows.map((r) => r.file)); onClose(); nav?.go("setup"); }}>Uninstall from everywhere</button>
      </div>
    </Modal>
  );
}
