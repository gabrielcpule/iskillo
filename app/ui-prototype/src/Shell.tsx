// PROTOTYPE host shell: stands in for the real app frame so variants are judged in context.
import type { ReactNode } from "react";
import { useNav, type Page } from "./nav";
import { HarnessShape } from "./ui";

export type NavKey = "home" | "setup" | "add" | "updates" | "activity" | "settings";

const NAV: { key: NavKey; label: string; badge?: string }[] = [
  { key: "home", label: "Home" },
  { key: "setup", label: "My setup" },
  { key: "add", label: "Search and add" },
  { key: "updates", label: "Updates", badge: "5" },
  { key: "activity", label: "Activity" },
  { key: "settings", label: "Settings" },
];

function NavIcon({ k }: { k: NavKey }) {
  const p = { width: 18, height: 18, viewBox: "0 0 18 18", fill: "none", stroke: "currentColor", strokeWidth: 1.6, strokeLinecap: "round" as const, strokeLinejoin: "round" as const, "aria-hidden": true };
  switch (k) {
    case "home": return <svg {...p}><path d="M2.5 8 9 2.5 15.5 8v7.5h-4.5v-4.5H7v4.5H2.5Z" /></svg>;
    case "setup": return <svg {...p}><rect x="2.5" y="3" width="13" height="3.2" rx="1.6" /><rect x="2.5" y="7.4" width="13" height="3.2" rx="1.6" /><rect x="2.5" y="11.8" width="13" height="3.2" rx="1.6" /><circle cx="12.8" cy="4.6" r=".9" fill="currentColor" /><circle cx="5.2" cy="9" r=".9" fill="currentColor" /><circle cx="12.8" cy="13.4" r=".9" fill="currentColor" /></svg>;
    case "add": return <svg {...p}><circle cx="8" cy="8" r="5" /><path d="m12 12 3.5 3.5M8 5.8v4.4M5.8 8h4.4" /></svg>;
    case "updates": return <svg {...p}><path d="M15 9a6 6 0 1 1-1.8-4.3M15 2.5v3.2h-3.2" /></svg>;
    case "activity": return <svg {...p}><path d="M3 4h12M3 9h8M3 14h10" /></svg>;
    case "settings": return <svg {...p}><circle cx="9" cy="9" r="2.4" /><path d="M9 1.8v2M9 14.2v2M1.8 9h2M14.2 9h2M3.9 3.9l1.4 1.4M12.7 12.7l1.4 1.4M3.9 14.1l1.4-1.4M12.7 5.3l1.4-1.4" /></svg>;
  }
}

const PAGE_FOR: Record<NavKey, Page> = { home: "home", setup: "setup", add: "add", updates: "updates", activity: "activity", settings: "settings" };

export function Shell({ active, children, dimmed }: { active: NavKey; children: ReactNode; dimmed?: boolean }) {
  const nav = useNav();
  return (
    <div className={`shell ${dimmed ? "is-dimmed" : ""}`}>
      <nav className="rail" aria-label="Main">
        <div className="wordmark" aria-label="iskillo">
          <span className="wordmark-glyphs" aria-hidden="true"><HarnessShape id="claude" /><HarnessShape id="codex" /><HarnessShape id="opencode" /></span>
          iskillo
        </div>
        <ul>
          {NAV.map((n) => (
            <li key={n.key}>
              <a href="#" className={`rail-link ${n.key === active ? "is-active" : ""}`} aria-current={n.key === active ? "page" : undefined} onClick={(e) => { e.preventDefault(); nav?.go(PAGE_FOR[n.key]); }}>
                <NavIcon k={n.key} />
                <span>{n.label}</span>
                {n.badge && <span className="rail-badge" aria-label={`${n.badge} updates`}>{n.badge}</span>}
              </a>
            </li>
          ))}
        </ul>
        <div className="rail-foot">
          <span>Every change is backed up.</span>
        </div>
      </nav>
      <main className="main" id="main">{children}</main>
    </div>
  );
}
