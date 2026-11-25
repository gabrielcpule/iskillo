// The app's pages. The address is a hash (#/setup, #/check?link=…) so the
// built UI works from Tauri's file-less asset protocol and tests can open a
// page directly.
import { useEffect, useState } from "react";

/** The pages on the rail, in rail order. */
export type RailPage = "home" | "setup" | "add" | "updates" | "activity" | "settings";
/** Every page, including ones reached from another page rather than the rail. */
export type PageKey = RailPage | "check" | "item";

export const PAGES: readonly RailPage[] = ["home", "setup", "add", "updates", "activity", "settings"];
const ALL_PAGES: readonly PageKey[] = [...PAGES, "check", "item"];

/** Which rail entry a page belongs under. */
export function railPageFor(page: PageKey): RailPage {
  if (page === "check") return "add";
  if (page === "item") return "setup";
  return page;
}

export function hrefFor(page: PageKey, params?: Record<string, string>): string {
  const query = params ? new URLSearchParams(params).toString() : "";
  return `#/${page}${query ? `?${query}` : ""}`;
}

/** The Safety Check page for a GitHub link. */
export function hrefForCheck(link: string): string {
  return hrefFor("check", { link });
}

/** An item's page, opened from everywhere or from the project in `project` (a project's own skills need it). */
export function hrefForItem(id: string, project: string | null = null): string {
  return hrefFor("item", project ? { id, project } : { id });
}

export type Route = { page: PageKey; params: URLSearchParams; hash: string };

export function routeFromHash(hash: string): Route {
  const [path, query = ""] = hash.replace(/^#\/?/, "").split("?", 2);
  const page = (ALL_PAGES as readonly string[]).includes(path) ? (path as PageKey) : "home";
  return { page, params: new URLSearchParams(query), hash };
}

export function pageFromHash(hash: string): PageKey {
  return routeFromHash(hash).page;
}

/** The page and its parameters, kept in step with the address. */
export function useRoute(): Route {
  const [route, setRoute] = useState(() => routeFromHash(window.location.hash));
  useEffect(() => {
    const onChange = () => setRoute(routeFromHash(window.location.hash));
    window.addEventListener("hashchange", onChange);
    return () => window.removeEventListener("hashchange", onChange);
  }, []);
  return route;
}

/** The page the address points at. */
export function useCurrentPage(): PageKey {
  return useRoute().page;
}
