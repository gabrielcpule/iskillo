import { copy } from "../copy";
import { HarnessShape } from "../components/HarnessShape";
import { HARNESSES } from "../harness";
import { hrefFor, PAGES, type RailPage } from "../routes";
import { NavIcon } from "./NavIcon";

/** The app rail: wordmark, one link per page, and a reassurance line at the foot. */
export function Rail({ current }: { current: RailPage }) {
  return (
    <nav className="rail" aria-label={copy.app.railLabel}>
      <div className="wordmark">
        <span className="wordmark-glyphs" aria-hidden="true">
          {HARNESSES.map((h) => (
            <HarnessShape key={h.id} id={h.id} size={11} />
          ))}
        </span>
        {copy.app.name}
      </div>
      <ul>
        {PAGES.map((page) => (
          <li key={page}>
            <a
              href={hrefFor(page)}
              className={`rail-link${page === current ? " is-active" : ""}`}
              aria-current={page === current ? "page" : undefined}
            >
              <NavIcon page={page} />
              <span>{copy.nav[page]}</span>
            </a>
          </li>
        ))}
      </ul>
      <p className="rail-foot">{copy.app.railFoot}</p>
    </nav>
  );
}
