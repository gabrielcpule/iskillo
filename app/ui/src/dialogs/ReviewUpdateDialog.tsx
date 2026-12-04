import { copy } from "../copy";
import { Modal } from "../components/Modal";

const words = copy.reviewUpdate;

/**
 * "Review update" in v0.1: says a newer version is out, that seeing what
 * changed comes next (v0.2), and links to where it came from. It never
 * applies anything.
 */
export function ReviewUpdateDialog({ name, version, link, onClose }: { name: string; version: string | null; link: string | null; onClose: () => void }) {
  return (
    <Modal
      title={words.title(name)}
      onClose={onClose}
      actions={
        <button type="button" className="btn btn-primary" onClick={onClose}>
          {words.close}
        </button>
      }
    >
      <p className="review-update-next">
        <b>{words.comingNext}</b>
      </p>
      <p>{words.body}</p>
      {version && <p>{words.version(version)}</p>}
      <p>
        {link ? (
          <a href={link} target="_blank" rel="noreferrer">
            {words.source}
          </a>
        ) : (
          <span className="muted">{words.noSource}</span>
        )}
      </p>
      <p className="muted">{words.nothingChanges}</p>
    </Modal>
  );
}
