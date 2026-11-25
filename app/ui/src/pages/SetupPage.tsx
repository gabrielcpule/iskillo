import { useEffect, useRef, useState, type KeyboardEvent } from "react";
import { listInventory, type Inventory } from "../bridge/core";
import { useChanges } from "../changes";
import { InventoryTable, switchKey, type OnTurn } from "../components/InventoryTable";
import { copy } from "../copy";
import { NotBuiltYet, PageFrame } from "../shell/PageFrame";

type Loaded =
  | { state: "loading" }
  | { state: "outside-desktop-app" }
  | { state: "failed"; reason: string }
  | { state: "found"; inventory: Inventory };

type Tab = "skills" | "mcp" | "plugins" | "bundles";
const TABS: readonly Tab[] = ["skills", "mcp", "plugins", "bundles"];

/**
 * My setup (Scope view A, the switchboard list): a Where column, tabs per
 * kind of item, and the items grouped by Source with one column per AI tool.
 * So far: Everywhere, Skills, Claude Code, Codex and OpenCode. Each item's switch turns it on or
 * off through the core; the toast offers Undo.
 */
export function SetupPage() {
  const changes = useChanges();
  const loaded = useInventory(changes.version);
  const [tab, setTab] = useState<Tab>("skills");
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  const onTurn: OnTurn = (item, harness, on, from) => {
    const key = switchKey(item.id, harness);
    setPending((now) => new Set(now).add(key));
    void changes.turn(item.id, harness, on, from).finally(() =>
      setPending((now) => {
        const next = new Set(now);
        next.delete(key);
        return next;
      }),
    );
  };
  const skillCount = loaded.state === "found" ? loaded.inventory.skills.reduce((n, g) => n + g.items.length, 0) : null;

  return (
    <PageFrame title={copy.nav.setup} lede={copy.pages.setup.lede} wide>
      <div className="setup">
        <aside className="setup-where" aria-label={copy.setup.whereLabel}>
          <h2 className="setup-where-title">{copy.setup.where}</h2>
          <button type="button" className="setup-scope is-active" aria-pressed="true">
            <span className="setup-scope-name">{copy.setup.everywhere}</span>
            <span className="setup-scope-sub">{copy.setup.everywhereSub}</span>
          </button>
        </aside>

        <section className="setup-body" aria-labelledby="setup-scope-title">
          <label className="setup-picker">
            <span>{copy.setup.where}</span>
            <select className="select" defaultValue="global">
              <option value="global">{copy.setup.everywhere}</option>
            </select>
          </label>
          <header className="setup-head">
            <h2 id="setup-scope-title">{copy.setup.everywhere}</h2>
            <p className="muted">{copy.setup.everywhereLede}</p>
          </header>

          <Tabs current={tab} onChange={setTab} skillCount={skillCount} />

          <div role="tabpanel" id={`setup-panel-${tab}`} aria-labelledby={`setup-tab-${tab}`} className="setup-panel">
            {tab !== "skills" ? (
              <NotBuiltYet />
            ) : (
              <>
                {loaded.state === "loading" && (
                  <p className="muted" role="status">
                    {copy.setup.loading}
                  </p>
                )}
                {loaded.state === "outside-desktop-app" && <p className="muted">{copy.setup.outsideDesktopApp}</p>}
                {loaded.state === "failed" && (
                  <p className="setup-failed" role="alert">
                    {copy.setup.failed(loaded.reason)}
                  </p>
                )}
                {loaded.state === "found" && <InventoryTable inventory={loaded.inventory} onTurn={onTurn} pending={pending} />}
              </>
            )}
          </div>
        </section>
      </div>
    </PageFrame>
  );
}

/** Tabs per kind of item, with arrow-key movement between them. */
function Tabs({ current, onChange, skillCount }: { current: Tab; onChange: (tab: Tab) => void; skillCount: number | null }) {
  const refs = useRef<Record<Tab, HTMLButtonElement | null>>({ skills: null, mcp: null, plugins: null, bundles: null });
  const onKeyDown = (event: KeyboardEvent) => {
    const at = TABS.indexOf(current);
    const next =
      event.key === "ArrowRight" ? TABS[(at + 1) % TABS.length] :
      event.key === "ArrowLeft" ? TABS[(at - 1 + TABS.length) % TABS.length] :
      event.key === "Home" ? TABS[0] :
      event.key === "End" ? TABS[TABS.length - 1] :
      null;
    if (!next) return;
    event.preventDefault();
    onChange(next);
    refs.current[next]?.focus();
  };
  return (
    <div className="setup-tabs" role="tablist" aria-label={copy.setup.tabsLabel} onKeyDown={onKeyDown}>
      {TABS.map((tab) => (
        <button
          key={tab}
          ref={(el) => {
            refs.current[tab] = el;
          }}
          type="button"
          role="tab"
          id={`setup-tab-${tab}`}
          aria-selected={tab === current}
          aria-controls={`setup-panel-${tab}`}
          tabIndex={tab === current ? 0 : -1}
          className="setup-tab"
          onClick={() => onChange(tab)}
        >
          {copy.setup.tabs[tab]}
          {tab === "skills" && skillCount !== null && <span className="count">{skillCount}</span>}
        </button>
      ))}
    </div>
  );
}

/**
 * Asks the core for the inventory on each visit to My setup, and again after
 * every change (`version`). A re-read keeps the table on screen, so focus
 * stays on the switch that was pressed.
 */
function useInventory(version: number): Loaded {
  const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });
  useEffect(() => {
    let current = true;
    listInventory().then(
      (inventory) => current && setLoaded(inventory ? { state: "found", inventory } : { state: "outside-desktop-app" }),
      (error: unknown) => current && setLoaded({ state: "failed", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, [version]);
  return loaded;
}
