import { copy } from "../copy";
import { NotBuiltYet, PageFrame } from "../shell/PageFrame";

export function HomePage() {
  return (
    <PageFrame title={copy.nav.home} lede={copy.pages.home.lede}>
      <NotBuiltYet />
    </PageFrame>
  );
}
