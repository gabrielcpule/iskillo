import { useEffect, useRef, useState } from "react";
import { closeWalkthrough, firstLaunch, type SetupFinding } from "../bridge/core";
import { useChanges } from "../changes";
import { CheckProgress } from "../components/CheckProgress";
import { Severity } from "../components/Severity";
import { ToolsTable } from "../components/ToolsTable";
import { copy } from "../copy";
import { WalkthroughDialog, type WalkthroughMode } from "../dialogs/WalkthroughDialog";
import { coverageWords, findingWords } from "../findingWords";
import { hrefForItem } from "../routes";
import { useSetupCheck, type CheckState } from "../setupCheck";
import { PageFrame } from "../shell/PageFrame";
import { useDetectedTools, useToolCounts } from "../toolFacts";

/** Closed in this session: it doesn't open again, even if that couldn't be saved. */
let walkthroughClosed = false;

/** Check results first, then what each AI tool loads. The first launch opens the walkthrough over it. */
export function HomePage() {
  // Moves on after a change, and when the setup changed outside iskillo.
  const { version } = useChanges();
  const tools = useDetectedTools(version);
  const counts = useToolCounts(version);
  const check = useSetupCheck(version);
  const [walkthrough, setWalkthrough] = useState<WalkthroughMode | null>(null);
  const resultsHeading = useRef<HTMLHeadingElement>(null);
  const landOnResults = useRef(false);

  useEffect(() => {
    if (walkthroughClosed) return;
    let current = true;
    void firstLaunch().then((first) => current && first && !walkthroughClosed && setWalkthrough("first-launch"));
    return () => {
      current = false;
    };
  }, []);

  const close = () => {
    if (walkthrough === "first-launch") {
      walkthroughClosed = true;
      // It opened on its own, so there's no button to hand focus back to.
      landOnResults.current = true;
      closeWalkthrough().catch(() => undefined);
    }
    setWalkthrough(null);
  };
  useEffect(() => {
    if (walkthrough !== null || !landOnResults.current) return;
    landOnResults.current = false;
    resultsHeading.current?.focus();
  }, [walkthrough]);

  return (
    <PageFrame title={copy.nav.home} lede={copy.pages.home.lede}>
      {!check.outsideDesktopApp && (
        <section className="page-section check-section" aria-labelledby="home-check">
          <h2 id="home-check" ref={resultsHeading} tabIndex={-1}>
            {copy.check.heading(check.check?.findings.length ?? 0)}
          </h2>
          <CheckResults check={check} onGoThrough={() => setWalkthrough("findings")} />
        </section>
      )}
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
            <ToolsTable detection={tools.detection} labelledBy="home-tools" skillCounts={counts.skills} mcpCounts={counts.mcp} pluginCounts={counts.plugins} seenTwice={counts.seenTwice} />
            {tools.detection.unsupported.length > 0 && (
              <p className="muted tools-unsupported">{copy.tools.notSupportedYet(tools.detection.unsupported.map((u) => u.name))}</p>
            )}
          </>
        )}
      </section>
      {walkthrough && <WalkthroughDialog mode={walkthrough} tools={tools} counts={counts} check={check} onClose={close} />}
    </PageFrame>
  );
}

/** "N things from your setup check": each finding, and Check again. */
function CheckResults({ check, onGoThrough }: { check: CheckState & { checkAgain: () => Promise<void> }; onGoThrough: () => void }) {
  const [said, setSaid] = useState("");
  const again = async () => {
    setSaid("");
    await check.checkAgain();
    setSaid(copy.check.checkedAgain);
  };
  const findings = check.check?.findings ?? [];
  return (
    <>
      {check.failed !== null && <p className="tools-failed">{copy.check.failed(check.failed)}</p>}
      {check.check && findings.length === 0 && <p>{copy.check.nothing}</p>}
      {findings.length > 0 && (
        <ul className="check-list">
          {findings.map((finding) => (
            <FindingRow key={finding.id} finding={finding} />
          ))}
        </ul>
      )}
      {check.check && (
        <p className="muted check-coverage">
          {coverageWords(check.check).count} {coverageWords(check.check).coverage}
        </p>
      )}
      <div className="check-actions">
        {findings.length > 0 && (
          <button type="button" className="btn btn-primary" onClick={onGoThrough}>
            {copy.check.goThrough}
          </button>
        )}
        {(check.check || check.failed !== null) && (
          <button type="button" className="btn" aria-disabled={check.running} onClick={() => !check.running && void again()}>
            {copy.check.again}
          </button>
        )}
        <span className="muted check-said" role="status">
          {check.running ? copy.check.running : said}
        </span>
      </div>
      <CheckProgress check={check} withResult />
    </>
  );
}

function FindingRow({ finding }: { finding: SetupFinding }) {
  const words = findingWords(finding);
  return (
    <li>
      <Severity level={finding.severity} />
      <span className="check-what">
        {finding.item?.kind === "skill" ? <a href={hrefForItem(finding.item.id, finding.item.project?.path ?? null)}>{words.title}</a> : words.title}
        {words.secondary[0] && <span className="check-path muted">{words.secondary[0]}</span>}
      </span>
    </li>
  );
}
