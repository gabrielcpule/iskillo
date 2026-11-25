import type { ComponentType } from "react";
import { copy } from "./copy";
import { ActivityPage } from "./pages/ActivityPage";
import { HomePage } from "./pages/HomePage";
import { SearchAddPage } from "./pages/SearchAddPage";
import { SettingsPage } from "./pages/SettingsPage";
import { SetupPage } from "./pages/SetupPage";
import { UpdatesPage } from "./pages/UpdatesPage";
import { useCurrentPage, type PageKey } from "./routes";
import { Rail } from "./shell/Rail";

const PAGE_COMPONENTS: Record<PageKey, ComponentType> = {
  home: HomePage,
  setup: SetupPage,
  add: SearchAddPage,
  updates: UpdatesPage,
  activity: ActivityPage,
  settings: SettingsPage,
};

/** The app frame: the rail on the left, the current page on the right. */
export function App() {
  const current = useCurrentPage();
  const Page = PAGE_COMPONENTS[current];
  return (
    <>
      <a className="skip" href="#main">
        {copy.app.skipToContent}
      </a>
      <div className="shell">
        <Rail current={current} />
        <main className="main" id="main" tabIndex={-1}>
          <Page key={current} />
        </main>
      </div>
    </>
  );
}
