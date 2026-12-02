import { copy } from "../copy";
import { NotBuiltYet, PageFrame } from "../shell/PageFrame";

export function UpdatesPage() {
  return (
    <PageFrame title={copy.nav.updates} lede={copy.pages.updates.lede}>
      <NotBuiltYet />
    </PageFrame>
  );
}
