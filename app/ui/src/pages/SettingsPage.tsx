import { copy } from "../copy";
import { NotBuiltYet, PageFrame } from "../shell/PageFrame";

export function SettingsPage() {
  return (
    <PageFrame title={copy.nav.settings} lede={copy.pages.settings.lede}>
      <NotBuiltYet />
    </PageFrame>
  );
}
