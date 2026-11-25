// Check my setup's Findings in the UI's words. The core sends each Finding's
// kind with its values; the words come from copy.check, so a translation can
// order them its own way. Rule Findings use the Safety Check rule's own copy.
import type { SetupFinding, SkillsPlace } from "./bridge/core";
import { copy } from "./copy";
import type { HarnessId } from "./harness";

export interface FindingWords {
  title: string;
  detail: string;
  /** Paths and names, shown as secondary text. */
  secondary: string[];
  /** What fixing it means (the fix iskillo offers, or what the user can do). */
  ifFixed: string;
  /** The fix's mechanics, behind "Show steps". Empty when iskillo has no fix. */
  steps: string[];
  /** The fix button, when iskillo offers a fix. */
  fixLabel: string | null;
}

const tools = (ids: HarnessId[]) => copy.check.list(ids.map((id) => copy.harness[id]));
const placeWords = (place: SkillsPlace) => ("harness" in place ? copy.check.place.harness(copy.harness[place.harness]) : copy.check.place.library);

export function findingWords(finding: SetupFinding): FindingWords {
  const kind = finding.kind;
  const at = finding.location ? [finding.location.line ? `${finding.location.file.shown}:${finding.location.line}` : finding.location.file.shown] : [];
  switch (kind.kind) {
    case "mismatch": {
      const off = tools(kind.offIn);
      const on = tools(kind.onIn);
      const n = kind.skills.length;
      return {
        title: copy.check.mismatch.title(n, off, on),
        detail: copy.check.mismatch.detail(n, off, on, kind.onIn.length),
        secondary: [copy.check.someNames(kind.skills)],
        ifFixed: copy.check.mismatch.ifFixed(off, on),
        steps: [...(finding.fix?.turnOff ?? []).map((t) => copy.check.mismatch.step(t.skills, copy.harness[t.harness], t.file.shown)), copy.check.backupStep],
        fixLabel: copy.check.mismatch.fix(n, on),
      };
    }
    case "seenTwice":
      return {
        title: copy.check.seenTwice.title(kind.skills.length, copy.harness[kind.harness]),
        detail: copy.check.seenTwice.detail(copy.harness[kind.harness]),
        secondary: [copy.check.someNames(kind.skills)],
        ifFixed: copy.check.seenTwice.ifFixed,
        steps: [],
        fixLabel: null,
      };
    case "leftoverFolder":
      return {
        title: copy.check.leftover.title(placeWords(kind.place)),
        detail: copy.check.leftover.detail(tools(finding.harnesses), finding.harnesses.length),
        secondary: [kind.folder.shown],
        ifFixed: copy.check.leftover.ifFixed,
        steps: [],
        fixLabel: null,
      };
    case "danglingLink":
      return {
        title: copy.check.dangling.title(placeWords(placeOfLink(kind.link.shown))),
        detail: copy.check.dangling.detail(kind.target),
        secondary: [kind.link.shown],
        ifFixed: copy.check.dangling.ifFixed,
        steps: [],
        fixLabel: null,
      };
    case "unreadableFile":
      return {
        title: copy.check.unreadable.title,
        detail: copy.check.unreadable.detail(kind.reason),
        secondary: [kind.file.shown],
        ifFixed: copy.check.unreadable.ifFixed,
        steps: [],
        fixLabel: null,
      };
    case "rule":
      return {
        title: finding.title,
        detail: finding.explanation,
        secondary: [finding.item ? copy.check.rule.where(finding.item.name, at[0] ?? "") : at[0] ?? "", ...finding.alsoIn.map((l) => copy.check.rule.alsoIn(l.line ? `${l.file.shown}:${l.line}` : l.file.shown))].filter(Boolean),
        ifFixed: copy.check.rule.ifFixed,
        steps: [],
        fixLabel: null,
      };
  }
}

/** Whose skills folder a link is in, from its shown path. */
function placeOfLink(shown: string): SkillsPlace {
  const folder = shown.replace(/\\/g, "/");
  if (folder.includes("/.agents/skills/")) return { library: null } as unknown as SkillsPlace;
  if (folder.includes("/.codex/")) return { harness: "codex" };
  if (folder.includes("/opencode/")) return { harness: "opencode" };
  return { harness: "claude" };
}
