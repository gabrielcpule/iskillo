import { useEffect, useRef, type ReactNode } from "react";
import { copy } from "../copy";

/**
 * The frame every page sits in: a heading, a one-line lede, then the page's
 * content. Sets the window title, and takes focus on the heading when the
 * page changes so screen readers announce where the user landed.
 */
export function PageFrame({ title, lede, crumbs, children }: { title: string; lede?: ReactNode; crumbs?: ReactNode; children?: ReactNode }) {
  const heading = useRef<HTMLHeadingElement>(null);
  useEffect(() => {
    document.title = copy.app.pageTitle(title);
    // Only move focus on navigation, not when the app first opens.
    if (document.activeElement && document.activeElement !== document.body) heading.current?.focus();
  }, [title]);
  return (
    <div className="page">
      <header className="page-head">
        {crumbs}
        <h1 ref={heading} tabIndex={-1}>
          {title}
        </h1>
        {lede && <p className="page-lede">{lede}</p>}
      </header>
      {children}
    </div>
  );
}

/** Stands in for a page's content until a later ticket builds it. */
export function NotBuiltYet() {
  return (
    <div className="empty-state">
      <p className="empty-state-title">{copy.pages.placeholder.title}</p>
      <p className="muted">{copy.pages.placeholder.body}</p>
    </div>
  );
}
