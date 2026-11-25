import { useEffect, useState } from "react";
import { coreVersion } from "../bridge/core";
import { copy } from "../copy";
import { Modal } from "../components/Modal";

/** Says what iskillo is and which version of the core is running. */
export function AboutDialog({ onClose }: { onClose: () => void }) {
  // undefined while asking; null when there's no desktop app to ask.
  const [version, setVersion] = useState<string | null | undefined>(undefined);
  useEffect(() => {
    let live = true;
    coreVersion().then(
      (v) => live && setVersion(v),
      () => live && setVersion(null),
    );
    return () => {
      live = false;
    };
  }, []);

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
      <p className="muted" aria-live="polite">
        {version === undefined ? copy.about.versionLoading : version === null ? copy.about.versionUnavailable : copy.about.version(version)}
      </p>
    </Modal>
  );
}
