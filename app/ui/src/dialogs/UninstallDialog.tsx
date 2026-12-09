import { useEffect, useRef, useState } from "react";
import { planUninstall, uninstall, type ShownPath, type Step } from "../bridge/core";
import type { KeptSetting, UninstallFailure, UninstallPlan } from "../bridge/uninstall";
import { useChanges } from "../changes";
import { HarnessShape } from "../components/HarnessShape";
import { Modal } from "../components/Modal";
import { copy } from "../copy";
import type { HarnessId } from "../harness";

const words = copy.uninstall;

type Preview = { state: "loading" } | { state: "found"; plan: UninstallPlan } | { state: "failed"; failure: UninstallFailure };

/** One line of the preview: who it's about, what happens, and the file. */
type Row = { harness: HarnessId | null; text: string; file: string; tone?: "stays" | "breaks" };

/**
 * "Uninstall <skill> from everywhere?": the impact preview, worked out by the
 * core before anything is written. It lists every AI tool that loses the
 * skill and every file it changes (the library folder, the lock record, each
 * link, each setting), then what stops working (links in a project's own
 * files, left alone) and the settings that stay, with the backup note. "Keep
 * it" has focus when it opens. Uninstalling sends back exactly this preview;
 * if anything changed since, nothing is changed and the preview is worked out
 * again.
 */
export function UninstallDialog({ itemId, name, onClose, onDone }: { itemId: string; name: string; onClose: () => void; onDone: () => void }) {
  const changes = useChanges();
  const keep = useRef<HTMLButtonElement>(null);
  const [preview, setPreview] = useState<Preview>({ state: "loading" });
  const [busy, setBusy] = useState(false);
  const [problem, setProblem] = useState<string | null>(null);
  const [reload, setReload] = useState(0);

  useEffect(() => {
    let current = true;
    planUninstall(itemId).then(
      (plan) => current && setPreview({ state: "found", plan }),
      (failure: UninstallFailure) => current && setPreview({ state: "failed", failure }),
    );
    return () => {
      current = false;
    };
  }, [itemId, reload]);

  const confirm = async () => {
    if (preview.state !== "found" || busy) return;
    setBusy(true);
    setProblem(null);
    try {
      const entry = await uninstall(preview.plan);
      changes.installed(entry);
      onDone();
    } catch (error) {
      const failure = error as UninstallFailure;
      setProblem(failureWords(failure));
      if (failure.kind === "changed-outside" || failure.kind === "changed-since-shown") setReload((n) => n + 1);
      keep.current?.focus();
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title={words.title(name)}
      onClose={onClose}
      initialFocus={keep}
      size="wide"
      actions={
        <>
          <button ref={keep} type="button" className="btn btn-quiet" onClick={onClose}>
            {words.keep}
          </button>
          <button type="button" className="btn btn-danger" disabled={preview.state !== "found" || busy} aria-busy={busy || undefined} onClick={() => void confirm()}>
            {words.confirm}
          </button>
        </>
      }
    >
      <p>{words.lede}</p>
      {preview.state === "loading" && (
        <p className="muted" role="status">
          {words.loading}
        </p>
      )}
      {preview.state === "failed" && (
        <p className="uninstall-problem" role="alert">
          {failureWords(preview.failure)}
        </p>
      )}
      {preview.state === "found" && <Impact plan={preview.plan} />}
      {problem && (
        <p className="uninstall-problem" role="alert">
          {problem}
        </p>
      )}
      <p className="muted">{words.backup}</p>
    </Modal>
  );
}

function Impact({ plan }: { plan: UninstallPlan }) {
  const rows = rowsOf(plan);
  return (
    <ul className="uninstall-impact" aria-label={words.listLabel(rows.length)}>
      {rows.map((row, i) => (
        <li key={i} className={row.tone ? `is-${row.tone}` : undefined}>
          <span className="uninstall-who">
            {row.harness ? (
              <span className="htoken">
                <span className="htoken-tile">
                  <HarnessShape id={row.harness} size={13} />
                </span>
                {copy.harness[row.harness]}
              </span>
            ) : (
              words.library
            )}
          </span>
          <span className="uninstall-what">{row.text}</span>
          <code className="uninstall-file">{row.file}</code>
        </li>
      ))}
    </ul>
  );
}

/** The preview's lines: the library first, then each AI tool (how it loses the skill, then its files), then what stops working and what stays. */
function rowsOf(plan: UninstallPlan): Row[] {
  const rows: Row[] = [];
  for (const step of plan.plan.steps.filter((s) => s.harness === null)) {
    const text = step.change.kind === "unlink" ? words.removeLibraryLink : step.file.path === plan.folder.path ? words.removeFolder(plan.skill) : words.removeRecord;
    rows.push({ harness: null, text, file: step.file.shown });
  }
  for (const affected of plan.harnesses) {
    const tool = copy.harness[affected.harness];
    if (affected.readsLibrary) rows.push({ harness: affected.harness, text: words.stopsSeeing(tool), file: plan.folder.shown });
    for (const step of plan.plan.steps.filter((s) => s.harness === affected.harness)) rows.push({ harness: affected.harness, text: stepWords(step, tool), file: step.file.shown });
  }
  for (const broken of plan.brokenLinks) {
    rows.push({ harness: null, text: words.brokenLink(broken.project ?? words.aProject), file: broken.link.shown, tone: "breaks" });
  }
  for (const kept of plan.kept) rows.push({ harness: kept.harness, text: keptWords(kept), file: kept.file.shown, tone: "stays" });
  for (const pinned of plan.pinned ?? []) rows.push({ harness: pinned.harness, text: words.keptPinned(copy.harness[pinned.harness]), file: pinned.copy.shown, tone: "stays" });
  return rows;
}

function projectName(path: ShownPath | null | undefined): string | null {
  if (!path) return null;
  return path.path.split(/[\\/]/).filter(Boolean).pop() ?? path.shown;
}

function stepWords(step: Step, tool: string): string {
  switch (step.change.kind) {
    case "unlink":
      return words.removeLink(tool);
    case "clearSetting": {
      const project = projectName(step.project);
      return project ? words.clearSettingIn(tool, project) : words.clearSetting(tool);
    }
    default:
      return words.otherChange(tool);
  }
}

function keptWords(kept: KeptSetting): string {
  const tool = copy.harness[kept.harness];
  const project = kept.project ?? words.aProject;
  switch (kept.reason.kind) {
    case "sharedViaGit":
      return words.keptShared(tool, project);
    case "otherSkillsUseIt":
      return words.keptOthers(tool, copy.check.list(kept.reason.skills));
    case "outsideProject":
      return words.keptOutside(tool, project);
    case "pinnedThere":
      return words.keptPinnedSwitch(tool);
  }
}

function failureWords(failure: UninstallFailure): string {
  switch (failure.kind) {
    case "not-found":
      return words.notFound;
    case "installed-by":
      return words.installedBy(failure.item);
    case "comes-with-plugin":
      return words.comesWithPlugin(failure.item, failure.plugin);
    case "not-in-library":
      return words.notInLibrary(failure.item);
    case "not-a-folder":
      return words.notAFolder(failure.item);
    case "nested-skills":
      return words.nestedSkills(failure.item, copy.check.list(failure.nested));
    case "changed-outside":
      return words.changedOutside(failure.file);
    case "changed-since-shown":
      return words.changedSinceShown;
    case "desktop-only":
      return words.desktopOnly;
    case "other":
      return words.failed(failure.message);
  }
}
