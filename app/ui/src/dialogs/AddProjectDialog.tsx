import { useId, useRef, useState, type FormEvent } from "react";
import { addProject, type Projects } from "../bridge/core";
import { Modal } from "../components/Modal";
import { copy } from "../copy";

/**
 * "Add a project folder": the folder's path, remembered by iskillo only (its
 * data folder). The AI tools' own settings don't change.
 */
export function AddProjectDialog({ onAdded, onClose }: { onAdded: (projects: Projects, folder: string) => void; onClose: () => void }) {
  const [folder, setFolder] = useState("");
  const [problem, setProblem] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const input = useRef<HTMLInputElement>(null);
  const hintId = useId();
  const problemId = useId();
  const formId = useId();

  const submit = async (event: FormEvent) => {
    event.preventDefault();
    const path = folder.trim();
    if (!path || busy) return;
    setBusy(true);
    try {
      const projects = await addProject(path);
      onAdded(projects, path);
    } catch (error) {
      setProblem(copy.setup.addProjectFailed(error instanceof Error ? error.message : String(error)));
      input.current?.focus();
    } finally {
      setBusy(false);
    }
  };

  return (
    <Modal
      title={copy.setup.addProjectTitle}
      onClose={onClose}
      initialFocus={input}
      actions={
        <>
          <button type="button" className="btn" onClick={onClose}>
            {copy.setup.addProjectCancel}
          </button>
          <button type="submit" form={formId} className="btn btn-primary" disabled={!folder.trim() || busy}>
            {copy.setup.addProjectSubmit}
          </button>
        </>
      }
    >
      <form id={formId} className="add-project" onSubmit={(event) => void submit(event)}>
        <label className="add-project-field">
          <span>{copy.setup.addProjectField}</span>
          <input
            ref={input}
            className="input mono"
            value={folder}
            onChange={(event) => {
              setFolder(event.target.value);
              setProblem(null);
            }}
            aria-describedby={problem ? `${hintId} ${problemId}` : hintId}
            aria-invalid={problem ? true : undefined}
            spellCheck={false}
            autoComplete="off"
          />
        </label>
        <p id={hintId} className="muted add-project-hint">
          {copy.setup.addProjectHint}
        </p>
        {problem && (
          <p id={problemId} className="add-project-problem" role="alert">
            {problem}
          </p>
        )}
      </form>
    </Modal>
  );
}
