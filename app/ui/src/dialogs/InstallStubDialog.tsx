import { copy } from "../copy";
import { Modal } from "../components/Modal";

/** Stands in for the Install dialog until it's built (#30). */
export function InstallStubDialog({ commit, onClose }: { commit: string; onClose: () => void }) {
  return (
    <Modal
      title={copy.safety.installStubTitle}
      onClose={onClose}
      actions={
        <button type="button" className="btn btn-primary" onClick={onClose}>
          {copy.safety.installStubDone}
        </button>
      }
    >
      <p>{copy.safety.installStubBody(commit)}</p>
    </Modal>
  );
}
