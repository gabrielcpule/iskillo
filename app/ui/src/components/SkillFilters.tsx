import type { Inventory } from "../bridge/core";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { type Filters, type Status } from "../skillFilters";
import { sourceWords } from "./InventoryTable";

const STATUSES: readonly Status[] = ["all", "on", "off"];

/**
 * Search and filters over the skills table: on or off, Source, AI tool,
 * "Changed in this project" (in a project) and "Has findings" (once Check my
 * setup has run). Each chip shows how many skills it would leave.
 */
export function SkillFilters({ inventory, filters, onChange, total, inProject, changedCount, findingsCount }: { inventory: Inventory; filters: Filters; onChange: (filters: Filters) => void; total: number; inProject: boolean; changedCount: number; findingsCount: number | null }) {
  const words = copy.setup.filters;
  const set = (patch: Partial<Filters>) => onChange({ ...filters, ...patch });
  return (
    <div className="setup-filters" role="group" aria-label={words.label}>
      <label className="search">
        <svg width="15" height="15" viewBox="0 0 16 16" aria-hidden="true">
          <circle cx="7" cy="7" r="5" fill="none" stroke="currentColor" strokeWidth="1.6" />
          <path d="m11 11 3.5 3.5" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
        <span className="sr-only">{words.search}</span>
        <input type="search" placeholder={words.searchPlaceholder(total)} value={filters.query} onChange={(event) => set({ query: event.target.value })} />
      </label>
      <div className="setup-seg" role="group" aria-label={words.status}>
        {STATUSES.map((status) => (
          <button key={status} type="button" className="chip" aria-pressed={filters.status === status} onClick={() => set({ status })}>
            {words[status]}
          </button>
        ))}
      </div>
      <label>
        <span className="sr-only">{words.source}</span>
        <select className="select" value={filters.source} onChange={(event) => set({ source: event.target.value })}>
          <option value="all">{words.anySource}</option>
          {inventory.skills.map((group) => (
            <option key={group.id} value={group.id}>
              {sourceWords(group.source, group.id).label}
            </option>
          ))}
        </select>
      </label>
      {inventory.harnesses.length > 1 && (
        <label>
          <span className="sr-only">{words.tool}</span>
          <select className="select" value={filters.tool} onChange={(event) => set({ tool: event.target.value as HarnessId | "all" })}>
            <option value="all">{words.anyTool}</option>
            {inventory.harnesses.map((h) => (
              <option key={h} value={h}>
                {copy.harness[h]}
              </option>
            ))}
          </select>
        </label>
      )}
      {inProject && (
        <button type="button" className="chip" aria-pressed={filters.changedHere} onClick={() => set({ changedHere: !filters.changedHere })}>
          {words.changedHere} <span className="count">{changedCount}</span>
        </button>
      )}
      <button type="button" className="chip" aria-pressed={filters.hasFindings} onClick={() => set({ hasFindings: !filters.hasFindings })}>
        {words.hasFindings}
        {findingsCount !== null && <span className="count">{findingsCount}</span>}
      </button>
    </div>
  );
}
