import { Modal } from "../components/Modal";
import { copy } from "../copy";

/**
 * Asked before the first project change saved in a file the team shares
 * through git (ADR 0006): OpenCode's project settings, Codex's project
 * config. Names the file and says teammates get the change. Nothing is
 * written unless the user saves; focus goes back to the switch either way.
 */
export function ShareDialog({ tool, file, onSave, onClose }: { tool: string; file: string; onSave: () => void; onClose: () => void }) {
  return (
    <Modal
      title={copy.share.title}
      onClose={onClose}
      actions={
        <>
          <button type="button" className="btn" onClick={onClose}>
            {copy.share.cancel}
          </button>
          <button type="button" className="btn btn-primary" onClick={onSave}>
            {copy.share.confirm}
          </button>
        </>
      }
    >
      <p>{copy.share.where(tool)}</p>
      <p className="mono share-file">{file}</p>
      <p>{copy.share.teammates}</p>
      <p className="muted">{copy.share.once}</p>
    </Modal>
  );
}
