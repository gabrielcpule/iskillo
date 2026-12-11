import { createContext, useContext, useEffect, useId, useRef, useState } from "react";
import type { GroupCount, HarnessEntry, Inventory, InventoryItem, InventoryProblem, Listing, Source, SourceGroup } from "../bridge/core";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { switchable } from "../skillFilters";
import { useUpdateAvailable } from "../itemUpdates";
import type { BulkTurn } from "./BulkConfirm";
import { GroupSwitch } from "./GroupSwitch";
import { HarnessShape } from "./HarnessShape";

/** Groups bigger than this start collapsed, so 150 skills still read at a glance. */
const COLLAPSE_OVER = 20;

/** Turns `item` on or off in `harness`; `from` is the switch that asked. */
export type OnTurn = (item: InventoryItem, harness: HarnessId, on: boolean, from: HTMLElement) => void;

/** In a project: drops its own setting for `item` in `harness` ("Use Everywhere setting"). */
export type OnFollowEverywhere = (item: InventoryItem, harness: HarnessId, from: HTMLElement) => void;

/** The address of an item's page, for the link on its name. */
export type ItemHref = (item: InventoryItem) => string;

/** When set, each item's name links to its page. */
export const ItemHrefContext = createContext<ItemHref | null>(null);

/** Whether the table shows a project's view (pinned skills then say a pin is Everywhere only, #82). */
const InProjectContext = createContext(false);

/** The key of one switch: an item in one AI tool. */
export function switchKey(itemId: string, harness: HarnessId): string {
  return `${itemId}|${harness}`;
}

/** Makes the skills `itemIds` available in Codex (#37); `from` is the button that asked. */
export type OnMakeAvailable = (itemIds: string[], from: HTMLElement) => void;

/** Skills Orchestra keeps where Codex doesn't look, which "Make available in Codex" links in. */
export function toMakeAvailable(items: InventoryItem[]): InventoryItem[] {
  return items.filter((i) => !i.harnesses.some((e) => e.harness === "codex") && i.unseen?.some((u) => u.harness === "codex" && u.reason.kind === "orchestraFolder"));
}

/** Rows picked for a bulk change, by item id. */
export type Selection = { selected: ReadonlySet<string>; onSelect: (ids: string[], on: boolean) => void };

/**
 * The switchboard list: items grouped by Source, one column per AI tool.
 * Each group row says "x of y on" per AI tool and folds open or closed.
 * Each item's switch turns it on or off; items managed elsewhere show their
 * state but can't be switched here. With `bulk`, a group row's "x of y on" is
 * a switch for every skill shown in it (see GroupSwitch); with `selection`,
 * a checkbox column (kept in view with the names as the table scrolls
 * sideways) picks rows for the selection bar.
 */
export function InventoryTable({
  inventory,
  onTurn,
  onFollowEverywhere,
  pending,
  highlight,
  selection,
  bulk,
  openAll,
  onMakeAvailable,
}: {
  inventory: Inventory;
  onTurn?: OnTurn;
  onFollowEverywhere?: OnFollowEverywhere;
  pending?: ReadonlySet<string>;
  /** The item just installed: its group stays open and its row is marked. */
  highlight?: string | null;
  selection?: Selection;
  bulk?: BulkTurn;
  /** Every group open, whatever was folded (while filters narrow the list). */
  openAll?: boolean;
  /** Everywhere: a group Codex can't see at all offers "Make available in Codex". */
  onMakeAvailable?: OnMakeAvailable;
}) {
  const groups = inventory.skills;
  const [collapsed, setCollapsed] = useState<Set<string>>(
    () => new Set(groups.filter((g) => g.items.length > COLLAPSE_OVER && !g.items.some((i) => i.id === highlight)).map((g) => g.id)),
  );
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
    <InProjectContext.Provider value={inventory.scope !== "global"}>
      {onTurn && <p className="setup-hint muted">{copy.setup.switchHint}</p>}
      <div className="setup-table-wrap">
        <table className={`setup-table${selection ? " has-select" : ""}`}>
          <thead>
            <tr>
              {selection && (
                <th scope="col" className="setup-c-check">
                  <span className="sr-only">{copy.bulk.selectColumn}</span>
                </th>
              )}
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
            <Group key={group.id} group={group} harnesses={inventory.harnesses} open={openAll || !collapsed.has(group.id)} onToggle={() => toggle(group.id)} onTurn={onTurn} onFollowEverywhere={onFollowEverywhere} pending={pending} highlight={highlight} selection={selection} bulk={bulk} onMakeAvailable={onMakeAvailable} />
          ))}
        </table>
      </div>
      <Problems problems={inventory.problems} />
    </InProjectContext.Provider>
  );
}

function Group({ group, harnesses, open, onToggle, onTurn, onFollowEverywhere, pending, highlight, selection, bulk, onMakeAvailable }: { group: SourceGroup; harnesses: HarnessId[]; open: boolean; onToggle: () => void; onTurn?: OnTurn; onFollowEverywhere?: OnFollowEverywhere; pending?: ReadonlySet<string>; highlight?: string | null; selection?: Selection; bulk?: BulkTurn; onMakeAvailable?: OnMakeAvailable }) {
  const { label, detail } = sourceWords(group.source, group.id);
  const ids = group.items.map((i) => i.id);
  const picked = selection ? ids.filter((id) => selection.selected.has(id)).length : 0;
  return (
    <tbody>
      <tr className="setup-group">
        {selection && (
          <td className="setup-c-check">
            <Checkbox label={copy.bulk.selectGroup(label)} checked={picked === ids.length} mixed={picked > 0 && picked < ids.length} onChange={(on) => selection.onSelect(ids, on)} />
          </td>
        )}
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
        {harnesses.map((h) => {
          const switchableHere = bulk && onTurn ? group.items.filter((i) => switchable(i.harnesses.find((e) => e.harness === h))) : [];
          // Codex sees none of the group: link them all in, as one change (#37).
          const linkIn = onMakeAvailable && h === "codex" && !group.items.some((i) => i.harnesses.some((e) => e.harness === h)) ? toMakeAvailable(group.items) : [];
          return (
            <td key={h} className="setup-c-h" data-group-cell={`${group.id}|${h}`}>
              {linkIn.length > 0 && onMakeAvailable ? (
                <button type="button" className="btn btn-sm setup-make" aria-label={copy.makeAvailable.groupLabel(label, linkIn.length)} title={copy.makeAvailable.hint} onClick={(event) => onMakeAvailable(linkIn.map((i) => i.id), event.currentTarget)}>
                  {copy.makeAvailable.action}
                </button>
              ) : bulk && switchableHere.length > 0 ? (
                <GroupSwitch group={label} harness={h} items={switchableHere} bulk={bulk} />
              ) : (
                <GroupState count={group.counts.find((c) => c.harness === h)} unseen={group.items[0]?.unseen?.some((u) => u.harness === h) ? unseenWords(group.items[0], h) : undefined} />
              )}
            </td>
          );
        })}
        <td className="setup-c-note" />
      </tr>
      {open && group.items.map((item) => <Row key={item.id} item={item} source={group.source} harnesses={harnesses} onTurn={onTurn} onFollowEverywhere={onFollowEverywhere} pending={pending} isNew={item.id === highlight} selection={selection} />)}
    </tbody>
  );
}

/** A native checkbox; `mixed` shows a group that's partly picked. */
function Checkbox({ label, checked, mixed = false, onChange }: { label: string; checked: boolean; mixed?: boolean; onChange: (on: boolean) => void }) {
  const ref = useRef<HTMLInputElement>(null);
  useEffect(() => {
    if (ref.current) ref.current.indeterminate = mixed;
  }, [mixed]);
  return <input ref={ref} type="checkbox" className="select-box" aria-label={label} checked={checked} onChange={(event) => onChange(event.target.checked)} />;
}

/** "x of y on", with a read-only group switch (on, off or mixed), where nothing in the group can be switched here. */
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

function Row({ item, source, harnesses, onTurn, onFollowEverywhere, pending, isNew, selection }: { item: InventoryItem; source: Source; harnesses: HarnessId[]; onTurn?: OnTurn; onFollowEverywhere?: OnFollowEverywhere; pending?: ReadonlySet<string>; isNew?: boolean; selection?: Selection }) {
  const rowRef = useRef<HTMLTableRowElement>(null);
  useEffect(() => {
    if (isNew) rowRef.current?.scrollIntoView({ block: "center" });
  }, [isNew]);
  const description = [item.category && categoryWords(item.category), item.description].filter(Boolean).join(" · ");
  const itemHref = useContext(ItemHrefContext);
  const hasUpdate = useUpdateAvailable(item.id);
  const managed = item.harnesses.some((e) => e.placement === "managedElsewhere");
  // A pinned copy says so: Unpin is on its page (#82).
  const pinnedIn = item.harnesses.filter((e) => e.placement === "pinned").map((e) => copy.harness[e.harness]);
  // The AI tools that can't see it and say why.
  const unseenNotes = harnesses.filter((h) => !item.harnesses.some((e) => e.harness === h) && item.unseen?.some((u) => u.harness === h));
  const picked = selection?.selected.has(item.id) ?? false;
  return (
    <tr ref={rowRef} className={`setup-row${isNew ? " is-new" : ""}${picked ? " is-picked" : ""}`}>
      {selection && (
        <td className="setup-c-check">
          <Checkbox label={copy.bulk.selectRow(item.name)} checked={picked} onChange={(on) => selection.onSelect([item.id], on)} />
        </td>
      )}
      <td className="setup-c-name">
        <div className="setup-name">
          {itemHref ? <a className="setup-name-link" href={itemHref(item)}>{item.name}</a> : item.name}
          {isNew && <span className="pill-new">{copy.install.justInstalled}</span>}
          {hasUpdate && <span className="pill-update">{copy.itemUpdates.marker}</span>}
        </div>
        {description && (
          <div className="setup-desc" title={description}>
            {description}
          </div>
        )}
      </td>
      {harnesses.map((h) => (
        <td key={h} className="setup-c-h">
          <Cell item={item} harness={h} entry={item.harnesses.find((e) => e.harness === h)} onTurn={onTurn} onFollowEverywhere={onFollowEverywhere} busy={pending?.has(switchKey(item.id, h)) ?? false} />
        </td>
      ))}
      <td className="setup-c-note">
        {managed && source.kind === "plugin" && <span className="pill-note">{copy.setup.comesWithPlugin(source.plugin)}</span>}
        {pinnedIn.length > 0 && <span className="pill-note">{copy.setup.pinnedCopy(copy.check.list(pinnedIn))}</span>}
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
    case "pinned":
      return words.pinned(tool, reason.copy.shown);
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
function Cell({ item, harness, entry, onTurn, onFollowEverywhere, busy }: { item: InventoryItem; harness: HarnessId; entry: HarnessEntry | undefined; onTurn?: OnTurn; onFollowEverywhere?: OnFollowEverywhere; busy: boolean }) {
  const tool = copy.harness[harness];
  const whyId = useId();
  const listingId = useId();
  const inProject = useContext(InProjectContext);
  if (!entry) {
    const why = unseenWords(item, harness);
    const dash = (
      <span className="setup-na" title={why}>
        <span aria-hidden="true">–</span>
        <span className="sr-only">{why}</span>
      </span>
    );
    // The library's skill, where this AI tool uses a copy pinned Everywhere instead.
    if (inProject && item.unseen?.some((u) => u.harness === harness && u.reason.kind === "pinned")) {
      return (
        <span className="setup-cell">
          {dash}
          <PinnedEverywhere item={item} label={copy.setup.pinnedEverywhereLibrary(item.name, tool)} why={copy.setup.pinnedEverywhereLibraryWhy} />
        </span>
      );
    }
    return dash;
  }
  // A pinned copy keeps its state and switch in a project, and says the pin itself is Everywhere only;
  // once its library skill is uninstalled, its page offers Remove the copy instead of Unpin.
  const pinned =
    inProject && entry.placement === "pinned" ? (
      entry.libraryGone ? (
        <PinnedEverywhere item={item} label={copy.setup.pinnedEverywhereGone(item.name, tool)} why={copy.setup.pinnedEverywhereGoneWhy} />
      ) : (
        <PinnedEverywhere item={item} label={copy.setup.pinnedEverywhereCopy(item.name, tool)} why={copy.setup.pinnedEverywhereCopyWhy} />
      )
    ) : null;
  const on = entry.state === "on";
  // In a project: an outlined switch follows Everywhere; the project's own
  // settings (exceptions) are labelled with who they reach.
  const setting = entry.project;
  const inherited = setting !== undefined && setting.setHere === null;
  const label = inherited ? copy.setup.inheritedLabel(item.name, tool) : copy.setup.switchLabel(item.name, tool);
  const reason = entry.noSwitch ?? (setting?.switch.kind === "notPossible" ? setting.switch.reason : null);
  const notPossible = reason ? copy.setup.notPossible[reason](tool) : null;
  const listing = entry.listing ? <ListingNote listing={entry.listing} tool={tool} id={listingId} /> : null;
  const describedBy = [notPossible ? whyId : null, listing ? listingId : null].filter(Boolean).join(" ") || undefined;
  if (!onTurn || entry.placement === "managedElsewhere" || notPossible) {
    return (
      <>
        <button
          type="button"
          role="switch"
          aria-checked={on}
          aria-disabled="true"
          aria-label={label}
          aria-describedby={describedBy}
          title={notPossible ?? undefined}
          className={`switch switch-sm is-readonly${inherited ? " is-inherited" : ""}`}
        >
          <SwitchFace on={on} />
        </button>
        {listing}
        {pinned}
        {notPossible && (
          <span id={whyId} className="sr-only">
            {notPossible}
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
      aria-describedby={describedBy}
      className={`switch switch-sm${busy ? " is-busy" : ""}${inherited ? " is-inherited" : ""}`}
      onClick={(event) => {
        if (!busy) onTurn(item, harness, !on, event.currentTarget);
      }}
    >
      <SwitchFace on={on} />
    </button>
  );
  if (!setting)
    return listing ? (
      <span className="setup-cell">
        {control}
        {listing}
      </span>
    ) : (
      control
    );
  const sharing = setting.setHere;
  // The same wrapper either way, so the switch keeps focus when its exception
  // comes or goes.
  return (
    <span className="setup-cell">
      {control}
      {listing}
      {pinned}
      {sharing && (
      <span className="setup-override">
        <span className={`storage storage-${sharing}`} title={copy.setup.sharingTitle[sharing]}>
          <SharingIcon sharing={sharing} />
          {copy.setup.sharing[sharing]}
        </span>
        {onFollowEverywhere && (
          <button type="button" className="setup-reset" aria-label={copy.setup.useEverywhereLabel(item.name, tool)} onClick={(event) => onFollowEverywhere(item, harness, event.currentTarget)}>
            {copy.setup.useEverywhere}
          </button>
        )}
      </span>
      )}
    </span>
  );
}

/**
 * "Pinned Everywhere", in a project's view: a pin can't be set or changed for
 * one project (#82), so the cell says so and links to the skill's page, where
 * Unpin (or Remove the copy) is. `label` names the skill and the AI tool for
 * screen readers; `why` is the tooltip.
 */
function PinnedEverywhere({ item, label, why }: { item: InventoryItem; label: string; why: string }) {
  const itemHref = useContext(ItemHrefContext);
  return itemHref ? (
    <a className="pill-note setup-pinned" href={itemHref(item)} aria-label={label} title={why}>
      {copy.setup.pinnedEverywhere}
    </a>
  ) : (
    <span className="pill-note setup-pinned" title={why}>
      {copy.setup.pinnedEverywhere}
    </span>
  );
}

/** How Claude Code lists a skill that's on but not in full, in plain words beside its switch. */
export function ListingNote({ listing, tool, id }: { listing: Listing; tool: string; id: string }) {
  const detail = copy.setup.listingDetail[listing](tool);
  return (
    <span id={id} className="pill-note setup-listing" title={detail}>
      <span aria-hidden="true">{copy.setup.listing[listing]}</span>
      <span className="sr-only">{copy.setup.listingSpoken(copy.setup.listing[listing], detail)}</span>
    </span>
  );
}

/** Just me (a person) or Shared via git (a branching graph). Decorative: the tag's words carry the meaning. */
export function SharingIcon({ sharing }: { sharing: "justMe" | "sharedViaGit" }) {
  return sharing === "sharedViaGit" ? (
    <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
      <circle cx="3" cy="3" r="1.6" />
      <circle cx="3" cy="9" r="1.6" />
      <circle cx="9" cy="6" r="1.6" />
      <path d="M3 4.6v2.8M4.4 3.6 7.6 5.4" fill="none" strokeWidth="1.1" />
    </svg>
  ) : (
    <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true">
      <circle cx="6" cy="4" r="2.2" />
      <path d="M2 11c.4-2.4 2-3.6 4-3.6s3.6 1.2 4 3.6" />
    </svg>
  );
}

export function SwitchFace({ on }: { on: boolean }) {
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

/** A problem's key in a list. */
export function problemKey(p: InventoryProblem): string {
  switch (p.kind) {
    case "danglingLink":
      return p.link.path;
    case "unreadableFile":
      return p.file.path;
    case "pinnedCopyReplaced":
      return `pin:${p.harness}:${p.copy.path}`;
  }
}

/** A problem in plain words. */
export function problemWords(p: InventoryProblem): string {
  switch (p.kind) {
    case "danglingLink":
      return copy.setup.danglingLink(p.link.shown);
    case "unreadableFile":
      return copy.setup.unreadableFile(p.file.shown);
    case "pinnedCopyReplaced":
      return (p.replacedByLink ? copy.setup.pinnedCopyReplaced : copy.setup.pinnedCopyGone)(p.skill, copy.harness[p.harness], p.copy.shown);
  }
}

function Problems({ problems }: { problems: InventoryProblem[] }) {
  if (problems.length === 0) return null;
  return (
    <section className="setup-problems" aria-labelledby="setup-problems-title">
      <h3 id="setup-problems-title">{copy.setup.problemsHeading}</h3>
      <ul>
        {problems.map((p) => (
          <li key={problemKey(p)}>
            {p.kind === "danglingLink" ? (
              <>
                {copy.setup.danglingLink(p.link.shown)} <span className="mono muted">{p.target}</span>
              </>
            ) : p.kind === "unreadableFile" ? (
              <>
                {copy.setup.unreadableFile(p.file.shown)} <span className="muted">{p.reason}</span>
              </>
            ) : (
              problemWords(p)
            )}
          </li>
        ))}
      </ul>
    </section>
  );
}

/** The Source in plain words, with a short secondary line. */
export function sourceWords(source: Source, groupId: string): { label: string; detail: string } {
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
    case "project":
      return { label: words.project(groupId.replace(/^project:/, "")), detail: words.projectDetail };
  }
}

/** Orchestra's "01-data-tools" as "data tools". */
function categoryWords(category: string): string {
  return category.replace(/^\d+-/, "").replace(/-/g, " ");
}
