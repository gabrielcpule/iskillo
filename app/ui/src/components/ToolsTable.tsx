import type { Detection, DetectedHarness } from "../bridge/core";
import { copy } from "../copy";
import { HarnessShape } from "./HarnessShape";

const COUNT_COLUMNS = [copy.tools.columns.skills, copy.tools.columns.mcp, copy.tools.columns.plugins];

/**
 * The per-AI-tool table: one row per supported AI tool with its shape, name,
 * version and config location (or "not installed" with its install link),
 * and a column per kind of Item. Counts arrive with the inventory; until then
 * each count cell says it isn't counted yet.
 */
export function ToolsTable({ detection, labelledBy }: { detection: Detection; labelledBy: string }) {
  return (
    <table className="tools-table" aria-labelledby={labelledBy}>
      <thead>
        <tr>
          <th scope="col">{copy.tools.columns.tool}</th>
          {COUNT_COLUMNS.map((label) => (
            <th scope="col" key={label}>
              {label}
            </th>
          ))}
        </tr>
      </thead>
      <tbody>
        {detection.harnesses.map((detected) => (
          <ToolRow key={detected.harness} detected={detected} />
        ))}
      </tbody>
    </table>
  );
}

function ToolRow({ detected }: { detected: DetectedHarness }) {
  const name = copy.harness[detected.harness];
  return (
    <tr className={detected.installed ? undefined : "is-missing"}>
      <th scope="row">
        <span className="hlabel tools-name">
          <HarnessShape id={detected.harness} size={13} />
          {name}
        </span>
        {detected.installed ? (
          <span className="tools-detail">
            {detected.version ? copy.tools.version(detected.version) : copy.tools.versionUnknown}
            {detected.config.length > 0 && <span className="mono tools-config">{detected.config.map((c) => c.shown).join(", ")}</span>}
          </span>
        ) : (
          <span className="tools-detail">
            {copy.tools.notInstalled}
            {" · "}
            <a href={detected.installUrl} target="_blank" rel="noreferrer">
              {copy.tools.howToInstall(name)}
            </a>
          </span>
        )}
      </th>
      {COUNT_COLUMNS.map((label) => (
        <td key={label}>
          <span aria-hidden="true">—</span>
          <span className="sr-only">{copy.tools.notCountedYet}</span>
        </td>
      ))}
    </tr>
  );
}
