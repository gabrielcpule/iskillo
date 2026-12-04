// Check my setup's findings in the UI's words. The core sends each finding's
// kind with its values; the words come from copy.check, so a translation can
// order them its own way. Rule findings use the Safety Check rule's own copy.
import type { FixBlocked, SetupCheck, SetupFinding, SetupLocation, SkillsPlace } from "./bridge/core";
import { copy } from "./copy";
import type { HarnessId } from "./harness";

export interface FindingWords {
  title: string;
  detail: string;
  /** Paths and names, shown as secondary text. */
  secondary: string[];
  /** The fix iskillo offers; null when it has none. */
  fix: { label: string; outcome: string; steps: string[] } | null;
  /** Without a fix, what the user can do. */
  todo: string;
}

const tools = (ids: HarnessId[]) => copy.check.list(ids.map((id) => copy.harness[id]));
const placeWords = (place: SkillsPlace) => (place === "library" ? copy.check.place.library : copy.check.place.harness(copy.harness[place.harness]));
const at = (location: SetupLocation) => (location.line ? `${location.file.shown}:${location.line}` : location.file.shown);

function blockedWords(blocked: FixBlocked): string {
  const c = copy.check.blocked;
  switch (blocked.kind) {
    case "wouldAlsoTurnOff":
      return c.wouldAlsoTurnOff(copy.check.someNames(blocked.skills), copy.harness[blocked.harness]);
    case "nameIsAPattern":
      return c.nameIsAPattern(blocked.skill, copy.harness[blocked.harness]);
    case "settingsUnusable":
      return c.settingsUnusable(blocked.file);
    case "nothingToChange":
      return c.nothingToChange(copy.harness[blocked.harness]);
  }
}

/** Exactly what a check did and didn't look into, in two sentences. */
export function coverageWords(check: SetupCheck): { count: string; coverage: string } {
  const c = copy.check;
  return {
    count: c.counted(check.itemsChecked, check.itemsPartlyChecked),
    coverage: c.coverage(check.checked.map((k) => c.covered[k]).join("; "), check.notChecked.map((k) => c.notCovered[k]).join("; ")),
  };
}

export function findingWords(finding: SetupFinding): FindingWords {
  const { kind } = finding;
  const c = copy.check;
  switch (kind.kind) {
    case "mismatch": {
      const off = tools(kind.offIn);
      const on = tools(kind.onIn);
      const n = kind.skills.length;
      return {
        title: c.mismatch.title(n, off, on),
        detail: c.mismatch.detail(n, off, on, kind.onIn.length),
        secondary: [c.someNames(kind.skills)],
        fix: finding.fix && {
          label: c.mismatch.fix(n, on),
          outcome: c.mismatch.outcome(off, on),
          steps: [...finding.fix.turnOff.map((t) => c.mismatch.step(t.skills, copy.harness[t.harness], t.file.shown)), c.backupStep],
        },
        todo: finding.fixBlocked ? blockedWords(finding.fixBlocked) : "",
      };
    }
    case "seenTwice": {
      const tool = copy.harness[kind.harness];
      return { title: c.seenTwice.title(kind.skills.length, tool), detail: c.seenTwice.detail(tool), secondary: [c.someNames(kind.skills)], fix: null, todo: c.seenTwice.todo };
    }
    case "leftoverFolder":
      return {
        title: c.leftover.title(placeWords(kind.place)),
        detail: c.leftover.detail(tools(finding.harnesses), finding.harnesses.length),
        secondary: [kind.folder.shown],
        fix: null,
        todo: c.leftover.todo,
      };
    case "danglingLink":
      return { title: c.dangling.title(placeWords(kind.place)), detail: c.dangling.detail(kind.target), secondary: [kind.link.shown], fix: null, todo: c.dangling.todo };
    case "unreadableFile":
      return { title: c.unreadable.title, detail: c.unreadable.detail, secondary: [finding.location ? at(finding.location) : kind.file.shown], fix: null, todo: c.unreadable.todo };
    case "notChecked":
      if (finding.severity === "info") {
        return {
          title: c.notChecked.ordinaryTitle(kind.items.length),
          detail: c.notChecked.ordinaryDetail,
          secondary: [c.someNames(kind.items.map((i) => i.name))],
          fix: null,
          todo: c.notChecked.ordinaryTodo,
        };
      }
      return {
        title: c.notChecked.title(c.list(kind.items.map((i) => i.name))),
        detail: c.notChecked.detail,
        secondary: kind.items.flatMap((i) => [...i.skipped.map((s) => c.notChecked.file(s.file.shown, c.notChecked.skipped[s.reason])), ...(i.more > 0 ? [c.notChecked.more(i.more)] : [])]),
        fix: null,
        todo: c.notChecked.todo,
      };
    case "rule": {
      const where = finding.location ? [finding.item ? c.rule.where(finding.item.name, at(finding.location)) : at(finding.location)] : [];
      return { title: finding.title, detail: finding.explanation, secondary: [...where, ...finding.alsoIn.map((l) => c.rule.alsoIn(at(l)))], fix: null, todo: c.rule.todo };
    }
  }
}
