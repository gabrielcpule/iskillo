import type { ComponentType } from "react";
import { ChangesProvider } from "./changes";
import { Toast } from "./components/Toast";
import { copy } from "./copy";
import { ActivityPage } from "./pages/ActivityPage";
import { HomePage } from "./pages/HomePage";
import { ItemDetailPage } from "./pages/ItemDetailPage";
import { SafetyCheckPage } from "./pages/SafetyCheckPage";
import { SearchAddPage } from "./pages/SearchAddPage";
import { SettingsPage } from "./pages/SettingsPage";
import { SetupPage } from "./pages/SetupPage";
import { UpdatesPage } from "./pages/UpdatesPage";
import { railPageFor, useRoute, type PageKey } from "./routes";
import { Rail } from "./shell/Rail";

/** Every page gets the address's parameters, such as the link to check. */
export type PageProps = { params: URLSearchParams };

const PAGE_COMPONENTS: Record<PageKey, ComponentType<PageProps>> = {
  home: HomePage,
  setup: SetupPage,
  add: SearchAddPage,
  updates: UpdatesPage,
  activity: ActivityPage,
  settings: SettingsPage,
  check: SafetyCheckPage,
  item: ItemDetailPage,
};

/** The app frame: the rail on the left, the current page on the right. */
export function App() {
  const route = useRoute();
  const Page = PAGE_COMPONENTS[route.page];
  return (
    <ChangesProvider>
      <a className="skip" href="#main">
        {copy.app.skipToContent}
      </a>
      <div className="shell">
        <Rail current={railPageFor(route.page)} />
        <main className="main" id="main" tabIndex={-1}>
          {/* A new address starts the page afresh, so a new link runs a new check. */}
          <Page key={route.hash} params={route.params} />
        </main>
      </div>
      <Toast />
    </ChangesProvider>
  );
}
