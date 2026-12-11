import { useEffect, useId, useState, type KeyboardEvent, type ReactNode } from "react";
import { itemDetail, type Compatibility, type DetailCell, type DetailFailure, type ItemDetail, type PinAction, type PinState, type PlanNote, type Reach, type RowPlace, type Sharing, type UnseenReason } from "../bridge/core";
import type { PageProps } from "../App";
import { focusWhenShown, planNoteWords, useChanges } from "../changes";
import { HarnessShape } from "../components/HarnessShape";
import { ListingNote, SharingIcon, sourceWords } from "../components/InventoryTable";
import { copy } from "../copy";
import { UninstallDialog } from "../dialogs/UninstallDialog";
import type { HarnessId } from "../harness";
import { hrefFor } from "../routes";
import { pinWords } from "../pins";
import { PageFrame } from "../shell/PageFrame";
import { ReviewUpdateDialog } from "../dialogs/ReviewUpdateDialog";

type Loaded = { state: "loading" } | { state: "found"; detail: ItemDetail } | { state: "failed"; failure: DetailFailure };

const words = copy.detail;

/**
 * An item's page (Item detail A, matrix first): a header with what it is and
 * where it came from ("Review update" when an Update is known, opening the
 * v0.2 placeholder; "Auto-updates via Claude Code" for a plugin Claude Code
 * keeps current), then an AI
 * tool × place grid of switches (Everywhere, each project, worktrees
 * following their project), arrow keys moving between cells. Column headers
 * carry only Compatibility; how it gets to each AI tool is a plain note
 * below. Inherited cells are outlined and only a project's own settings carry
 * text. Uninstall, with its impact preview, is at the foot (#33); Pin
 * under Advanced (#26).
 */
export function ItemDetailPage({ params }: PageProps) {
  const id = params.get("id") ?? "";
  const project = params.get("project");
  const changes = useChanges();
  const loaded = useDetail(id, project, changes.version);

  const crumbs = (name: string | null) => (
    <nav className="crumbs" aria-label={words.crumbLabel}>
      <a href={hrefFor("setup")}>{copy.nav.setup}</a>
      <span aria-hidden="true">/</span>
      <span>{name ?? words.pageTitle}</span>
    </nav>
  );

  if (loaded.state !== "found") {
    const gone = loaded.state === "failed" && loaded.failure.kind === "not-found";
    return (
      <PageFrame title={gone ? words.goneTitle : words.pageTitle} crumbs={crumbs(null)}>
        {loaded.state === "loading" && (
          <p className="muted" role="status">
            {words.loading}
          </p>
        )}
        {gone && (
          <div className="detail-gone">
            <p className="muted">{words.goneBody}</p>
            <p className="detail-gone-actions">
              <a className="btn btn-primary" href={hrefFor("activity")}>
                {words.openActivity}
              </a>
              <a className="btn" href={hrefFor("setup")}>
                {words.backToSetup}
              </a>
            </p>
          </div>
        )}
        {loaded.state === "failed" && loaded.failure.kind === "desktop-only" && <p className="muted">{words.outsideDesktopApp}</p>}
        {loaded.state === "failed" && loaded.failure.kind === "other" && (
          <p className="setup-failed" role="alert">
            {words.failed(loaded.failure.message)}
          </p>
        )}
      </PageFrame>
    );
  }

  return <Detail detail={loaded.detail} crumbs={crumbs(loaded.detail.item.name)} />;
}

function Detail({ detail, crumbs }: { detail: ItemDetail; crumbs: ReactNode }) {
  const { item } = detail;
  const changes = useChanges();
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  const [saveAs, setSaveAs] = useState<Sharing>("justMe");
  const [reviewing, setReviewing] = useState(false);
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

  const projectRows = detail.rows.filter((row) => row.place.kind === "project");
  // Offer Shared via git only where an AI tool can save either way in a project.
  const canChooseSharing = projectRows.some((row) => row.cells.some((c) => c.entry?.project?.switch.kind === "saves" && c.entry.project.switch.choices.length > 1));
  const codexEverywhereOnly = projectRows.some((row) => row.cells.some((c) => c.harness === "codex" && c.entry?.project?.switch.kind === "notPossible"));
  const { label: sourceLabel } = sourceWords(detail.source, detail.groupId);
  const meta = [words.from(sourceLabel), detail.version?.version && words.version(detail.version.version), detail.version?.commit && words.commit(detail.version.commit), detail.version?.updatedAt && words.updated(words.date(detail.version.updatedAt))].filter(Boolean).join(", ");
  const managed = detail.managedElsewhere;

  const onTurn = (cell: DetailCell, place: RowPlace, from: HTMLElement) => {
    const entry = cell.entry!;
    const folder = place.kind === "project" ? place.folder.path : null;
    const sw = entry.project?.switch;
    const sharing = folder && sw?.kind === "saves" && sw.choices.includes(saveAs) ? saveAs : null;
    busy(`${rowKey(place)}|${cell.harness}`, changes.turn(item.id, cell.harness, entry.state !== "on", from, folder, sharing));
  };
  const onMakeAvailable = (cell: DetailCell, from: HTMLElement) => {
    const at = { r: from.dataset.r, c: from.dataset.c };
    busy(
      `everywhere|${cell.harness}`,
      changes.makeAvailable([item.id], from).then((made) => {
        // The button turns into Codex's switch: focus goes to it.
        if (made) focusWhenShown(`.detail-grid [data-r="${at.r}"][data-c="${at.c}"][role="switch"]`, from);
      }),
    );
  };
  const onFollowEverywhere = (cell: DetailCell, place: RowPlace, from: HTMLElement) => {
    if (place.kind !== "project") return;
    // The button goes away with the exception: focus moves to the switch next to it.
    const target = from.closest(".detail-cell")?.querySelector<HTMLElement>('[role="switch"]') ?? from;
    busy(`${rowKey(place)}|${cell.harness}`, changes.followEverywhere(item.id, cell.harness, place.folder.path, target));
    target.focus();
  };

  return (
    <PageFrame title={item.name} crumbs={crumbs} wide>
      <div className="detail">
        <header className="detail-head">
          <div className="detail-head-main">
            <span className="detail-kind">{words.kind[item.kind]}</span>
            {item.description && <p className="detail-lede">{item.description}</p>}
            <p className="detail-meta">{meta}.</p>
          </div>
          {detail.update?.kind === "available" && (
            <div className="detail-head-actions">
              <button type="button" className="btn btn-primary" onClick={() => setReviewing(true)}>
                {words.reviewUpdate}
              </button>
              <p className="detail-hint">{words.updateHint(detail.update.version)}</p>
            </div>
          )}
          {detail.update?.kind === "autoUpdates" && (
            <div className="detail-head-actions">
              <p className="detail-hint">{words.autoUpdates}</p>
            </div>
          )}
        </header>

        {managed && (
          <p className="detail-managed">
            <b>{words.managedTitle}</b> {managed.kind === "installer" ? words.managed.orchestra : words.managed.plugin(managed.plugin)}
          </p>
        )}

        <p className="setup-legend detail-legend" id="detail-legend">
          <span className="switch switch-sm is-inherited setup-legend-switch" aria-hidden="true">
            <span className="switch-track">
              <span className="switch-thumb" />
            </span>
          </span>
          {words.legend}
        </p>
        {projectRows.length > 0 && detail.harnesses.includes("opencode") && <p className="setup-notice">{copy.setup.opencodeNotice}</p>}
        {canChooseSharing && <SaveAs value={saveAs} onChange={setSaveAs} />}

        <Grid detail={detail} pending={pending} onTurn={onTurn} onFollowEverywhere={onFollowEverywhere} onMakeAvailable={onMakeAvailable} />

        <section className="detail-notes" aria-label={words.notesLabel}>
          {detail.harnesses.map((h) => (
            <Note key={h} detail={detail} harness={h} codexEverywhereOnly={h === "codex" && codexEverywhereOnly} />
          ))}
        </section>

        <section className="detail-foot" aria-labelledby="detail-remove-h">
          <h2 id="detail-remove-h">{words.removeHeading}</h2>
          <Uninstall detail={detail} />
        </section>
      </div>
      {reviewing && detail.update?.kind === "available" && <ReviewUpdateDialog name={item.name} version={detail.update.version} link={detail.update.link} onClose={() => setReviewing(false)} />}
    </PageFrame>
  );
}

/** Just me or Shared via git, for project changes in AI tools that can save either way. */
function SaveAs({ value, onChange }: { value: Sharing; onChange: (sharing: Sharing) => void }) {
  const hint = useId();
  return (
    <fieldset className="detail-save-as" aria-describedby={hint}>
      <legend>{words.saveAs}</legend>
      {(["justMe", "sharedViaGit"] as const).map((sharing) => (
        <label key={sharing} className={`detail-seg${value === sharing ? " is-on" : ""}`} title={copy.setup.sharingTitle[sharing]}>
          <input type="radio" name="detail-save-as" value={sharing} checked={value === sharing} onChange={() => onChange(sharing)} />
          <SharingIcon sharing={sharing} />
          {copy.setup.sharing[sharing]}
        </label>
      ))}
      <span id={hint} className="detail-hint">
        {words.saveAsHint}
      </span>
    </fieldset>
  );
}

function rowKey(place: RowPlace): string {
  return place.kind === "everywhere" ? "everywhere" : place.folder.path;
}

/** Arrow keys, Home and End move focus between cells; one cell is in the tab order at a time. */
function useRovingGrid(rows: number, cols: number) {
  const [pos, setPos] = useState({ r: 0, c: 0 });
  const onKeyDown = (event: KeyboardEvent<HTMLElement>) => {
    const target = event.target as HTMLElement;
    if (target.dataset.r === undefined) return;
    let r = Number(target.dataset.r);
    let c = Number(target.dataset.c);
    if (event.key === "ArrowRight") c = Math.min(cols - 1, c + 1);
    else if (event.key === "ArrowLeft") c = Math.max(0, c - 1);
    else if (event.key === "ArrowDown") r = Math.min(rows - 1, r + 1);
    else if (event.key === "ArrowUp") r = Math.max(0, r - 1);
    else if (event.key === "Home") c = 0;
    else if (event.key === "End") c = cols - 1;
    else return;
    event.preventDefault();
    setPos({ r, c });
    event.currentTarget.querySelector<HTMLElement>(`[data-r="${r}"][data-c="${c}"]`)?.focus();
  };
  const cellProps = (r: number, c: number) => ({
    "data-r": r,
    "data-c": c,
    tabIndex: pos.r === r && pos.c === c ? 0 : -1,
    onFocus: () => setPos({ r, c }),
  });
  return { onKeyDown, cellProps };
}

type CellProps = ReturnType<ReturnType<typeof useRovingGrid>["cellProps"]>;

function Grid({ detail, pending, onTurn, onFollowEverywhere, onMakeAvailable }: { detail: ItemDetail; pending: ReadonlySet<string>; onTurn: (cell: DetailCell, place: RowPlace, from: HTMLElement) => void; onFollowEverywhere: (cell: DetailCell, place: RowPlace, from: HTMLElement) => void; onMakeAvailable: OnMakeAvailable }) {
  const grid = useRovingGrid(detail.rows.length, detail.harnesses.length);
  return (
    <div className="detail-grid-wrap">
      <table className="detail-grid" role="grid" aria-describedby="detail-legend" onKeyDown={grid.onKeyDown}>
        <caption className="sr-only">{words.gridCaption(detail.item.name)}</caption>
        <thead>
          <tr role="row">
            <th role="columnheader" scope="col" className="detail-corner">
              {words.where}
            </th>
            {detail.harnesses.map((h) => (
              <th role="columnheader" scope="col" key={h} className="detail-col">
                <span className="htoken">
                  <span className="htoken-tile">
                    <HarnessShape id={h} size={13} />
                  </span>
                  {copy.harness[h]}
                </span>
                <CompatBadge compatibility={compatibilityOf(detail, h)} />
              </th>
            ))}
          </tr>
        </thead>
        <tbody>
          {detail.rows.map((row, r) => (
            <tr role="row" key={rowKey(row.place)} className={`detail-row is-${row.place.kind}`}>
              <th role="rowheader" scope="row" className="detail-rowh">
                <span className="detail-row-label">{row.place.kind === "everywhere" ? copy.setup.everywhere : row.place.name}</span>
                <span className="detail-row-sub">{row.place.kind === "everywhere" ? words.everywhereSub : row.place.kind === "worktree" ? words.worktreeSub(row.place.follows) : row.place.folder.shown}</span>
              </th>
              {row.cells.map((cell, c) => (
                <GridCell key={cell.harness} detail={detail} cell={cell} place={row.place} focus={grid.cellProps(r, c)} busy={pending.has(`${rowKey(row.place)}|${cell.harness}`)} onTurn={onTurn} onFollowEverywhere={onFollowEverywhere} onMakeAvailable={onMakeAvailable} />
              ))}
            </tr>
          ))}
        </tbody>
      </table>
    </div>
  );
}

function compatibilityOf(detail: ItemDetail, harness: HarnessId): Compatibility {
  return detail.compatibility.find((c) => c.harness === harness)?.compatibility ?? { level: "works" };
}

function CompatBadge({ compatibility }: { compatibility: Compatibility }) {
  return <span className={`compat compat-${compatibility.level}`}>{words.compat[compatibility.level]}</span>;
}

/** Makes the item available in the cell's AI tool (Codex); `from` is the button that asked. */
type OnMakeAvailable = (cell: DetailCell, from: HTMLElement) => void;

/** Codex's Everywhere cell of a skill Orchestra keeps where Codex doesn't look. */
function canMakeAvailable(cell: DetailCell, place: RowPlace): boolean {
  return place.kind === "everywhere" && cell.harness === "codex" && cell.unseen?.kind === "orchestraFolder";
}

/** Why `harness` can't use the item, as a sentence. */
function unseenWords(reason: UnseenReason | null, harness: HarnessId): string {
  const tool = copy.harness[harness];
  switch (reason?.kind) {
    case "orchestraFolder":
      return words.unsupported.orchestraFolder(tool);
    case "plugin":
      return words.unsupported.plugin(tool, copy.harness[reason.harness]);
    case "onlyIn":
      return words.unsupported.onlyIn(tool, reason.folder.shown);
    case "pinned":
      return words.unsupported.pinned(tool, reason.copy.shown);
    default:
      return copy.setup.notSeen(tool);
  }
}

/**
 * One AI tool in one place. A dash with the reason where it can't use the
 * item; a read-only switch in a worktree (it follows its project), where the
 * AI tool can't switch it for one project (Codex, ADR 0008) or where
 * something else manages it; otherwise a switch, outlined when it follows
 * Everywhere, tagged Just me / Shared via git with "Use Everywhere setting"
 * when it's the project's own setting.
 */
function GridCell({ detail, cell, place, focus, busy, onTurn, onFollowEverywhere, onMakeAvailable }: { detail: ItemDetail; cell: DetailCell; place: RowPlace; focus: CellProps; busy: boolean; onTurn: (cell: DetailCell, place: RowPlace, from: HTMLElement) => void; onFollowEverywhere: (cell: DetailCell, place: RowPlace, from: HTMLElement) => void; onMakeAvailable: OnMakeAvailable }) {
  const tool = copy.harness[cell.harness];
  const where = place.kind === "everywhere" ? words.everywhereWhere : place.name;
  const whyId = useId();
  const listingId = useId();
  const entry = cell.entry;
  if (!entry && canMakeAvailable(cell, place)) {
    // Orchestra keeps it where Codex doesn't look: link it in (#37).
    const m = copy.makeAvailable;
    return (
      <td role="gridcell" className="detail-cell is-na">
        <button type="button" {...focus} className="btn btn-sm detail-make" aria-label={m.cellLabel(detail.item.name)} aria-describedby={whyId} aria-disabled={busy || undefined} onClick={(event) => !busy && onMakeAvailable(cell, event.currentTarget)}>
          {m.action}
        </button>
        <span id={whyId} className="sr-only">
          {m.whyAndHint(unseenWords(cell.unseen, cell.harness), m.hint)}
        </span>
      </td>
    );
  }
  if (!entry) {
    const why = unseenWords(cell.unseen, cell.harness);
    return (
      <td role="gridcell" className="detail-cell is-na">
        <span {...focus} role="img" className="detail-na" aria-label={words.cellUnseen(tool, where, why)} title={why}>
          <span aria-hidden="true">–</span>
        </span>
      </td>
    );
  }
  const on = entry.state === "on";
  if (place.kind === "worktree") {
    return (
      <td role="gridcell" className="detail-cell is-follows">
        <button type="button" {...focus} role="switch" aria-checked={on} aria-disabled="true" aria-label={words.cellFollows(tool, where, on, place.follows)} className="switch switch-sm is-readonly is-inherited">
          <SwitchFace on={on} showText={false} />
        </button>
      </td>
    );
  }
  const setting = entry.project;
  const inherited = setting !== undefined && setting.setHere === null;
  const reason = entry.noSwitch ?? (setting?.switch.kind === "notPossible" ? setting.switch.reason : null);
  const notPossible = reason === null ? null : reason === "codexSwitchesAreEverywhere" ? words.codexEverywhereOnly : copy.setup.notPossible[reason](tool);
  const managed = entry.placement === "managedElsewhere";
  const listing = entry.listing ? <ListingNote listing={entry.listing} tool={tool} id={listingId} /> : null;
  const describedBy = [notPossible ? whyId : null, listing ? listingId : null].filter(Boolean).join(" ") || undefined;
  if (notPossible || managed) {
    return (
      <td role="gridcell" className={`detail-cell${inherited ? " is-inherited" : ""}`}>
        <button
          type="button"
          {...focus}
          role="switch"
          aria-checked={on}
          aria-disabled="true"
          aria-label={managed ? words.cellManaged(tool, where) : inherited ? words.cellInherited(tool, where) : words.cellLabel(tool, where)}
          aria-describedby={describedBy}
          title={notPossible ?? undefined}
          className={`switch switch-sm is-readonly${inherited ? " is-inherited" : ""}`}
        >
          <SwitchFace on={on} showText={!inherited} />
        </button>
        {listing}
        {notPossible && (
          <span id={whyId} className="sr-only">
            {notPossible}
          </span>
        )}
      </td>
    );
  }
  const sharing = setting?.setHere ?? null;
  return (
    <td role="gridcell" className={`detail-cell${inherited ? " is-inherited" : ""}${sharing ? " is-exception" : ""}`}>
      <span className="detail-cell-in">
        <button
          type="button"
          {...focus}
          role="switch"
          aria-checked={on}
          aria-busy={busy || undefined}
          aria-label={inherited ? words.cellInherited(tool, where) : words.cellLabel(tool, where)}
          aria-describedby={describedBy}
          className={`switch switch-sm${busy ? " is-busy" : ""}${inherited ? " is-inherited" : ""}`}
          onClick={(event) => {
            if (!busy) onTurn(cell, place, event.currentTarget);
          }}
        >
          <SwitchFace on={on} showText={!inherited} />
        </button>
        {listing}
        {sharing && (
          <span className="setup-override">
            <span className={`storage storage-${sharing}`} title={copy.setup.sharingTitle[sharing]}>
              <SharingIcon sharing={sharing} />
              {copy.setup.sharing[sharing]}
            </span>
            <button type="button" className="setup-reset" aria-label={copy.setup.useEverywhereLabel(detail.item.name, `${tool} in ${where}`)} onClick={(event) => onFollowEverywhere(cell, place, event.currentTarget)}>
              {copy.setup.useEverywhere}
            </button>
          </span>
        )}
      </span>
    </td>
  );
}

function SwitchFace({ on, showText }: { on: boolean; showText: boolean }) {
  return (
    <>
      <span className="switch-track">
        <span className="switch-thumb" />
      </span>
      {showText && (
        <span className="switch-text" aria-hidden="true">
          {on ? copy.setup.on : copy.setup.off}
        </span>
      )}
    </>
  );
}

/** How the item gets to one AI tool, in plain words, with what Compatibility found and Advanced (Pin, #26). */
function Note({ detail, harness, codexEverywhereOnly }: { detail: ItemDetail; harness: HarnessId; codexEverywhereOnly: boolean }) {
  const tool = copy.harness[harness];
  const compatibility = compatibilityOf(detail, harness);
  const reach = detail.reach.find((r) => r.harness === harness)?.reach;
  const everywhere = detail.rows.find((row) => row.place.kind === "everywhere") ?? detail.rows[0];
  const entry = everywhere?.cells.find((c) => c.harness === harness)?.entry ?? null;
  const switchable = entry !== null && entry.placement !== "managedElsewhere" && !entry.noSwitch;
  const pin = detail.pins?.find((p) => p.harness === harness)?.pin;
  return (
    <div className="detail-note">
      <h3 className="htoken detail-note-h">
        <span className="htoken-tile">
          <HarnessShape id={harness} size={13} />
        </span>
        {tool}
      </h3>
      <p>{compatibility.level === "unsupported" ? unseenWords(compatibility.reason, harness) : reach ? reachWords(reach, harness, detail) : null}</p>
      {compatibility.level === "partial" &&
        compatibility.reasons.map((reason) => (
          <p key={reason} className="detail-hint">
            {words.partial[reason]}
          </p>
        ))}
      {reach && "through" in reach && reach.through.length > 1 && <p className="detail-hint">{words.reach.seenTwice(tool, reach.through.length)}</p>}
      {codexEverywhereOnly && <p className="detail-hint">{words.codexEverywhereOnly}</p>}
      {switchable && <p className="detail-hint">{copy.takesEffect[harness]}</p>}
      {pin && (pin.state === "pinned" || pin.state === "libraryGone" || compatibility.level !== "unsupported") && <Advanced item={detail.item} harness={harness} pin={pin} />}
    </div>
  );
}

/**
 * Advanced, for one AI tool (#26): pinned (since when, where the copy is,
 * and Unpin), Pin a copy, a pin whose copy npx skills replaced (Pin again,
 * Forget this pin), a pinned copy whose library skill was uninstalled
 * (Remove the copy, #82), or why Pin isn't available here. Claude Code's
 * says up front that npx skills update and remove replace a pinned copy,
 * and a pin says up front what its copy leaves out.
 */
function Advanced({ item, harness, pin }: { item: ItemDetail["item"]; harness: HarnessId; pin: PinState }) {
  const tool = copy.harness[harness];
  const changes = useChanges();
  const hint = useId();
  const [busy, setBusy] = useState(false);
  const run = (on: PinAction, from: HTMLElement) => {
    if (busy) return;
    setBusy(true);
    void changes.pin(item.id, harness, on, from).finally(() => setBusy(false));
  };
  const holds = words.pinHolds[harness];
  // What the pin's plan says besides what pinHolds already does.
  const notes = (planned: PlanNote[] | undefined) =>
    (planned ?? [])
      .filter((note) => note.kind !== "npxSkillsReplacesPin")
      .map((note, n) => (
        <p key={n} className="detail-hint">
          {planNoteWords(note)}
        </p>
      ));
  const button = (label: string, name: string, on: PinAction, refused: unknown = null) => (
    <button
      type="button"
      className="btn btn-sm"
      aria-label={name}
      aria-describedby={hint}
      aria-disabled={refused || busy ? "true" : undefined}
      aria-busy={busy || undefined}
      onClick={(e) => !refused && run(on, e.currentTarget)}
    >
      {label}
    </button>
  );
  return (
    <details className="detail-adv" aria-label={words.advancedLabel(tool)}>
      <summary>{words.advanced}</summary>
      {pin.state === "pinned" ? (
        <>
          <p className="detail-hint">{words.pinnedSince(words.date(pin.since), pin.copy.shown)}</p>
          {holds && <p className="detail-hint">{holds}</p>}
          <p id={hint} className="detail-hint">
            {pin.unpin ? words.unpinUnavailable(pinWords(pin.unpin)) : words.unpinBody(tool)}
          </p>
          {button(words.unpin, words.unpinLabel(item.name, tool), false, pin.unpin)}
        </>
      ) : pin.state === "available" ? (
        <>
          <p id={hint} className="detail-hint">
            {words.pinBody(tool)}
          </p>
          {holds && <p className="detail-hint">{holds}</p>}
          {notes(pin.notes)}
          {button(words.pin, words.pinLabel(item.name, tool), true)}
        </>
      ) : pin.state === "libraryGone" ? (
        <>
          <p className="detail-hint">{words.pinLibraryGone(tool, words.date(pin.since), pin.copy.shown, pin.library.shown)}</p>
          <p id={hint} className="detail-hint">
            {pin.remove ? words.removeCopyUnavailable(pinWords(pin.remove)) : words.removeCopyBody(tool)}
          </p>
          {button(words.removeCopy, words.removeCopyLabel(item.name, tool), "remove", pin.remove)}
        </>
      ) : pin.state === "replaced" ? (
        <>
          <p className="detail-hint" role="note">
            {(pin.replacedByLink ? words.pinReplaced : words.pinGone)(tool, pin.copy.shown)}
          </p>
          <p id={hint} className="detail-hint">
            {pin.pinAgain ? words.pinUnavailable(pinWords(pin.pinAgain)) : words.pinReplacedSince(words.date(pin.since))}
          </p>
          {!pin.pinAgain && notes(pin.notes)}
          <div className="detail-adv-actions">
            {button(words.pinAgain, words.pinAgainLabel(item.name, tool), true, pin.pinAgain)}
            {button(words.forgetPin, words.forgetPinLabel(item.name, tool), "forget")}
          </div>
        </>
      ) : (
        <p className="detail-hint">{words.pinUnavailable(pinWords(pin.reason))}</p>
      )}
    </details>
  );
}

function parentOf(shown: string): string {
  const at = Math.max(shown.lastIndexOf("/"), shown.lastIndexOf("\\"));
  return at > 0 ? shown.slice(0, at) : shown;
}

function reachWords(reach: Reach, harness: HarnessId, detail: ItemDetail): string {
  const tool = copy.harness[harness];
  switch (reach.kind) {
    case "native":
      return words.reach.native(tool, parentOf(reach.through[0]?.shown ?? detail.item.folder.shown));
    case "linked": {
      const text = words.reach.linked(tool, parentOf(reach.through[0]?.shown ?? ""), reach.folder.shown);
      return detail.managedElsewhere?.kind === "installer" ? `${text} ${words.reach.orchestraLinked}` : text;
    }
    case "ownFolder":
      return words.reach.ownFolder(tool, parentOf(reach.through[0]?.shown ?? detail.item.folder.shown));
    case "pinned":
      return words.reach.pinned(tool, parentOf(reach.through[0]?.shown ?? detail.item.folder.shown));
    case "plugin":
      return words.reach.plugin(reach.plugin);
    case "unseen":
      return unseenWords(reach.reason, harness);
  }
}

/**
 * The page foot: Uninstall for a library skill, opening the impact preview;
 * otherwise who to uninstall it with (its installer, its plugin) or why it
 * isn't something iskillo uninstalls.
 */
function Uninstall({ detail }: { detail: ItemDetail }) {
  const hint = useId();
  const [asking, setAsking] = useState(false);
  const managed = detail.managedElsewhere;
  const inLibrary = detail.source.kind === "npxSkills" || detail.source.kind === "library";
  // A pinned copy is unpinned or removed under Advanced, not uninstalled (#82).
  const pinnedCopy = !inLibrary && (detail.pins ?? []).some((p) => p.pin.state === "pinned" || p.pin.state === "libraryGone");
  const [label, text] =
    managed?.kind === "installer"
      ? [words.uninstallWithOrchestra, words.uninstallWithOrchestraHint]
      : managed?.kind === "plugin"
        ? [words.uninstallWithPlugin(managed.plugin), words.uninstallWithPluginHint(managed.plugin)]
        : inLibrary
          ? [words.uninstall, words.removeHint]
          : [words.uninstall, detail.source.kind === "project" ? words.uninstallProjectsOwn : pinnedCopy ? words.uninstallPinnedCopy : words.uninstallNotInLibrary];
  if (!inLibrary || managed) {
    return (
      <>
        <p id={hint} className="detail-hint">
          {text}
        </p>
        <button type="button" className="btn btn-danger-quiet" aria-disabled="true" aria-describedby={hint}>
          {label}
        </button>
      </>
    );
  }
  return (
    <>
      <p id={hint} className="detail-hint">
        {text}
      </p>
      <button type="button" className="btn btn-danger-quiet" aria-haspopup="dialog" aria-describedby={hint} onClick={() => setAsking(true)}>
        {label}
      </button>
      {asking && (
        <UninstallDialog
          itemId={detail.item.id}
          name={detail.item.name}
          onClose={() => setAsking(false)}
          onDone={() => {
            setAsking(false);
            window.location.hash = hrefFor("setup");
            document.getElementById("main")?.focus();
          }}
        />
      )}
    </>
  );
}

/** Reads the item's page on each visit, and again after every change (`version`). A re-read keeps the page on screen. */
function useDetail(id: string, project: string | null, version: number): Loaded {
  const [loaded, setLoaded] = useState<Loaded>({ state: "loading" });
  useEffect(() => {
    let current = true;
    itemDetail(id, project).then(
      (detail) => current && setLoaded({ state: "found", detail }),
      (failure: DetailFailure) => current && setLoaded({ state: "failed", failure }),
    );
    return () => {
      current = false;
    };
  }, [id, project, version]);
  return loaded;
}
