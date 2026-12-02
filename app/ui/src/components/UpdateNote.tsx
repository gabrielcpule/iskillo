import { useEffect, useState } from "react";
import { RELEASES_URL, updateStatus, type UpdateStatus } from "../bridge/core";
import { copy } from "../copy";

/** How often, and how many times, to ask again while the launch-time check is still running. */
const POLL_MS = 2000;
const POLL_TRIES = 15;

/** The launch-time update check's result; null until known or outside the desktop app. */
export function useUpdateStatus(): UpdateStatus | null {
  const [status, setStatus] = useState<UpdateStatus | null>(null);
  useEffect(() => {
    let live = true;
    let timer: ReturnType<typeof setTimeout> | undefined;
    const ask = (triesLeft: number) => {
      updateStatus().then(
        (s) => {
          if (!live) return;
          setStatus(s);
          if (s?.state === "checking" && triesLeft > 0) timer = setTimeout(() => ask(triesLeft - 1), POLL_MS);
        },
        () => live && setStatus(null),
      );
    };
    ask(POLL_TRIES);
    return () => {
      live = false;
      clearTimeout(timer);
    };
  }, []);
  return status;
}

/**
 * A quiet line about a newer iskillo: never a prompt, never an error. Shows
 * nothing while checking, when the check is off, or when it couldn't run.
 */
export function UpdateNote({ status, showUpToDate = false }: { status: UpdateStatus | null; showUpToDate?: boolean }) {
  if (status?.state === "available") {
    return (
      <p className="update-note">
        {copy.appUpdate.available(status.version)}{" "}
        <a href={RELEASES_URL} target="_blank" rel="noreferrer">
          {copy.appUpdate.getIt}
        </a>
      </p>
    );
  }
  if (status?.state === "up-to-date" && showUpToDate) return <p className="muted">{copy.appUpdate.upToDate}</p>;
  return null;
}
