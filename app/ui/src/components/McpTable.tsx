import { useId } from "react";
import type { GroupCount, Inventory, McpEntry, McpGroup, McpServer, McpSource, McpTransport } from "../bridge/core";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { HarnessShape } from "./HarnessShape";
import { switchKey } from "./InventoryTable";

/** Turns `server` on or off in `harness`; `from` is the switch that asked. */
export type OnTurnMcp = (server: McpServer, harness: HarnessId, on: boolean, from: HTMLElement) => void;

/**
 * The MCP servers tab: the same switchboard as skills, grouped by where each
 * server is defined (the project's own, your settings, a plugin, your
 * claude.ai account, your organization), one column per AI tool. Under each
 * name, how it runs in plain words; secret values never reach the page.
 * Servers managed elsewhere, and places an AI tool can't switch a server,
 * show a read-only switch with the reason in the Notes column.
 */
export function McpTable({ inventory, onTurn, pending }: { inventory: Inventory; onTurn?: OnTurnMcp; pending?: ReadonlySet<string> }) {
  const groups = inventory.mcpServers ?? [];
  if (groups.length === 0) return <p className="setup-empty">{copy.mcp.empty}</p>;
  return (
    <>
      <p className="setup-hint muted">
        {copy.setup.switchHint} {copy.mcp.legend}
      </p>
      <div className="setup-table-wrap">
        <table className="setup-table">
          <thead>
            <tr>
              <th scope="col" className="setup-c-name">
                {copy.setup.columns.name}
              </th>
              {inventory.harnesses.map((h) => (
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
          {groups.map((group) => (
            <Group key={group.id} group={group} harnesses={inventory.harnesses} onTurn={onTurn} pending={pending} />
          ))}
        </table>
      </div>
    </>
  );
}

function Group({ group, harnesses, onTurn, pending }: { group: McpGroup; harnesses: HarnessId[]; onTurn?: OnTurnMcp; pending?: ReadonlySet<string> }) {
  const { label, detail } = sourceWords(group.source);
  return (
    <tbody>
      <tr className="setup-group">
        <th scope="rowgroup" className="setup-c-name">
          <span className="setup-group-btn setup-group-static">
            <span className="setup-group-label">{label}</span>
            <span className="setup-group-n">
              <span aria-hidden="true">{group.items.length}</span>
              <span className="sr-only">, {copy.mcp.groupItems(group.items.length)}</span>
            </span>
          </span>
          <span className="setup-group-detail">
            {detail}
            {group.place && (
              <>
                {" · "}
                <span className="mono">{group.place.shown}</span>
              </>
            )}
          </span>
        </th>
        {harnesses.map((h) => (
          <td key={h} className="setup-c-h">
            <GroupState count={group.counts.find((c) => c.harness === h)} />
          </td>
        ))}
        <td className="setup-c-note" />
      </tr>
      {group.items.map((server) => (
        <Row key={server.id} server={server} harnesses={harnesses} onTurn={onTurn} pending={pending} />
      ))}
    </tbody>
  );
}

function GroupState({ count }: { count: GroupCount | undefined }) {
  if (count && count.of === 0 && count.managedElsewhere > 0) return <span className="muted setup-managed">{copy.setup.managedElsewhere}</span>;
  if (!count || count.of === 0) {
    return (
      <span className="muted setup-na">
        <span aria-hidden="true">–</span>
      </span>
    );
  }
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

function Row({ server, harnesses, onTurn, pending }: { server: McpServer; harnesses: HarnessId[]; onTurn?: OnTurnMcp; pending?: ReadonlySet<string> }) {
  const how = server.harnesses[0] ? transportWords(server.harnesses[0].transport) : "";
  const managed = server.harnesses.find((e) => e.managedBy)?.managedBy ?? null;
  // Each reason once, with the AI tool it's about.
  const reasons = server.harnesses.filter((e) => e.notPossible && !e.managedBy).map((e) => copy.mcp.notPossibleShort[e.notPossible!](copy.harness[e.harness]));
  // The variables it reads from the environment, each once: never a value.
  const variables = [...new Set(server.harnesses.flatMap((e) => e.needsSetup ?? []))];
  return (
    <tr className="setup-row">
      <td className="setup-c-name">
        <div className="setup-name">{server.name}</div>
        {how && (
          <div className="setup-desc mono" title={how}>
            {how}
          </div>
        )}
      </td>
      {harnesses.map((h) => (
        <td key={h} className="setup-c-h">
          <Cell server={server} harness={h} entry={server.harnesses.find((e) => e.harness === h)} onTurn={onTurn} busy={pending?.has(switchKey(server.id, h)) ?? false} />
        </td>
      ))}
      <td className="setup-c-note">
        {managed && <span className="pill-note">{managedWords(managed)}</span>}
        {variables.length > 0 && (
          <span className="pill-note" title={copy.mcp.needsSetupWhy(variables)}>
            {copy.mcp.needsSetup}
            <span className="sr-only">: {copy.mcp.needsSetupWhy(variables)}</span>
          </span>
        )}
        {reasons.length > 0 && (
          <span className="setup-unseen" aria-hidden="true">
            {reasons.map((reason) => (
              <span key={reason} className="pill-note">
                {reason}
              </span>
            ))}
          </span>
        )}
      </td>
    </tr>
  );
}

/**
 * One server in one AI tool: a switch showing its state. Read-only (but
 * readable, never greyed out) when it's managed elsewhere or the AI tool
 * can't switch it here; the reason is announced with it.
 */
function Cell({ server, harness, entry, onTurn, busy }: { server: McpServer; harness: HarnessId; entry: McpEntry | undefined; onTurn?: OnTurnMcp; busy: boolean }) {
  const tool = copy.harness[harness];
  const whyId = useId();
  if (!entry) {
    const why = copy.mcp.notSetUp(tool);
    return (
      <span className="setup-na" title={why}>
        <span aria-hidden="true">–</span>
        <span className="sr-only">{why}</span>
      </span>
    );
  }
  const on = entry.state === "on";
  const setting = entry.project;
  const inherited = setting !== undefined && setting.setHere === null && server.id.startsWith("settings/");
  const label = inherited ? copy.setup.inheritedLabel(server.name, tool) : copy.setup.switchLabel(server.name, tool);
  const why = entry.managedBy ? managedWords(entry.managedBy) : entry.notPossible ? copy.mcp.notPossible[entry.notPossible](tool) : null;
  if (!onTurn || why) {
    return (
      <>
        <button
          type="button"
          role="switch"
          aria-checked={on}
          aria-disabled="true"
          aria-label={label}
          aria-describedby={why ? whyId : undefined}
          title={why ?? undefined}
          className={`switch switch-sm is-readonly${inherited ? " is-inherited" : ""}`}
        >
          <SwitchFace on={on} />
        </button>
        {why && (
          <span id={whyId} className="sr-only">
            {why}
          </span>
        )}
      </>
    );
  }
  const control = (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-busy={busy || undefined}
      aria-label={label}
      className={`switch switch-sm${busy ? " is-busy" : ""}${inherited ? " is-inherited" : ""}`}
      onClick={(event) => {
        if (!busy) onTurn(server, harness, !on, event.currentTarget);
      }}
    >
      <SwitchFace on={on} />
    </button>
  );
  const sharing = setting?.setHere;
  if (!setting) return control;
  return (
    <span className="setup-cell">
      {control}
      {sharing && (
        <span className="setup-override">
          <span className={`storage storage-${sharing}`} title={copy.setup.sharingTitle[sharing]}>
            {copy.setup.sharing[sharing]}
          </span>
        </span>
      )}
    </span>
  );
}

function SwitchFace({ on }: { on: boolean }) {
  return (
    <>
      <span className="switch-track">
        <span className="switch-thumb" />
      </span>
      <span className="switch-text" aria-hidden="true">
        {on ? copy.setup.on : copy.setup.off}
      </span>
    </>
  );
}

/** How a server runs, in plain words, with secret values left out. */
export function transportWords(transport: McpTransport): string {
  const words = copy.mcp;
  switch (transport.kind) {
    case "command": {
      const parts = [words.runs([transport.command, ...transport.args].join(" "))];
      if (transport.env.length > 0) parts.push(`${words.given(transport.env.join(", "))} (${words.hidden})`);
      return parts.join(" · ");
    }
    case "url": {
      const parts = [words.talksTo(transport.url)];
      if (transport.protocol === "sse") parts.push(words.sse);
      if (transport.headers.length > 0) parts.push(`${words.sends(transport.headers.join(", "))} (${words.hidden})`);
      if (transport.tokenFrom) parts.push(words.tokenFrom(transport.tokenFrom));
      return parts.join(" · ");
    }
    case "unknown":
      return words.unknown;
  }
}

function managedWords(managed: NonNullable<McpEntry["managedBy"]>): string {
  switch (managed.kind) {
    case "plugin":
      return copy.mcp.managedBy.plugin(managed.plugin);
    case "claudeAiAccount":
      return copy.mcp.managedBy.claudeAiAccount;
    case "organization":
      return copy.mcp.managedBy.organization;
  }
}

function sourceWords(source: McpSource): { label: string; detail: string } {
  const words = copy.mcp.source;
  switch (source.kind) {
    case "settings":
      return { label: words.settings, detail: words.settingsDetail };
    case "project":
      return source.sharing === "justMe" ? { label: words.projectJustMe, detail: words.projectJustMeDetail } : { label: words.projectShared, detail: words.projectSharedDetail };
    case "plugin":
      return { label: words.plugin(source.plugin), detail: words.pluginDetail };
    case "claudeAi":
      return { label: words.claudeAi, detail: words.claudeAiDetail };
    case "organization":
      return { label: words.organization, detail: words.organizationDetail };
  }
}
