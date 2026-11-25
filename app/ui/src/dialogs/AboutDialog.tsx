import { copy } from "../copy";
import { Modal } from "../components/Modal";

/** Says what iskillo is and which version of the core is running. */
export function AboutDialog({ onClose }: { onClose: () => void }) {
  return (
    <Modal
      title={copy.about.title}
      onClose={onClose}
      actions={
        <button type="button" className="btn btn-primary" onClick={onClose}>
          {copy.about.done}
        </button>
      }
    >
      <p>{copy.about.body}</p>
    </Modal>
  );
}
