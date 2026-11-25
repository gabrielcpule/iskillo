import { useEffect, useState } from "react";
import { detectTools, listInventory, type Detection, type GroupCount, type SeenTwice } from "../bridge/core";
import { ToolsTable } from "../components/ToolsTable";
import { copy } from "../copy";
import { PageFrame } from "../shell/PageFrame";

type Tools =
  | { state: "loading" }
  | { state: "outside-desktop-app" }
  | { state: "failed"; reason: string }
  | { state: "found"; detection: Detection };

export function HomePage() {
  const tools = useDetectedTools();
  const { counts: skillCounts, seenTwice } = useSkillCounts();
  return (
    <PageFrame title={copy.nav.home} lede={copy.pages.home.lede}>
      <section className="page-section tools-section" aria-labelledby="home-tools">
        <h2 id="home-tools">{copy.tools.heading}</h2>
        {tools.state === "loading" && (
          <p className="muted" role="status">
            {copy.tools.loading}
          </p>
        )}
        {tools.state === "outside-desktop-app" && <p className="muted">{copy.tools.outsideDesktopApp}</p>}
        {tools.state === "failed" && (
          <p className="tools-failed" role="alert">
            {copy.tools.failed(tools.reason)}
          </p>
        )}
        {tools.state === "found" && (
          <>
            <ToolsTable detection={tools.detection} labelledBy="home-tools" skillCounts={skillCounts} seenTwice={seenTwice} />
            {tools.detection.unsupported.length > 0 && (
              <p className="muted tools-unsupported">{copy.tools.notSupportedYet(tools.detection.unsupported.map((u) => u.name))}</p>
            )}
          </>
        )}
      </section>
    </PageFrame>
  );
}

/** Asks the core which AI tools are on this computer, once per visit to Home. */
function useDetectedTools(): Tools {
  const [tools, setTools] = useState<Tools>({ state: "loading" });
  useEffect(() => {
    let current = true;
    detectTools().then(
      (detection) => current && setTools(detection ? { state: "found", detection } : { state: "outside-desktop-app" }),
      (error: unknown) => current && setTools({ state: "failed", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, []);
  return tools;
}

/**
 * How many Skills are on in each AI tool, added up over the inventory's
 * groups, and how many each one sees twice. Empty until it arrives, or if it
 * can't be read: the cells then stay "not counted yet".
 */
function useSkillCounts(): { counts: GroupCount[]; seenTwice: SeenTwice[] } {
  const [counts, setCounts] = useState<{ counts: GroupCount[]; seenTwice: SeenTwice[] }>({ counts: [], seenTwice: [] });
  useEffect(() => {
    let current = true;
    listInventory().then(
      (inventory) => {
        if (!current || !inventory) return;
        const totals = inventory.harnesses.map((harness) => ({ harness, on: 0, of: 0, managedElsewhere: 0 }));
        for (const group of inventory.skills) {
          for (const count of group.counts) {
            const total = totals.find((t) => t.harness === count.harness);
            if (!total) continue;
            total.on += count.on;
            total.of += count.of;
            total.managedElsewhere += count.managedElsewhere;
          }
        }
        setCounts({ counts: totals, seenTwice: inventory.seenTwice ?? [] });
      },
      () => undefined,
    );
    return () => {
      current = false;
    };
  }, []);
  return counts;
}
