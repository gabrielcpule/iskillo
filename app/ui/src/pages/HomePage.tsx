import { useEffect, useState } from "react";
import { detectTools, type Detection } from "../bridge/core";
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
            <ToolsTable detection={tools.detection} labelledBy="home-tools" />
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
