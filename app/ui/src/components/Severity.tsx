import type { ReactNode } from "react";
import type { Rating, Severity as Level } from "../bridge/safety";
import { copy } from "../copy";

/**
 * The one severity badge, used on every screen: one label, one colour and
 * one shape per level, so colour is never the only cue. `children` replaces
 * the label (a Finding's title, say) but keeps the level's colour and icon;
 * the level is then still announced to screen readers.
 */
export function Severity({ level, children }: { level: Level; children?: ReactNode }) {
  return (
    <span className={`sev sev-${level}`}>
      <SeverityIcon level={level} />
      {children === undefined ? (
        copy.severity[level]
      ) : (
        <span>
          <span className="sr-only">{copy.severity[level]}: </span>
          {children}
        </span>
      )}
    </span>
  );
}

/** A capability's rating: a severity badge, or the neutral "Expected" label. */
export function RatingLabel({ rating }: { rating: Rating }) {
  if (rating === "expected") return <span className="sev-expected">{copy.severity.expected}</span>;
  return <Severity level={rating} />;
}

/** The shape for each level: triangle, diamond, ring, filled circle. Decorative. */
export function SeverityIcon({ level, size = 14 }: { level: Level; size?: number }) {
  const props = { width: size, height: size, viewBox: "0 0 14 14", "aria-hidden": true, className: `sev-icon sev-icon-${level}` };
  switch (level) {
    case "high-risk":
      return (
        <svg {...props}>
          <path d="M7 1 13 12.5H1Z" />
          <path d="M7 5.2v3.6M7 10.2v.6" stroke="#fff" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      );
    case "check-this":
      return (
        <svg {...props}>
          <rect x="1.5" y="1.5" width="11" height="11" rx="2.5" transform="rotate(45 7 7)" />
          <path d="M7 4.4v3.4M7 9.4v.6" stroke="#fff" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      );
    case "minor":
      return (
        <svg {...props}>
          <circle cx="7" cy="7" r="5.5" fill="none" strokeWidth="1.6" />
          <path d="M7 4.6v3M7 9.2v.6" fill="none" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      );
    case "info":
      return (
        <svg {...props}>
          <circle cx="7" cy="7" r="6" />
          <path d="M7 6.2v4M7 3.8v.6" stroke="#fff" strokeWidth="1.6" strokeLinecap="round" />
        </svg>
      );
  }
}
