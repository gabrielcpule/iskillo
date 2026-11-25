import { copy } from "../copy";
import { NotBuiltYet, PageFrame } from "../shell/PageFrame";

export function SetupPage() {
  return (
    <PageFrame title={copy.nav.setup} lede={copy.pages.setup.lede}>
      <NotBuiltYet />
    </PageFrame>
  );
}
