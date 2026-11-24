// PROTOTYPE pieces shared by Safety Check variants: the Explain this simulation and the Q13 gate state.
import { useState } from "react";
import type { SafetyFixture } from "../../fixtures";
import { useStore } from "../../store";

export function useDecision(fx: SafetyFixture) {
  const store = useStore();
  const hasHigh = fx.findings.some((f) => f.severity === "high");
  const [understood, setUnderstood] = useState(false);
  const [done, setDone] = useState<null | "off" | "on">(null);
  const install = (on: boolean) => {
    setDone(on ? "on" : "off");
    store.notify(
      on
        ? `Installed ${fx.name} and turned it on for Claude Code. Takes effect in new sessions.`
        : `Installed ${fx.name}, kept off. Turn it on from My setup when you're ready.`,
    );
  };
  return { hasHigh, understood, setUnderstood, done, install, canTurnOn: !hasHigh || understood };
}

export function useExplain() {
  const [state, setState] = useState<"idle" | "running" | "done">("idle");
  const run = () => {
    setState("running");
    setTimeout(() => setState("done"), 1400);
  };
  return { state, run };
}

export function ExplainBody({ fx, state }: { fx: SafetyFixture; state: "idle" | "running" | "done" }) {
  if (state === "idle") return null;
  if (state === "running")
    return (
      <p className="explain-running" role="status">
        <span className="explain-spinner" aria-hidden="true" /> Claude Code is reading the files. It can't run or change anything.
      </p>
    );
  return (
    <div className="explain-done" role="status">
      {fx.explain.map((p, i) => (
        <p key={i}>{p}</p>
      ))}
      <p className="explain-note">Written by Claude Code on this computer. It can add concerns, but it can't remove the findings above.</p>
    </div>
  );
}

/** "What it can do" ratings come from the linked finding, so the two never disagree. */
export function canDoLevel(fx: SafetyFixture, c: SafetyFixture["canDo"][number]) {
  return c.finding ? fx.findings.find((f) => f.id === c.finding)?.severity ?? null : null;
}
