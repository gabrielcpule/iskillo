import { useEffect, useMemo, useRef, useState, type KeyboardEvent } from "react";
import { listInventory, listProjects, pinProject, type Inventory, type Project, type Projects } from "../bridge/core";
import { useChanges } from "../changes";
import { ItemHrefContext, switchKey, type OnFollowEverywhere, type OnTurn } from "../components/InventoryTable";
import { SkillsView } from "../components/SkillsView";
import { AvailableUpdatesContext, availableIds, useItemUpdates } from "../itemUpdates";
import { McpTable, type OnTurnMcp } from "../components/McpTable";
import { hrefForItem } from "../routes";
import { PluginsPanel, usePlugins } from "../components/PluginsTable";
import { BundlesPanel, useBundles } from "../components/BundlesView";
import { copy } from "../copy";
import { AddProjectDialog } from "../dialogs/AddProjectDialog";
import type { PageProps } from "../App";
import { PageFrame } from "../shell/PageFrame";

type Loaded =
  | { state: "loading" }
  | { state: "outside-desktop-app" }
  | { state: "failed"; reason: string }
  | { state: "found"; inventory: Inventory };

type Tab = "skills" | "mcp" | "plugins" | "bundles";
const TABS: readonly Tab[] = ["skills", "mcp", "plugins", "bundles"];

/** The picker's value for Everywhere; a project's is its folder. */
const EVERYWHERE = "global";

/**
 * My setup (Scope view A, the switchboard list): a Where column (Everywhere
 * and each project, worktrees under their repo), tabs per kind of item, and
 * the items grouped by Source with one column per AI tool. Below 1200px the
 * Where column folds into a picker in the page header. In a project an
 * outlined switch follows Everywhere and only the project's own settings
 * carry text (Just me / Shared via git, with "Use Everywhere setting"). Each
 * switch changes it through the core; the toast offers Undo.
 */
export function SetupPage({ params }: Partial<PageProps> = {}) {
  const changes = useChanges();
  // After an install: the place it went, and the new item to highlight.
  const [project, setProject] = useState<string | null>(() => params?.get("project") ?? null);
  const highlight = params?.get("highlight") ?? null;
  const loaded = useInventory(changes.version, project);
  const [projects, setProjects] = useProjects();
  // After installing a plugin or an MCP server, its tab.
  const [tab, setTab] = useState<Tab>(() => TABS.find((t) => t === params?.get("tab")) ?? "skills");
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  const [adding, setAdding] = useState(false);
  const plugins = usePlugins(changes.version, project);
  const [updates] = useItemUpdates();
  const available = useMemo(() => availableIds(updates.state === "found" ? updates.updates : null), [updates]);
  const bundles = useBundles(changes.version, project);
  const busy = (key: string, change: Promise<void>) => {
    setPending((now) => new Set(now).add(key));
    void change.finally(() =>
      setPending((now) => {
        const next = new Set(now);
        next.delete(key);
        return next;
      }),
    );
  };
  const onTurn: OnTurn = (item, harness, on, from) => busy(switchKey(item.id, harness), changes.turn(item.id, harness, on, from, project));
  const onTurnMcp: OnTurnMcp = (server, harness, on, from) => busy(switchKey(server.id, harness), changes.turnMcp(server.id, harness, on, from, project));
  const onFollowEverywhere: OnFollowEverywhere = (item, harness, from) => {
    if (!project) return;
    // The button goes away with the exception: focus moves to the switch next to it.
    const target = from.closest(".setup-cell")?.querySelector<HTMLElement>('[role="switch"]') ?? from;
    busy(switchKey(item.id, harness), changes.followEverywhere(item.id, harness, project, target));
    target.focus();
  };

  const list = projects.state === "found" ? projects.projects.projects : [];
  const current = list.find((p) => p.folder.path === project) ?? null;
  const skillCount = loaded.state === "found" ? loaded.inventory.skills.reduce((n, g) => n + g.items.length, 0) : null;
  const mcpCount = loaded.state === "found" && loaded.inventory.mcpServers ? loaded.inventory.mcpServers.reduce((n, g) => n + g.items.length, 0) : null;
  const pluginCount = plugins.state === "found" ? plugins.plugins.groups.reduce((n, g) => n + g.plugins.length, 0) : null;
  const bundleCount = bundles.state === "found" ? bundles.bundles.bundles.length : null;
  const harnesses = loaded.state === "found" ? loaded.inventory.harnesses : [];
  const pin = (p: Project) => void pinProject(p.folder.path, !p.pinned).then((found) => setProjects({ state: "found", projects: found }));

  return (
    <PageFrame title={copy.nav.setup} lede={copy.pages.setup.lede} wide>
      <div className="setup">
        <aside className="setup-where" aria-label={copy.setup.whereLabel}>
          <h2 className="setup-where-title">{copy.setup.where}</h2>
          <button type="button" className={`setup-scope${project === null ? " is-active" : ""}`} aria-pressed={project === null} onClick={() => setProject(null)}>
            <span className="setup-scope-name">{copy.setup.everywhere}</span>
            <span className="setup-scope-sub">{copy.setup.everywhereSub}</span>
          </button>
          <h3 className="setup-where-sub">{copy.setup.projects}</h3>
          {projects.state === "failed" && <p className="setup-where-note">{copy.setup.projectsFailed(projects.reason)}</p>}
          {projects.state === "found" && list.length === 0 && <p className="setup-where-note">{copy.setup.noProjects}</p>}
          {list.length > 0 && (
            <ul className="setup-projects">
              {list.map((p) => (
                <li key={p.folder.path}>
                  <div className="setup-project">
                    <button type="button" className={`setup-scope${project === p.folder.path ? " is-active" : ""}`} aria-pressed={project === p.folder.path} onClick={() => setProject(p.folder.path)}>
                      <span className="setup-scope-name">{p.name}</span>
                      <span className="setup-scope-sub mono">{p.folder.shown}</span>
                    </button>
                    <button type="button" className={`setup-pin${p.pinned ? " is-pinned" : ""}`} aria-pressed={p.pinned} aria-label={p.pinned ? copy.setup.unpin(p.name) : copy.setup.pin(p.name)} title={p.pinned ? copy.setup.unpin(p.name) : copy.setup.pin(p.name)} onClick={() => pin(p)}>
                      <PinIcon />
                    </button>
                  </div>
                  {p.worktrees.length > 0 && (
                    <ul className="setup-worktrees" aria-label={copy.setup.worktreesOf(p.name)}>
                      {p.worktrees.map((w) => (
                        <li key={w.folder.path} title={w.folder.shown}>
                          <span className="mono">{w.name}</span> <span className="setup-follows">{copy.setup.follows(p.name)}</span>
                        </li>
                      ))}
                    </ul>
                  )}
                </li>
              ))}
            </ul>
          )}
          {projects.state === "found" && projects.projects.missing.length > 0 && <p className="setup-where-note">{copy.setup.missingHidden(projects.projects.missing.length)}</p>}
          <button type="button" className="btn btn-quiet btn-sm setup-add" onClick={() => setAdding(true)}>
            {copy.setup.addProject}
          </button>
        </aside>

        <section className="setup-body" aria-labelledby="setup-scope-title">
          <label className="setup-picker">
            <span>{copy.setup.where}</span>
            <select className="select" value={project ?? EVERYWHERE} onChange={(event) => setProject(event.target.value === EVERYWHERE ? null : event.target.value)}>
              <option value={EVERYWHERE}>{copy.setup.everywhere}</option>
              {list.length > 0 && (
                <optgroup label={copy.setup.projects}>
                  {list.map((p) => (
                    <option key={p.folder.path} value={p.folder.path}>
                      {p.name}
                    </option>
                  ))}
                </optgroup>
              )}
            </select>
          </label>
          <header className="setup-head">
            <h2 id="setup-scope-title">{current ? current.name : copy.setup.everywhere}</h2>
            {current ? (
              <>
                <p className="muted">
                  {copy.setup.projectLede} <span className="mono setup-path">{current.folder.shown}</span>
                </p>
                <p className="setup-legend">
                  <span className="switch switch-sm is-inherited setup-legend-switch" aria-hidden="true">
                    <span className="switch-track">
                      <span className="switch-thumb" />
                    </span>
                  </span>
                  {copy.setup.legend}
                </p>
                {tab === "skills" && harnesses.includes("codex") && <p className="setup-notice">{copy.setup.codexNotice}</p>}
                {tab === "skills" && harnesses.includes("opencode") && <p className="setup-notice">{copy.setup.opencodeNotice}</p>}
              </>
            ) : (
              <p className="muted">{copy.setup.everywhereLede}</p>
            )}
          </header>

          <Tabs current={tab} onChange={setTab} counts={{ skills: skillCount, mcp: mcpCount, plugins: pluginCount, bundles: bundleCount }} />

          <div role="tabpanel" id={`setup-panel-${tab}`} aria-labelledby={`setup-tab-${tab}`} className="setup-panel">
            <AvailableUpdatesContext.Provider value={available}>
            {tab === "plugins" ? (
              <PluginsPanel loaded={plugins} project={project} />
            ) : tab === "bundles" ? (
              <BundlesPanel loaded={bundles} project={project} />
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
                {loaded.state === "found" && tab === "skills" && (
                  <ItemHrefContext.Provider value={(item) => hrefForItem(item.id, project)}>
                    <SkillsView key={project ?? EVERYWHERE} inventory={loaded.inventory} project={project} projectName={current?.name ?? null} version={changes.version} onTurn={onTurn} onFollowEverywhere={project ? onFollowEverywhere : undefined} pending={pending} highlight={highlight} />
                  </ItemHrefContext.Provider>
                )}
                {loaded.state === "found" && tab === "mcp" && <McpTable key={project ?? EVERYWHERE} inventory={loaded.inventory} onTurn={onTurnMcp} pending={pending} />}
              </>
            )}
            </AvailableUpdatesContext.Provider>
          </div>
        </section>
      </div>
      {adding && (
        <AddProjectDialog
          onClose={() => setAdding(false)}
          onAdded={(found, folder) => {
            setProjects({ state: "found", projects: found });
            setAdding(false);
            const added = found.projects.find((p) => p.folder.path === folder || p.folder.shown === folder);
            if (added) setProject(added.folder.path);
          }}
        />
      )}
    </PageFrame>
  );
}

function PinIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true">
      <path d="M5 1.5h4l-.6 4 2.1 2.2v1H3.5v-1L5.6 5.5 5 1.5Z" />
      <path d="M7 8.7v3.8" fill="none" strokeWidth="1.4" strokeLinecap="round" />
    </svg>
  );
}

/** Tabs per kind of item, with arrow-key movement between them. */
function Tabs({ current, onChange, counts }: { current: Tab; onChange: (tab: Tab) => void; counts: Partial<Record<Tab, number | null>> }) {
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
          {counts[tab] != null && <span className="count">{counts[tab]}</span>}
        </button>
      ))}
    </div>
  );
}

/**
 * Asks the core for the inventory on each visit to My setup, again after
 * every change (`version`), and for the project in `project` when one is
 * picked. A re-read keeps the table on screen, so focus stays on the switch
 * that was pressed; a new place shows "loading" until it's read.
 */
function useInventory(version: number, project: string | null): Loaded {
  const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });
  const [place, setPlace] = useState(project);
  if (place !== project) {
    setPlace(project);
    setLoaded({ state: "loading" });
  }
  useEffect(() => {
    let current = true;
    listInventory(project).then(
      (inventory) => current && setLoaded(inventory ? { state: "found", inventory } : { state: "outside-desktop-app" }),
      (error: unknown) => current && setLoaded({ state: "failed", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, [version, project]);
  return loaded;
}

type LoadedProjects = { state: "loading" } | { state: "outside-desktop-app" } | { state: "failed"; reason: string } | { state: "found"; projects: Projects };

/** The user's projects, read once per visit to My setup. */
function useProjects(): [LoadedProjects, (projects: LoadedProjects) => void] {
  const [loaded, setLoaded] = useState<LoadedProjects>({ state: "loading" });
  useEffect(() => {
    let current = true;
    listProjects().then(
      (projects) => current && setLoaded(projects ? { state: "found", projects } : { state: "outside-desktop-app" }),
      (error: unknown) => current && setLoaded({ state: "failed", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, []);
  return [loaded, setLoaded];
}
