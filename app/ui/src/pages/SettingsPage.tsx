import { useState } from "react";
import { copy } from "../copy";
import { AboutDialog } from "../dialogs/AboutDialog";
import { NotBuiltYet, PageFrame } from "../shell/PageFrame";

export function SettingsPage() {
  const [aboutOpen, setAboutOpen] = useState(false);
  return (
    <PageFrame title={copy.nav.settings} lede={copy.pages.settings.lede}>
      <NotBuiltYet />
      <section className="page-section" aria-labelledby="settings-about">
        <h2 id="settings-about">{copy.settings.aboutHeading}</h2>
        <button type="button" className="btn" onClick={() => setAboutOpen(true)}>
          {copy.settings.aboutOpen}
        </button>
      </section>
      {aboutOpen && <AboutDialog onClose={() => setAboutOpen(false)} />}
    </PageFrame>
  );
}
