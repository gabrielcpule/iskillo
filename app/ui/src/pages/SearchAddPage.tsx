import { copy } from "../copy";
import { NotBuiltYet, PageFrame } from "../shell/PageFrame";

export function SearchAddPage() {
  return (
    <PageFrame title={copy.nav.add} lede={copy.pages.add.lede}>
      <NotBuiltYet />
    </PageFrame>
  );
}
