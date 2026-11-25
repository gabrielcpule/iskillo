// The AI tools (Harnesses) iskillo manages, and the shape that stands for each.
// Shapes, not colour alone, tell them apart, so the UI stays colour-blind safe.
export type HarnessId = "claude" | "codex" | "opencode";
export type HarnessShapeKind = "circle" | "square" | "triangle";

export const HARNESSES: readonly { id: HarnessId; shape: HarnessShapeKind }[] = [
  { id: "claude", shape: "circle" },
  { id: "codex", shape: "square" },
  { id: "opencode", shape: "triangle" },
];

export function shapeOf(id: HarnessId): HarnessShapeKind {
  return HARNESSES.find((h) => h.id === id)!.shape;
}
