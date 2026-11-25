// The app's pages, in rail order. The address is a hash (#/setup) so the
// built UI works from Tauri's file-less asset protocol and tests can open a
// page directly.
import { useEffect, useState } from "react";

export type PageKey = "home" | "setup" | "add" | "updates" | "activity" | "settings";

export const PAGES: readonly PageKey[] = ["home", "setup", "add", "updates", "activity", "settings"];

export function hrefFor(page: PageKey): string {
  return `#/${page}`;
}

export function pageFromHash(hash: string): PageKey {
  const key = hash.replace(/^#\/?/, "");
  return (PAGES as readonly string[]).includes(key) ? (key as PageKey) : "home";
}

/** The page the address points at, kept in step with the address. */
export function useCurrentPage(): PageKey {
  const [page, setPage] = useState(() => pageFromHash(window.location.hash));
  useEffect(() => {
    const onChange = () => setPage(pageFromHash(window.location.hash));
    window.addEventListener("hashchange", onChange);
    return () => window.removeEventListener("hashchange", onChange);
  }, []);
  return page;
}
