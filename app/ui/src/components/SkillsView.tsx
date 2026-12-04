import { useMemo, useState } from "react";
import { focusWhenShown, useChanges } from "../changes";
import type { Inventory } from "../bridge/core";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { useSetupCheckWhen } from "../setupCheck";
import { changedHere, filterGroups, filtering, findingsOf, hasFindings, NO_FILTERS, toolsShown, type Filters, type FindingsOf } from "../skillFilters";
import { BulkBar } from "./BulkBar";
import { useBulkTurn } from "./BulkConfirm";
import { InventoryTable, type OnFollowEverywhere, type OnMakeAvailable, type OnTurn } from "./InventoryTable";
import { SkillFilters } from "./SkillFilters";

/**
 * The Skills tab of My setup: search and filters, the selection bar, and the
 * table with its group switches. The group switches and the selection act on
 * the skills the filters leave shown.
 */
export function SkillsView({ inventory, project, projectName, version, onTurn, onFollowEverywhere, pending, highlight }: { inventory: Inventory; project: string | null; projectName: string | null; version: number; onTurn: OnTurn; onFollowEverywhere?: OnFollowEverywhere; pending: ReadonlySet<string>; highlight: string | null }) {
  const [filters, setFilters] = useState<Filters>(NO_FILTERS);
  const [selected, setSelected] = useState<ReadonlySet<string>>(new Set());
  const [tool, setTool] = useState<HarnessId | null>(null);
  const bulk = useBulkTurn(project, projectName);
  const changes = useChanges();
  // Everywhere only: making a skill available in Codex is for every project.
  const makeAvailable: OnMakeAvailable | undefined =
    project === null
      ? (ids, from) => {
          const cell = from.closest<HTMLElement>("[data-group-cell]")?.dataset.groupCell;
          void changes.makeAvailable(ids, from).then((made) => {
            // The button turns into Codex's group switch: focus goes to it.
            if (made && cell) focusWhenShown(`[data-group-cell="${CSS.escape(cell)}"] button`, from);
          });
        }
      : undefined;
  // "Has findings" uses Check my setup's latest result, running it when asked for.
  const check = useSetupCheckWhen(version, filters.hasFindings);
  const findings: FindingsOf | null = useMemo(() => (check.check ? findingsOf(check.check) : null), [check.check]);

  const none: FindingsOf = useMemo(() => ({ ids: new Set(), names: new Set() }), []);
  const groups = useMemo(() => filterGroups(inventory, filters, findings ?? none), [inventory, filters, findings, none]);
  const tools = toolsShown(inventory, filters);
  const all = inventory.skills.flatMap((g) => g.items);
  const shown = groups.flatMap((g) => g.items);
  const shownIds = new Set(shown.map((i) => i.id));
  // Only rows still shown stay picked: a bulk change never reaches a hidden one.
  const picked = [...selected].filter((id) => shownIds.has(id));
  const bulkTool = tool && tools.includes(tool) ? tool : (tools[0] ?? null);
  const narrowed = filtering(filters);

  const select = (ids: string[], on: boolean) =>
    setSelected((now) => {
      const next = new Set(now);
      for (const id of ids) {
        if (on) next.add(id);
        else next.delete(id);
      }
      return next;
    });
  const clear = () => setSelected(new Set());
  const projectNote = project && bulkTool ? (bulkTool === "opencode" ? copy.change.opencodeSharedNote : copy.change.justMeNote) : null;

  return (
    <>
      {all.length > 0 && (
        <SkillFilters
          inventory={inventory}
          filters={filters}
          onChange={setFilters}
          total={all.length}
          inProject={project !== null}
          changedCount={all.filter(changedHere).length}
          findingsCount={findings ? all.filter((i) => hasFindings(i, findings)).length : null}
        />
      )}
      <p className="sr-only" role="status">
        {narrowed ? copy.setup.filters.shown(shown.length, all.length) : ""}
      </p>
      {picked.length > 0 && bulkTool && <BulkBar selected={picked} tools={tools} tool={bulkTool} onTool={setTool} bulk={bulk} projectNote={projectNote} onDone={clear} onClear={clear} />}
      {narrowed && groups.length === 0 ? (
        <div className="setup-empty">
          <p>{copy.setup.filters.noMatch}</p>
          <button type="button" className="link-button" onClick={() => setFilters(NO_FILTERS)}>
            {copy.setup.filters.clear}
          </button>
        </div>
      ) : (
        <InventoryTable
          inventory={{ ...inventory, skills: groups, harnesses: tools }}
          onTurn={onTurn}
          onFollowEverywhere={onFollowEverywhere}
          pending={pending}
          highlight={highlight}
          selection={{ selected, onSelect: select }}
          bulk={bulk}
          openAll={narrowed}
          onMakeAvailable={makeAvailable}
        />
      )}
    </>
  );
}
