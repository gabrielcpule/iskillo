import type { Detection, DetectedHarness, GroupCount, SeenTwice } from "../bridge/core";
import { copy } from "../copy";
import { HarnessShape } from "./HarnessShape";

const COUNT_COLUMNS = [copy.tools.columns.skills, copy.tools.columns.mcp, copy.tools.columns.plugins];

/**
 * The per-AI-tool table: one row per supported AI tool with its shape, name,
 * version and config location (or "not installed" with its install link),
 * and a column per kind of Item. `seenTwice` adds "N seen twice" under an AI
 * tool's Skills count when it reaches skills through more than one folder
 * (OpenCode, today). `skillCounts` (from the inventory) and
 * `pluginCounts` fill the Skills and Plugins cells they cover; every other count cell says it isn't counted yet.
 */
export function ToolsTable({ detection, labelledBy, skillCounts = [], pluginCounts = [], seenTwice = [] }: { detection: Detection; labelledBy: string; skillCounts?: GroupCount[]; pluginCounts?: GroupCount[]; seenTwice?: SeenTwice[] }) {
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
          <ToolRow
            key={detected.harness}
            detected={detected}
            skills={skillCounts.find((c) => c.harness === detected.harness)}
            plugins={pluginCounts.find((c) => c.harness === detected.harness)}
            twice={seenTwice.find((c) => c.harness === detected.harness)?.skills ?? 0}
          />
        ))}
      </tbody>
    </table>
  );
}

function ToolRow({ detected, skills, plugins, twice }: { detected: DetectedHarness; skills: GroupCount | undefined; plugins: GroupCount | undefined; twice: number }) {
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
      {COUNT_COLUMNS.map((label) =>
        label === copy.tools.columns.skills && skills && detected.installed ? (
          <td key={label} className="tools-count">
            {copy.tools.onCount(skills.on, skills.of)}
            {twice > 0 && (
              <span className="tools-dupe" title={copy.tools.seenTwiceWhy(name)}>
                {copy.tools.seenTwice(twice)}
              </span>
            )}
          </td>
        ) : label === copy.tools.columns.plugins && plugins && detected.installed ? (
          <td key={label} className="tools-count">
            {copy.tools.onCount(plugins.on, plugins.of)}
          </td>
        ) : (
          <td key={label}>
            <span aria-hidden="true">—</span>
            <span className="sr-only">{copy.tools.notCountedYet}</span>
          </td>
        ),
      )}
    </tr>
  );
}
