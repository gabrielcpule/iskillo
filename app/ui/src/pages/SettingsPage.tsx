import { useEffect, useId, useRef, useState, type ReactNode } from "react";
import { getSettings, saveSettings, type ClearedHistory, type LoadedSettings, type Settings, type SettingsFailure } from "../bridge/core";
import { HarnessShape } from "../components/HarnessShape";
import { UpdateNote, useUpdateStatus } from "../components/UpdateNote";
import { copy } from "../copy";
import { AboutDialog } from "../dialogs/AboutDialog";
import { ClearHistoryDialog } from "../dialogs/ClearHistoryDialog";
import type { HarnessId } from "../harness";
import { PageFrame } from "../shell/PageFrame";

type Load = { s: "loading" } | { s: "outside" } | { s: "failed"; reason: string } | { s: "ready"; loaded: LoadedSettings };
type Save = { s: "idle" } | { s: "saved" } | { s: "failed"; message: string | null };

/** The AI tools Explain this can use, in the order it picks one automatically. */
const EXPLAIN_HARNESSES: readonly HarnessId[] = ["claude", "codex"];

export function SettingsPage() {
  const t = copy.settings;
  const [aboutOpen, setAboutOpen] = useState(false);
  const [load, setLoad] = useState<Load>({ s: "loading" });
  const [save, setSave] = useState<Save>({ s: "idle" });
  const status = useUpdateStatus();
  // Which save is current, so an older answer never overwrites a newer choice.
  const saving = useRef(0);

  useEffect(() => {
    let live = true;
    getSettings().then(
      (loaded) => live && setLoad(loaded ? { s: "ready", loaded } : { s: "outside" }),
      (error) => live && setLoad({ s: "failed", reason: String(error) }),
    );
    return () => {
      live = false;
    };
  }, []);

  const change = (next: Settings) => {
    if (load.s !== "ready") return;
    const before = load.loaded;
    const mine = ++saving.current;
    setLoad({ s: "ready", loaded: { ...before, settings: next } });
    setSave({ s: "idle" });
    saveSettings(next).then(
      () => mine === saving.current && (setLoad({ s: "ready", loaded: { settings: next, problem: null } }), setSave({ s: "saved" })),
      (failure: SettingsFailure) => {
        if (mine !== saving.current) return;
        setLoad({ s: "ready", loaded: before });
        setSave({ s: "failed", message: "message" in failure ? failure.message : null });
      },
    );
  };

  return (
    <PageFrame title={copy.nav.settings} lede={copy.pages.settings.lede}>
      {load.s === "loading" && <p className="muted">{t.loading}</p>}
      {load.s === "outside" && <p className="muted">{t.outsideDesktopApp}</p>}
      {load.s === "failed" && <p className="field-error">{t.failed(load.reason)}</p>}
      {load.s === "ready" && (
        <SettingsForm loaded={load.loaded} save={save} onChange={change} status={<UpdateNote status={status} showUpToDate />} />
      )}

      {load.s !== "outside" && <HistorySection />}

      <section className="page-section" aria-labelledby="settings-about">
        <h2 id="settings-about">{t.aboutHeading}</h2>
        <button type="button" className="btn" onClick={() => setAboutOpen(true)}>
          {t.aboutOpen}
        </button>
      </section>
      {aboutOpen && <AboutDialog onClose={() => setAboutOpen(false)} />}
    </PageFrame>
  );
}

/** History: Clear history, behind a confirmation that says what can no longer be undone. */
function HistorySection() {
  const t = copy.settings;
  const [open, setOpen] = useState(false);
  const [cleared, setCleared] = useState<ClearedHistory | null>(null);
  return (
    <section className="page-section settings-section" aria-labelledby="settings-history">
      <h2 id="settings-history">{t.historyHeading}</h2>
      <p className="settings-lede">{t.historyLede}</p>
      <div>
        <button type="button" className="btn" onClick={() => setOpen(true)}>
          {t.clearHistory}
        </button>
      </div>
      <p className="settings-saved" role="status">
        {cleared ? t.historyCleared(cleared.entries.length, cleared.bytes) : ""}
      </p>
      {cleared && cleared.notRemoved.length > 0 && <p className="muted">{t.historyNotRemoved(cleared.notRemoved.length)}</p>}
      {open && (
        <ClearHistoryDialog
          onClose={() => setOpen(false)}
          onCleared={(done) => {
            setCleared(done);
            setOpen(false);
          }}
        />
      )}
    </section>
  );
}

function SettingsForm({
  loaded,
  save,
  onChange,
  status,
}: {
  loaded: LoadedSettings;
  save: Save;
  onChange: (next: Settings) => void;
  status: ReactNode;
}) {
  const t = copy.settings;
  const id = useId();
  const { settings, problem } = loaded;
  const choose = (explainHarness: HarnessId | null) => onChange({ ...settings, explainHarness });

  return (
    <>
      {problem && (
        <div className="settings-problem">
          <p>{t.problem}</p>
          <p className="muted mono settings-detail">{problem.reason}</p>
        </div>
      )}

      <p className="settings-saved" role="status">
        {save.s === "saved" ? t.saved : ""}
      </p>
      {save.s === "failed" && (
        <div className="settings-problem" role="alert">
          <p>{t.saveFailed}</p>
          {save.message && <p className="muted mono settings-detail">{save.message}</p>}
        </div>
      )}

      <section className="page-section settings-section" aria-labelledby={`${id}-explain`}>
        <h2 id={`${id}-explain`}>{t.explainHeading}</h2>
        <p className="settings-lede">{t.explainLede}</p>
        <p className="field-label" id={`${id}-legend`}>
          {t.explainLegend}
        </p>
        <div className="choices" role="radiogroup" aria-labelledby={`${id}-legend`}>
          <Choice
            name={`${id}-harness`}
            label={t.automatic}
            detail={t.automaticDetail}
            checked={settings.explainHarness === null}
            onCheck={() => choose(null)}
          />
          {EXPLAIN_HARNESSES.map((h) => (
            <Choice key={h} name={`${id}-harness`} harness={h} label={copy.harness[h]} checked={settings.explainHarness === h} onCheck={() => choose(h)} />
          ))}
          <Choice name={`${id}-harness`} harness="opencode" label={copy.harness.opencode} detail={t.notOffered} checked={false} disabled onCheck={() => {}} />
        </div>
      </section>

      <section className="page-section settings-section" aria-labelledby={`${id}-updates`}>
        <h2 id={`${id}-updates`}>{t.updatesHeading}</h2>
        <div className="setting-row">
          <button
            type="button"
            role="switch"
            className="switch"
            aria-checked={settings.checkForUpdates}
            aria-labelledby={`${id}-check-label`}
            aria-describedby={`${id}-check-detail`}
            onClick={() => onChange({ ...settings, checkForUpdates: !settings.checkForUpdates })}
          >
            <span className="switch-track" aria-hidden="true">
              <span className="switch-thumb" />
            </span>
            <span className="switch-text" aria-hidden="true">
              {settings.checkForUpdates ? t.on : t.off}
            </span>
          </button>
          <div className="setting-text">
            <p className="setting-label" id={`${id}-check-label`}>
              {t.checkForUpdates}
            </p>
            <p className="muted setting-detail" id={`${id}-check-detail`}>
              {t.checkForUpdatesDetail}
            </p>
          </div>
        </div>
        {status}
      </section>

      <section className="page-section settings-section" aria-labelledby={`${id}-privacy`}>
        <h2 id={`${id}-privacy`}>{t.privacyHeading}</h2>
        <p className="settings-lede">{t.privacy}</p>
      </section>
    </>
  );
}

function Choice({
  name,
  harness,
  label,
  detail,
  checked,
  disabled,
  onCheck,
}: {
  name: string;
  harness?: HarnessId;
  label: string;
  detail?: string;
  checked: boolean;
  disabled?: boolean;
  onCheck: () => void;
}) {
  const id = useId();
  return (
    <div className={disabled ? "choice is-disabled" : "choice"}>
      <input
        type="radio"
        id={id}
        name={name}
        checked={checked}
        disabled={disabled}
        aria-describedby={detail ? `${id}-detail` : undefined}
        onChange={(e) => e.target.checked && onCheck()}
      />
      <label htmlFor={id}>
        {harness && <HarnessShape id={harness} />}
        {label}
      </label>
      {detail && (
        <p className="choice-detail" id={`${id}-detail`}>
          {detail}
        </p>
      )}
    </div>
  );
}
