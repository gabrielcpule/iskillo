import type { RailPage } from "../routes";

const STROKE = {
  width: 18,
  height: 18,
  viewBox: "0 0 18 18",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.6,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
};

/** The rail icon for a page. Decorative; the link text names the page. */
export function NavIcon({ page }: { page: RailPage }) {
  switch (page) {
    case "home":
      return (
        <svg {...STROKE}>
          <path d="M2.5 8 9 2.5 15.5 8v7.5h-4.5v-4.5H7v4.5H2.5Z" />
        </svg>
      );
    case "setup":
      return (
        <svg {...STROKE}>
          <rect x="2.5" y="3" width="13" height="3.2" rx="1.6" />
          <rect x="2.5" y="7.4" width="13" height="3.2" rx="1.6" />
          <rect x="2.5" y="11.8" width="13" height="3.2" rx="1.6" />
          <circle cx="12.8" cy="4.6" r=".9" fill="currentColor" />
          <circle cx="5.2" cy="9" r=".9" fill="currentColor" />
          <circle cx="12.8" cy="13.4" r=".9" fill="currentColor" />
        </svg>
      );
    case "add":
      return (
        <svg {...STROKE}>
          <circle cx="8" cy="8" r="5" />
          <path d="m12 12 3.5 3.5M8 5.8v4.4M5.8 8h4.4" />
        </svg>
      );
    case "updates":
      return (
        <svg {...STROKE}>
          <path d="M15 9a6 6 0 1 1-1.8-4.3M15 2.5v3.2h-3.2" />
        </svg>
      );
    case "activity":
      return (
        <svg {...STROKE}>
          <path d="M3 4h12M3 9h8M3 14h10" />
        </svg>
      );
    case "settings":
      return (
        <svg {...STROKE}>
          <circle cx="9" cy="9" r="2.4" />
          <path d="M9 1.8v2M9 14.2v2M1.8 9h2M14.2 9h2M3.9 3.9l1.4 1.4M12.7 12.7l1.4 1.4M3.9 14.1l1.4-1.4M12.7 5.3l1.4-1.4" />
        </svg>
      );
  }
}
