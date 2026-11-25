import { useState } from "react";
import type { GroupCount, HarnessEntry, Inventory, InventoryItem, InventoryProblem, Source, SourceGroup } from "../bridge/core";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { HarnessShape } from "./HarnessShape";

/** Groups bigger than this start collapsed, so 150 skills still read at a glance. */
const COLLAPSE_OVER = 20;

/** Turns `item` on or off in `harness`; `from` is the switch that asked. */
export type OnTurn = (item: InventoryItem, harness: HarnessId, on: boolean, from: HTMLElement) => void;

/** The key of one switch: an item in one AI tool. */
export function switchKey(itemId: string, harness: HarnessId): string {
  return `${itemId}|${harness}`;
}

/**
 * The switchboard list: items grouped by Source, one column per AI tool.
 * Each group row says "x of y on" per AI tool and folds open or closed.
 * Each item's switch turns it on or off; items managed elsewhere show their
 * state but can't be switched here. Group switches are read only for now.
 */
export function InventoryTable({ inventory, onTurn, pending }: { inventory: Inventory; onTurn?: OnTurn; pending?: ReadonlySet<string> }) {
  const groups = inventory.skills;
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set(groups.filter((g) => g.items.length > COLLAPSE_OVER).map((g) => g.id)));
  const toggle = (id: string) =>
    setCollapsed((now) => {
      const next = new Set(now);
      if (next.has(id)) next.delete(id);
      else next.add(id);
      return next;
    });

  if (groups.length === 0) {
    return (
      <>
        <p className="setup-empty">{copy.setup.empty}</p>
        <Problems problems={inventory.problems} />
      </>
    );
  }

  return (
    <>
      {onTurn && <p className="setup-hint muted">{copy.setup.switchHint}</p>}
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
            <Group key={group.id} group={group} harnesses={inventory.harnesses} open={!collapsed.has(group.id)} onToggle={() => toggle(group.id)} onTurn={onTurn} pending={pending} />
          ))}
        </table>
      </div>
      <Problems problems={inventory.problems} />
    </>
  );
}

function Group({ group, harnesses, open, onToggle, onTurn, pending }: { group: SourceGroup; harnesses: HarnessId[]; open: boolean; onToggle: () => void; onTurn?: OnTurn; pending?: ReadonlySet<string> }) {
  const { label, detail } = sourceWords(group.source);
  return (
    <tbody>
      <tr className="setup-group">
        <th scope="rowgroup" className="setup-c-name">
          <button type="button" className="setup-group-btn" aria-expanded={open} onClick={onToggle}>
            <span className={`setup-caret ${open ? "is-open" : ""}`} aria-hidden="true">
              ▸
            </span>
            <span className="setup-group-label">{label}</span>
            <span className="setup-group-n">
              <span aria-hidden="true">{group.items.length}</span>
              <span className="sr-only">, {copy.setup.groupItems(group.items.length)}</span>
            </span>
          </button>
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
            <GroupState count={group.counts.find((c) => c.harness === h)} unseen={group.items[0]?.unseen?.some((u) => u.harness === h) ? unseenWords(group.items[0], h) : undefined} />
          </td>
        ))}
        <td className="setup-c-note" />
      </tr>
      {open && group.items.map((item) => <Row key={item.id} item={item} source={group.source} harnesses={harnesses} onTurn={onTurn} pending={pending} />)}
    </tbody>
  );
}

/** "x of y on", with a read-only group switch: on, off or mixed. */
function GroupState({ count, unseen }: { count: GroupCount | undefined; unseen?: string }) {
  if (!count || (count.of === 0 && count.managedElsewhere > 0)) {
    return <span className="muted setup-managed">{copy.setup.managedElsewhere}</span>;
  }
  if (count.of === 0) {
    return (
      <span className="muted setup-na" title={unseen}>
        <span aria-hidden="true">–</span>
        {unseen && <span className="sr-only">{unseen}</span>}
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

function Row({ item, source, harnesses, onTurn, pending }: { item: InventoryItem; source: Source; harnesses: HarnessId[]; onTurn?: OnTurn; pending?: ReadonlySet<string> }) {
  const description = [item.category && categoryWords(item.category), item.description].filter(Boolean).join(" · ");
  const managed = item.harnesses.some((e) => e.placement === "managedElsewhere");
  // The AI tools that can't see it and say why.
  const unseenNotes = harnesses.filter((h) => !item.harnesses.some((e) => e.harness === h) && item.unseen?.some((u) => u.harness === h));
  return (
    <tr className="setup-row">
      <td className="setup-c-name">
        <div className="setup-name">{item.name}</div>
        {description && (
          <div className="setup-desc" title={description}>
            {description}
          </div>
        )}
      </td>
      {harnesses.map((h) => (
        <td key={h} className="setup-c-h">
          <Cell item={item} harness={h} entry={item.harnesses.find((e) => e.harness === h)} onTurn={onTurn} busy={pending?.has(switchKey(item.id, h)) ?? false} />
        </td>
      ))}
      <td className="setup-c-note">
        {managed && source.kind === "plugin" && <span className="pill-note">{copy.setup.comesWithPlugin(source.plugin)}</span>}
        {/* Each tool's dash already says why to screen readers; this is the same note, visible. */}
        {unseenNotes.length > 0 && (
          <span className="setup-unseen" aria-hidden="true">
            {unseenNotes.map((h) => (
              <span key={h} className="pill-note">
                {unseenWords(item, h)}
              </span>
            ))}
          </span>
        )}
      </td>
    </tr>
  );
}

/** Why `harness` can't see `item`, in plain words. */
function unseenWords(item: InventoryItem, harness: HarnessId): string {
  const tool = copy.harness[harness];
  const reason = item.unseen?.find((u) => u.harness === harness)?.reason;
  const words = copy.setup.unseen;
  switch (reason?.kind) {
    case "orchestraFolder":
      return words.orchestraFolder(tool);
    case "plugin":
      return words.plugin(tool, copy.harness[reason.harness]);
    case "onlyIn":
      return words.onlyIn(tool, reason.folder.shown);
    default:
      return copy.setup.notSeen(tool);
  }
}

/**
 * One item in one AI tool: a switch showing its state. Pressing it turns the
 * item on or off. An item managed elsewhere (or a table without `onTurn`)
 * can't be switched here, so its switch is announced as unavailable but stays
 * readable (no greying out). While a change is being written the switch is
 * busy and ignores presses.
 */
function Cell({ item, harness, entry, onTurn, busy }: { item: InventoryItem; harness: HarnessId; entry: HarnessEntry | undefined; onTurn?: OnTurn; busy: boolean }) {
  const tool = copy.harness[harness];
  if (!entry) {
    const why = unseenWords(item, harness);
    return (
      <span className="setup-na" title={why}>
        <span aria-hidden="true">–</span>
        <span className="sr-only">{why}</span>
      </span>
    );
  }
  const on = entry.state === "on";
  if (!onTurn || entry.placement === "managedElsewhere") {
    return (
      <button type="button" role="switch" aria-checked={on} aria-disabled="true" aria-label={copy.setup.switchLabel(item.name, tool)} className="switch switch-sm is-readonly">
        <SwitchFace on={on} />
      </button>
    );
  }
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-busy={busy || undefined}
      aria-label={copy.setup.switchLabel(item.name, tool)}
      className={`switch switch-sm${busy ? " is-busy" : ""}`}
      onClick={(event) => {
        if (!busy) onTurn(item, harness, !on, event.currentTarget);
      }}
    >
      <SwitchFace on={on} />
    </button>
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

function Problems({ problems }: { problems: InventoryProblem[] }) {
  if (problems.length === 0) return null;
  return (
    <section className="setup-problems" aria-labelledby="setup-problems-title">
      <h3 id="setup-problems-title">{copy.setup.problemsHeading}</h3>
      <ul>
        {problems.map((p) => (
          <li key={p.kind === "danglingLink" ? p.link.path : p.file.path}>
            {p.kind === "danglingLink" ? (
              <>
                {copy.setup.danglingLink(p.link.shown)} <span className="mono muted">{p.target}</span>
              </>
            ) : (
              <>
                {copy.setup.unreadableFile(p.file.shown)} <span className="muted">{p.reason}</span>
              </>
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The Source in plain words, with a short secondary line. */
function sourceWords(source: Source): { label: string; detail: string } {
  const words = copy.setup.source;
  switch (source.kind) {
    case "npxSkills":
      return { label: words.npxSkills(source.repository), detail: words.npxSkillsDetail };
    case "library":
      return { label: words.library, detail: words.libraryDetail };
    case "orchestra":
      return { label: words.orchestra, detail: words.orchestraDetail };
    case "folder":
      return { label: words.folder, detail: words.folderDetail };
    case "plugin":
      return { label: words.plugin(source.plugin), detail: words.pluginDetail };
  }
}

/** Orchestra's "01-data-tools" as "data tools". */
function categoryWords(category: string): string {
  return category.replace(/^\d+-/, "").replace(/-/g, " ");
}
