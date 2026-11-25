import { useId, useState, type FormEvent } from "react";
import type { PageProps } from "../App";
import { copy } from "../copy";
import { hrefForCheck } from "../routes";
import { PageFrame } from "../shell/PageFrame";

/**
 * Search and add. For now, a field to paste a GitHub link, which opens its
 * Safety Check; one search across catalogs comes later (#32).
 */
export function SearchAddPage({ params }: PageProps) {
  const [link, setLink] = useState(() => params.get("link") ?? "");
  const [empty, setEmpty] = useState(false);
  const ids = { heading: useId(), hint: useId(), error: useId() };

  const submit = (e: FormEvent) => {
    e.preventDefault();
    const trimmed = link.trim();
    if (!trimmed) {
      setEmpty(true);
      return;
    }
    window.location.hash = hrefForCheck(trimmed);
  };

  return (
    <PageFrame title={copy.nav.add} lede={copy.pages.add.lede}>
      <section className="page-section link-check" aria-labelledby={ids.heading}>
        <h2 id={ids.heading}>{copy.searchAdd.linkHeading}</h2>
        <form className="link-form" onSubmit={submit} noValidate>
          <label className="field-label" htmlFor={`${ids.heading}-input`}>
            {copy.searchAdd.linkLabel}
          </label>
          <div className="link-row">
            <input
              id={`${ids.heading}-input`}
              className="text-input mono"
              type="text"
              inputMode="url"
              autoComplete="off"
              spellCheck={false}
              placeholder={copy.searchAdd.linkPlaceholder}
              value={link}
              aria-invalid={empty || undefined}
              aria-describedby={empty ? `${ids.error} ${ids.hint}` : ids.hint}
              onChange={(e) => {
                setLink(e.target.value);
                if (empty) setEmpty(false);
              }}
            />
            <button type="submit" className="btn btn-primary">
              {copy.searchAdd.check}
            </button>
          </div>
          {empty && (
            <p id={ids.error} className="field-error">
              {copy.searchAdd.linkEmpty}
            </p>
          )}
          <p id={ids.hint} className="muted field-hint">
            {copy.searchAdd.linkHint}
          </p>
        </form>
      </section>
    </PageFrame>
  );
}
