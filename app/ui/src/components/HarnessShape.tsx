import { copy } from "../copy";
import { shapeOf, type HarnessId } from "../harness";

/** The AI tool's glyph: circle (Claude Code), square (Codex), triangle (OpenCode). Decorative. */
export function HarnessShape({ id, size = 12 }: { id: HarnessId; size?: number }) {
  const shape = shapeOf(id);
  return (
    <svg className={`hshape hshape-${id}`} width={size} height={size} viewBox="0 0 12 12" aria-hidden="true">
      {shape === "circle" && <circle cx="6" cy="6" r="5" />}
      {shape === "square" && <rect x="1.2" y="1.2" width="9.6" height="9.6" rx="1.5" />}
      {shape === "triangle" && <path d="M6 1 L11.2 10.5 H0.8 Z" />}
    </svg>
  );
}

/** The glyph followed by the AI tool's name. */
export function HarnessLabel({ id }: { id: HarnessId }) {
  return (
    <span className="hlabel">
      <HarnessShape id={id} />
      {copy.harness[id]}
    </span>
  );
}
