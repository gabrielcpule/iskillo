import { useEffect, useId, useState } from "react";
import { listPlugins, type InventoryProblem, type Plugin, type PluginGroup, type Plugins } from "../bridge/core";
import { useChanges } from "../changes";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { useUpdateAvailable } from "../itemUpdates";
import { HarnessShape } from "./HarnessShape";
import { SharingIcon, SwitchFace, switchKey } from "./InventoryTable";

export type LoadedPlugins = { state: "loading" } | { state: "outside-desktop-app" } | { state: "failed"; reason: string } | { state: "found"; plugins: Plugins };

/**
 * The Plugins tab of My setup: each AI tool's plugins, grouped by
 * marketplace, in the same switchboard table as Skills. A plugin belongs to
 * one AI tool, so it has one switch (in that tool's column) and a dash with
 * the reason elsewhere. Under its name: its version and what it brings.
 * Hooks are flagged as running commands and managed outside iskillo.
 */
export function PluginsPanel({ loaded, project }: { loaded: LoadedPlugins; project: string | null }) {
  const changes = useChanges();
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());

  const onTurn = (plugin: Plugin, on: boolean, from: HTMLElement) => {
    const key = switchKey(plugin.id, plugin.harness);
    setPending((now) => new Set(now).add(key));
    void changes.turnPlugin(plugin.id, plugin.harness, on, from, project).finally(() =>
      setPending((now) => {
        const next = new Set(now);
        next.delete(key);
        return next;
      }),
    );
  };

  if (loaded.state === "loading")
    return (
      <p className="muted" role="status">
        {copy.plugins.loading}
      </p>
    );
  if (loaded.state === "outside-desktop-app") return <p className="muted">{copy.plugins.outsideDesktopApp}</p>;
  if (loaded.state === "failed")
    return (
      <p className="setup-failed" role="alert">
        {copy.plugins.failed(loaded.reason)}
      </p>
    );
  return <PluginsTable key={project ?? "global"} plugins={loaded.plugins} onTurn={onTurn} pending={pending} />;
}

/** Each AI tool's plugins in one place, read again when `version` moves on; a re-read keeps the table on screen. */
export function usePlugins(version: number, project: string | null): LoadedPlugins {
  const [loaded, setLoaded] = useState<LoadedPlugins>({ state: "loading" });
  const [place, setPlace] = useState(project);
  if (place !== project) {
    setPlace(project);
    setLoaded({ state: "loading" });
  }
  useEffect(() => {
    let current = true;
    listPlugins(project).then(
      (plugins) => current && setLoaded(plugins ? { state: "found", plugins } : { state: "outside-desktop-app" }),
      (error: unknown) => current && setLoaded({ state: "failed", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, [version, project]);
  return loaded;
}

type OnTurn = (plugin: Plugin, on: boolean, from: HTMLElement) => void;

export function PluginsTable({ plugins, onTurn, pending }: { plugins: Plugins; onTurn?: OnTurn; pending?: ReadonlySet<string> }) {
  if (plugins.groups.length === 0) {
    return (
      <>
        <p className="setup-empty">{copy.plugins.empty}</p>
        <Problems problems={plugins.problems} />
      </>
    );
  }
  const hooks = plugins.groups.some((g) => g.plugins.some((p) => p.contents.hooks > 0));
  return (
    <>
      {onTurn && <p className="setup-hint muted">{copy.plugins.hint}</p>}
      {hooks && <p className="setup-notice">{copy.plugins.hooksNotice}</p>}
      <div className="setup-table-wrap">
        <table className="setup-table">
          <thead>
            <tr>
              <th scope="col" className="setup-c-name">
                {copy.setup.columns.name}
              </th>
              {plugins.harnesses.map((h) => (
                <th scope="col" key={h} className="setup-c-h">
                  <span className="htoken">
                    <span className="htoken-tile">
                      <HarnessShape id={h} size={13} />
                    </span>
                    {copy.harness[h]}
                  </span>
                </th>
              ))}
              <th scope="col" className="setup-c-note">
                <span className="sr-only">{copy.setup.columns.notes}</span>
              </th>
            </tr>
          </thead>
          {plugins.groups.map((group) => (
            <Group key={group.id} group={group} harnesses={plugins.harnesses} onTurn={onTurn} pending={pending} />
          ))}
        </table>
      </div>
      <Problems problems={plugins.problems} />
    </>
  );
}

function Group({ group, harnesses, onTurn, pending }: { group: PluginGroup; harnesses: HarnessId[]; onTurn?: OnTurn; pending?: ReadonlySet<string> }) {
  const [open, setOpen] = useState(true);
  const tool = copy.harness[group.harness];
  const label = copy.plugins.marketplaces[group.marketplace] ?? copy.plugins.group(group.marketplace);
  return (
    <tbody>
      <tr className="setup-group">
        <th scope="rowgroup" className="setup-c-name">
          <button type="button" className="setup-group-btn" aria-expanded={open} onClick={() => setOpen(!open)}>
            <span className={`setup-caret ${open ? "is-open" : ""}`} aria-hidden="true">
              ▸
            </span>
            <span className="setup-group-label">{label}</span>
            <span className="setup-group-n">
              <span aria-hidden="true">{group.plugins.length}</span>
              <span className="sr-only">, {copy.plugins.groupItems(group.plugins.length)}</span>
            </span>
          </button>
          <span className="setup-group-detail">
            {copy.plugins.groupDetail(tool)}
            {group.repository && (
              <>
                {" · "}
                <span className="mono">{group.repository}</span>
              </>
            )}
          </span>
        </th>
        {harnesses.map((h) => (
          <td key={h} className="setup-c-h">
            {h === group.harness ? <GroupState group={group} /> : <Dash why={copy.plugins.otherTool(copy.harness[h], tool)} />}
          </td>
        ))}
        <td className="setup-c-note" />
      </tr>
      {open && group.plugins.map((plugin) => <Row key={plugin.id} plugin={plugin} harnesses={harnesses} onTurn={onTurn} busy={pending?.has(switchKey(plugin.id, plugin.harness)) ?? false} />)}
    </tbody>
  );
}

function GroupState({ group }: { group: PluginGroup }) {
  const count = group.counts.find((c) => c.harness === group.harness);
  const noSwitch = group.plugins[0]?.noSwitch;
  if (count?.of === 0 && noSwitch && noSwitch !== "codexRemotePlugin" && noSwitch !== "organization") return <Dash why={copy.plugins.noSwitch[noSwitch]} />;
  if (!count || (count.of === 0 && count.managedElsewhere > 0)) return <span className="muted setup-managed">{copy.setup.managedElsewhere}</span>;
  if (count.of === 0) return <Dash why={copy.setup.managedElsewhere} />;
  const state = count.on === count.of ? "on" : count.on === 0 ? "off" : "mixed";
  return (
    <span className={`setup-gs is-${state}`}>
      <span className="setup-gs-track" aria-hidden="true">
        <span className="setup-gs-thumb" />
      </span>
      <span className="setup-gs-text">{copy.setup.groupCount(count.on, count.of)}</span>
    </span>
  );
}

function Dash({ why }: { why: string }) {
  return (
    <span className="setup-na" title={why}>
      <span aria-hidden="true">–</span>
      <span className="sr-only">{why}</span>
    </span>
  );
}

/** "v1.2.0 · 1 skill, 2 commands, 1 hook". */
function summary(plugin: Plugin): string {
  const parts = copy.plugins.parts;
  const c = plugin.contents;
  const contents = [
    c.skills && parts.skills(c.skills),
    c.mcpServers && parts.mcpServers(c.mcpServers),
    c.commands && parts.commands(c.commands),
    c.agents && parts.agents(c.agents),
    c.hooks && parts.hooks(c.hooks),
  ].filter(Boolean) as string[];
  const what = contents.length > 0 ? contents.join(", ") : plugin.harness === "opencode" ? copy.plugins.opencodeCode : copy.plugins.nothingListed;
  return [plugin.version && copy.plugins.version(plugin.version), what].filter(Boolean).join(" · ");
}

function Row({ plugin, harnesses, onTurn, busy }: { plugin: Plugin; harnesses: HarnessId[]; onTurn?: OnTurn; busy: boolean }) {
  const tool = copy.harness[plugin.harness];
  const hasUpdate = useUpdateAvailable(plugin.id);
  const notes: { text: string; warn?: boolean }[] = [];
  if (plugin.hookEvents.length > 0) notes.push({ text: copy.plugins.hooks(plugin.hookEvents.join(", ")), warn: true });
  if (plugin.noSwitch) notes.push({ text: copy.plugins.noSwitch[plugin.noSwitch] });
  if (plugin.stateUnknown) notes.push({ text: copy.plugins.unknownWhy });
  if (plugin.installed.kind === "project") notes.push({ text: copy.plugins.installedFor(plugin.installed.project.shown) });
  if (plugin.installed.kind === "local") notes.push({ text: copy.plugins.installedJustMe(plugin.installed.project.shown) });
  return (
    <tr className="setup-row">
      <td className="setup-c-name">
        <div className="setup-name">
          {plugin.name}
          {hasUpdate && <span className="pill-update">{copy.itemUpdates.marker}</span>}
        </div>
        <div className="setup-desc" title={plugin.description ?? undefined}>
          {summary(plugin)}
        </div>
        {plugin.description && (
          <div className="setup-desc" title={plugin.description}>
            {plugin.description}
          </div>
        )}
      </td>
      {harnesses.map((h) => (
        <td key={h} className="setup-c-h">
          {h === plugin.harness ? <Cell plugin={plugin} onTurn={onTurn} busy={busy} /> : <Dash why={copy.plugins.otherTool(copy.harness[h], tool)} />}
        </td>
      ))}
      <td className="setup-c-note">
        {notes.map((note) => (
          <span key={note.text} className={`pill-note${note.warn ? " pill-warn" : ""}`}>
            {note.text}
          </span>
        ))}
      </td>
    </tr>
  );
}

/** A plugin's switch in its AI tool's column; read only when the tool has no switch for it here. */
function Cell({ plugin, onTurn, busy }: { plugin: Plugin; onTurn?: OnTurn; busy: boolean }) {
  const tool = copy.harness[plugin.harness];
  const whyId = useId();
  const on = plugin.state === "on";
  const setting = plugin.project;
  const inherited = setting !== undefined && setting.setHere === null;
  const label = inherited ? copy.setup.inheritedLabel(plugin.name, tool) : copy.setup.switchLabel(plugin.name, tool);
  const notPossible = setting?.switch.kind === "notPossible" ? copy.setup.notPossible[setting.switch.reason](tool) : plugin.noSwitch ? copy.plugins.noSwitch[plugin.noSwitch] : null;
  if (plugin.stateUnknown) {
    return (
      <span className="muted setup-managed">
        <span aria-hidden="true">{copy.plugins.unknown}</span>
        <span className="sr-only">{copy.plugins.unknownLabel(plugin.name, tool)}</span>
      </span>
    );
  }
  if (!onTurn || notPossible) {
    return (
      <>
        <button
          type="button"
          role="switch"
          aria-checked={on}
          aria-disabled="true"
          aria-label={label}
          aria-describedby={notPossible ? whyId : undefined}
          title={notPossible ?? undefined}
          className={`switch switch-sm is-readonly${inherited ? " is-inherited" : ""}`}
        >
          <SwitchFace on={on} />
        </button>
        {notPossible && (
          <span id={whyId} className="sr-only">
            {notPossible}
          </span>
        )}
      </>
    );
  }
  const sharing = setting?.setHere ?? null;
  return (
    <span className="setup-cell">
      <button
        type="button"
        role="switch"
        aria-checked={on}
        aria-busy={busy || undefined}
        aria-label={label}
        className={`switch switch-sm${busy ? " is-busy" : ""}${inherited ? " is-inherited" : ""}`}
        onClick={(event) => {
          if (!busy) onTurn(plugin, !on, event.currentTarget);
        }}
      >
        <SwitchFace on={on} />
      </button>
      {sharing && (
        <span className="setup-override">
          <span className={`storage storage-${sharing}`} title={copy.setup.sharingTitle[sharing]}>
            <SharingIcon sharing={sharing} />
            {copy.setup.sharing[sharing]}
          </span>
        </span>
      )}
    </span>
  );
}

function Problems({ problems }: { problems: InventoryProblem[] }) {
  if (problems.length === 0) return null;
  return (
    <section className="setup-problems" aria-labelledby="plugins-problems-title">
      <h3 id="plugins-problems-title">{copy.setup.problemsHeading}</h3>
      <ul>
        {problems.map((p) => (
          <li key={p.kind === "danglingLink" ? p.link.path : p.file.path}>
            {p.kind === "danglingLink" ? copy.setup.danglingLink(p.link.shown) : copy.setup.unreadableFile(p.file.shown)}
          </li>
        ))}
      </ul>
    </section>
  );
}
