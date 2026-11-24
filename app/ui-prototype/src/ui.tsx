// PROTOTYPE shared atoms. Variants may use these but own their layout.
import { useEffect, useRef, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { HARNESSES, type HarnessId, type Storage } from "./fixtures";
import { useStore } from "./store";

export function HarnessShape({ id, size = 12 }: { id: HarnessId; size?: number }) {
  const shape = HARNESSES.find((h) => h.id === id)!.shape;
  return (
    <svg className={`hshape hshape-${id}`} width={size} height={size} viewBox="0 0 12 12" aria-hidden="true">
      {shape === "circle" && <circle cx="6" cy="6" r="5" />}
      {shape === "square" && <rect x="1.2" y="1.2" width="9.6" height="9.6" rx="1.5" />}
      {shape === "triangle" && <path d="M6 1 L11.2 10.5 H0.8 Z" />}
    </svg>
  );
}

export function HarnessLabel({ id, short }: { id: HarnessId; short?: boolean }) {
  const h = HARNESSES.find((x) => x.id === id)!;
  return (
    <span className="hlabel">
      <HarnessShape id={id} />
      {short ? h.short : h.name}
    </span>
  );
}

export function Switch({
  on,
  onChange,
  label,
  disabled,
  size = "md",
  inherited,
}: {
  on: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
  size?: "sm" | "md";
  inherited?: boolean;
}) {
  return (
    <button
      type="button"
      role="switch"
      aria-checked={on}
      aria-label={label}
      disabled={disabled}
      className={`switch switch-${size} ${on ? "is-on" : "is-off"} ${inherited ? "is-inherited" : ""}`}
      onClick={() => onChange(!on)}
    >
      <span className="switch-track">
        <span className="switch-thumb" />
      </span>
      <span className="switch-text">{on ? "On" : "Off"}</span>
    </button>
  );
}

export function StorageTag({ storage }: { storage: Storage }) {
  return (
    <span className={`storage storage-${storage}`} title={storage === "shared" ? "Saved in the project's files. Teammates get it through git." : "Saved only for you. Teammates don't get it."}>
      {storage === "shared" ? (
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><circle cx="3" cy="3" r="1.6" /><circle cx="3" cy="9" r="1.6" /><circle cx="9" cy="6" r="1.6" /><path d="M3 4.6v2.8M4.4 3.6 7.6 5.4" fill="none" strokeWidth="1.1" /></svg>
      ) : (
        <svg width="12" height="12" viewBox="0 0 12 12" aria-hidden="true"><circle cx="6" cy="4" r="2.2" /><path d="M2 11c.4-2.4 2-3.6 4-3.6s3.6 1.2 4 3.6" /></svg>
      )}
      {storage === "shared" ? "Shared via git" : "Just me"}
    </span>
  );
}

// One severity scale everywhere: one label, one colour, one icon per level.
export type SevLevel = "high" | "medium" | "low" | "info";
export const SEV_LABEL: Record<SevLevel, string> = { high: "High risk", medium: "Check this", low: "Minor", info: "Info" };
export function Severity({ level, children }: { level: SevLevel; children?: ReactNode }) {
  const label = SEV_LABEL[level];
  return (
    <span className={`sev sev-${level}`}>
      <SevIcon level={level} />
      {children ?? label}
    </span>
  );
}

export function SevIcon({ level }: { level: "high" | "medium" | "low" | "info" }) {
  if (level === "high")
    return <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><path d="M7 1 13 12.5H1Z" /><path d="M7 5.2v3.6M7 10.2v.6" stroke="#fff" strokeWidth="1.6" strokeLinecap="round" /></svg>;
  if (level === "medium")
    return <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><rect x="1.5" y="1.5" width="11" height="11" rx="2.5" transform="rotate(45 7 7)" /><path d="M7 4.4v3.4M7 9.4v.6" stroke="#fff" strokeWidth="1.6" strokeLinecap="round" /></svg>;
  if (level === "low")
    return <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><circle cx="7" cy="7" r="5.5" fill="none" strokeWidth="1.6" /><path d="M7 4.6v3M7 9.2v.6" fill="none" strokeWidth="1.6" strokeLinecap="round" /></svg>;
  return <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true"><circle cx="7" cy="7" r="6" /><path d="M7 6.2v4M7 3.8v.6" stroke="#fff" strokeWidth="1.6" strokeLinecap="round" /></svg>;
}

export function Toast() {
  const { toast, dismissToast, undo } = useStore();
  useEffect(() => {
    if (!toast) return;
    const t = setTimeout(dismissToast, 7000);
    return () => clearTimeout(t);
  }, [toast, dismissToast]);
  if (!toast) return null;
  return (
    <div className="toast" role="status" aria-live="polite" key={toast.id}>
      <span>
        {toast.text}
        {toast.note && <span className="toast-note"> {toast.note}</span>}
      </span>
      {toast.entryId !== undefined && (
        <button type="button" className="toast-undo" onClick={() => undo(toast.entryId!)}>
          Undo
        </button>
      )}
      <button type="button" className="toast-x" aria-label="Dismiss" onClick={dismissToast}>
        ×
      </button>
    </div>
  );
}

export function Kind({ kind }: { kind: "skill" | "mcp" | "plugin" }) {
  return <span className={`kind kind-${kind}`}>{{ skill: "Skill", mcp: "MCP server", plugin: "Plugin" }[kind]}</span>;
}

export function SparkIcon() {
  return (
    <svg width="14" height="14" viewBox="0 0 14 14" aria-hidden="true" className="spark">
      <path d="M7 1.2 8.2 5.8 12.8 7 8.2 8.2 7 12.8 5.8 8.2 1.2 7 5.8 5.8Z" fill="currentColor" />
    </svg>
  );
}

// A real modal: rendered outside #root, which is made inert so Tab can't reach the page behind.
// Focus moves into the dialog and goes back to whatever opened it on close.
export function Modal({ labelledBy, onClose, className, initialFocus, children, wide }: { labelledBy: string; onClose: () => void; className?: string; initialFocus?: string; children: ReactNode; wide?: boolean }) {
  const ref = useRef<HTMLDivElement>(null);
  const closeRef = useRef(onClose);
  closeRef.current = onClose;
  useEffect(() => {
    const trigger = document.activeElement as HTMLElement | null;
    const root = document.getElementById("root");
    root?.setAttribute("inert", "");
    const el = ref.current!;
    ((initialFocus ? el.querySelector<HTMLElement>(initialFocus) : null) ?? el).focus();
    const onKey = (e: KeyboardEvent) => {
      if (e.key === "Escape") { e.stopPropagation(); closeRef.current(); }
      if (e.key === "Tab") {
        const f = [...el.querySelectorAll<HTMLElement>('a[href], button:not([disabled]), input:not([disabled]), select:not([disabled]), summary, [tabindex]:not([tabindex="-1"])')].filter((x) => x.offsetParent !== null);
        if (!f.length) return;
        const first = f[0], last = f[f.length - 1];
        if (e.shiftKey && (document.activeElement === first || document.activeElement === el)) { e.preventDefault(); last.focus(); }
        else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus(); }
      }
    };
    el.addEventListener("keydown", onKey);
    return () => {
      el.removeEventListener("keydown", onKey);
      root?.removeAttribute("inert");
      if (trigger && document.contains(trigger)) trigger.focus();
    };
  }, []);
  return createPortal(
    <div className={`modal-backdrop ${wide ? "is-wide" : ""}`}>
      <div className={className} role="dialog" aria-modal="true" aria-labelledby={labelledBy} tabIndex={-1} ref={ref}>
        {children}
      </div>
    </div>,
    document.body,
  );
}
