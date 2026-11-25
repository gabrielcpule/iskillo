import { copy } from "../copy";
import { NotBuiltYet, PageFrame } from "../shell/PageFrame";

export function ActivityPage() {
  return (
    <PageFrame title={copy.nav.activity} lede={copy.pages.activity.lede}>
      <NotBuiltYet />
    </PageFrame>
  );
}
