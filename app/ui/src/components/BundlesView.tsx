import { useEffect, useId, useState } from "react";
import { listBundles, type Bundle, type BundlePart, type Bundles, type InventoryProblem, type McpEntry, type Sharing } from "../bridge/core";
import { useChanges } from "../changes";
import { copy } from "../copy";
import type { HarnessId } from "../harness";
import { HarnessShape } from "./HarnessShape";
import { SharingIcon, SwitchFace, switchKey } from "./InventoryTable";

export type LoadedBundles = { state: "loading" } | { state: "outside-desktop-app" } | { state: "failed"; reason: string } | { state: "found"; bundles: Bundles };

/** The bundles in one place, read again when `version` moves on; a re-read keeps the cards on screen. */
export function useBundles(version: number, project: string | null): LoadedBundles {
  const [loaded, setLoaded] = useState<LoadedBundles>({ state: "loading" });
  const [place, setPlace] = useState(project);
  if (place !== project) {
    setPlace(project);
    setLoaded({ state: "loading" });
  }
  useEffect(() => {
    let current = true;
    listBundles(project).then(
      (bundles) => current && setLoaded(bundles ? { state: "found", bundles } : { state: "outside-desktop-app" }),
      (error: unknown) => current && setLoaded({ state: "failed", reason: String(error) }),
    );
    return () => {
      current = false;
    };
  }, [version, project]);
  return loaded;
}

/** One switch on a card: what it turns on or off, for which AI tool, and why it can't be switched when it can't. */
type PartSwitch = {
  key: string;
  harness: HarnessId;
  name: string;
  on: boolean;
  inherited: boolean;
  sharing: Sharing | null;
  /** Why it can't be switched here; null when it can. */
  why: string | null;
  turn: (on: boolean, from: HTMLElement) => Promise<void>;
};

/**
 * The Bundles tab of My setup: one card per tool (prototype Scope A's
 * BundleList), listing its parts. Skills, MCP servers and plugins have the
 * same switches as their own tabs, through the same commands; programs,
 * hooks and instruction lines are labelled "Managed outside iskillo".
 */
export function BundlesPanel({ loaded, project }: { loaded: LoadedBundles; project: string | null }) {
  const changes = useChanges();
  const [pending, setPending] = useState<ReadonlySet<string>>(new Set());
  const busy = (key: string, change: Promise<void>) => {
    setPending((now) => new Set(now).add(key));
    void change.finally(() =>
      setPending((now) => {
        const next = new Set(now);
        next.delete(key);
        return next;
      }),
    );
  };

  if (loaded.state === "loading")
    return (
      <p className="muted" role="status">
        {copy.bundles.loading}
      </p>
    );
  if (loaded.state === "outside-desktop-app") return <p className="muted">{copy.bundles.outsideDesktopApp}</p>;
  if (loaded.state === "failed")
    return (
      <p className="setup-failed" role="alert">
        {copy.bundles.failed(loaded.reason)}
      </p>
    );
  const { bundles, harnesses, problems } = loaded.bundles;
  const switchesOf = (part: BundlePart): PartSwitch[] => partSwitches(part, harnesses, project, changes);
  return (
    <>
      {bundles.length === 0 ? (
        <p className="muted bundle-empty">{copy.bundles.empty}</p>
      ) : (
        <>
          <p className="muted bundle-hint">{copy.bundles.hint}</p>
          <div className="bundles">
            {bundles.map((bundle) => (
              <BundleCard key={bundle.id} bundle={bundle} switchesOf={switchesOf} pending={pending} busy={busy} />
            ))}
          </div>
        </>
      )}
      <Problems problems={problems} />
    </>
  );
}

function BundleCard({ bundle, switchesOf, pending, busy }: { bundle: Bundle; switchesOf: (part: BundlePart) => PartSwitch[]; pending: ReadonlySet<string>; busy: (key: string, change: Promise<void>) => void }) {
  const titleId = useId();
  const recognised = bundle.recognised.kind === "known" ? copy.bundles.known(bundle.recognised.repository) : copy.bundles.guessed[bundle.recognised.clue];
  return (
    <section className="bundle" aria-labelledby={titleId}>
      <header className="bundle-head">
        <h3 id={titleId}>{bundle.name}</h3>
        {bundle.description && <p className="muted">{bundle.description}</p>}
        <p className="bundle-recognised">{recognised}</p>
      </header>
      <ul aria-label={copy.bundles.partsLabel(bundle.name)}>
        {bundle.parts.map((part, at) => {
          const { name, detail } = words(part);
          const detailId = `${titleId}-part-${at}`;
          // Two parts switched under one name (the same Skill from two
          // places) would give two switches one label: name the place too.
          const twice = bundle.parts.filter((other) => other.kind === part.kind && words(other).name === name).length > 1;
          const switches = switchesOf(part).map((s) => (twice && detail ? { ...s, name: copy.bundles.partFrom(s.name, detail) } : s));
          return (
            <li key={`${part.kind}-${at}`} className="bundle-part">
              <span className="bundle-kind">{copy.bundles.kind[part.kind]}</span>
              <span className="bundle-name">
                <span>{name}</span>
                {detail && (
                  <span id={detailId} className="bundle-detail mono">
                    {detail}
                  </span>
                )}
              </span>
              {switches.length > 0 ? (
                <span className="bundle-switches">
                  {switches.map((s) => (
                    <span key={s.key} className="hlabel">
                      <HarnessShape id={s.harness} />
                      <Switch part={s} describedBy={detail ? detailId : null} busy={pending.has(s.key)} onTurn={(on, from) => busy(s.key, s.turn(on, from))} />
                    </span>
                  ))}
                </span>
              ) : part.kind === "skill" || part.kind === "mcpServer" || part.kind === "plugin" ? null : (
                <span className="pill-note bundle-switches">{copy.bundles.managedOutside}</span>
              )}
            </li>
          );
        })}
      </ul>
    </section>
  );
}

/** What a part is called on its card, and a line under it. */
function words(part: BundlePart): { name: string; detail: string | null } {
  switch (part.kind) {
    case "program":
      return { name: copy.bundles.program(part.name), detail: copy.bundles.programAt(part.at.shown) };
    case "plugin":
      return { name: copy.bundles.plugin(part.plugin.name, copy.harness[part.plugin.harness]), detail: part.plugin.version ? copy.plugins.version(part.plugin.version) : null };
    case "skill":
      return { name: part.item.name, detail: part.item.folder.shown };
    case "mcpServer":
      return { name: part.server.name, detail: part.server.harnesses.find((e) => e.definedIn)?.definedIn?.shown ?? null };
    case "hook":
      return { name: copy.bundles.hook(part.event, copy.harness[part.harness]), detail: part.from.kind === "plugin" ? copy.bundles.hookFromPlugin(part.from.plugin) : copy.bundles.hookIn(part.from.file.shown) };
    case "instructions":
      return { name: part.line.kind === "include" ? copy.bundles.include(part.line.file) : copy.bundles.section(part.line.heading), detail: copy.bundles.lineIn(part.file.shown) };
  }
}

/** The switches a part has on its card: one per AI tool that has it, read only where it can't be switched here. */
function partSwitches(part: BundlePart, harnesses: HarnessId[], project: string | null, changes: ReturnType<typeof useChanges>): PartSwitch[] {
  switch (part.kind) {
    case "skill": {
      const item = part.item;
      return harnesses.flatMap((harness) => {
        const entry = item.harnesses.find((e) => e.harness === harness);
        if (!entry) return [];
        const tool = copy.harness[harness];
        const setting = entry.project;
        const reason = entry.noSwitch ?? (setting?.switch.kind === "notPossible" ? setting.switch.reason : null);
        const why = entry.placement === "managedElsewhere" ? copy.bundles.managedByPlugin : reason ? copy.setup.notPossible[reason](tool) : null;
        return [{
          key: switchKey(item.id, harness),
          harness,
          name: item.name,
          on: entry.state === "on",
          inherited: setting !== undefined && setting.setHere === null,
          sharing: setting?.setHere ?? null,
          why,
          turn: (on: boolean, from: HTMLElement) => changes.turn(item.id, harness, on, from, project),
        }];
      });
    }
    case "mcpServer": {
      const server = part.server;
      return harnesses.flatMap((harness) => {
        const entry = server.harnesses.find((e) => e.harness === harness);
        if (!entry) return [];
        const tool = copy.harness[harness];
        const setting = entry.project;
        return [{
          key: switchKey(server.id, harness),
          harness,
          name: copy.bundles.mcpSwitch(server.name),
          on: entry.state === "on",
          inherited: setting !== undefined && setting.setHere === null && server.id.startsWith("settings/"),
          sharing: setting?.setHere ?? null,
          why: entry.managedBy ? managedWords(entry.managedBy) : entry.notPossible ? copy.mcp.notPossible[entry.notPossible](tool) : null,
          turn: (on: boolean, from: HTMLElement) => changes.turnMcp(server.id, harness, on, from, project),
        }];
      });
    }
    case "plugin": {
      const plugin = part.plugin;
      const tool = copy.harness[plugin.harness];
      const setting = plugin.project;
      const why = plugin.stateUnknown ? copy.plugins.unknownWhy : setting?.switch.kind === "notPossible" ? copy.setup.notPossible[setting.switch.reason](tool) : plugin.noSwitch ? copy.plugins.noSwitch[plugin.noSwitch] : null;
      return [{
        key: switchKey(plugin.id, plugin.harness),
        harness: plugin.harness,
        name: copy.bundles.pluginSwitch(plugin.name),
        on: plugin.state === "on",
        inherited: setting !== undefined && setting.setHere === null,
        sharing: setting?.setHere ?? null,
        why,
        turn: (on: boolean, from: HTMLElement) => changes.turnPlugin(plugin.id, plugin.harness, on, from, project),
      }];
    }
    default:
      return [];
  }
}

function managedWords(managed: NonNullable<McpEntry["managedBy"]>): string {
  switch (managed.kind) {
    case "plugin":
      return copy.mcp.managedBy.plugin(managed.plugin);
    case "claudeAiAccount":
      return copy.mcp.managedBy.claudeAiAccount;
    case "organization":
      return copy.mcp.managedBy.organization;
  }
}

/** A part's switch for one AI tool, labelled "<part> in <tool>"; read only, with the reason, when it can't be switched here. */
function Switch({ part, describedBy, busy, onTurn }: { part: PartSwitch; describedBy: string | null; busy: boolean; onTurn: (on: boolean, from: HTMLElement) => void }) {
  const whyId = useId();
  const tool = copy.harness[part.harness];
  const label = part.inherited ? copy.setup.inheritedLabel(part.name, tool) : copy.setup.switchLabel(part.name, tool);
  if (part.why) {
    return (
      <>
        <button type="button" role="switch" aria-checked={part.on} aria-disabled="true" aria-label={label} aria-describedby={describedBy ? `${whyId} ${describedBy}` : whyId} title={part.why} className={`switch switch-sm is-readonly${part.inherited ? " is-inherited" : ""}`}>
          <SwitchFace on={part.on} />
        </button>
        <span id={whyId} className="sr-only">
          {part.why}
        </span>
      </>
    );
  }
  return (
    <span className="setup-cell">
      <button
        type="button"
        role="switch"
        aria-checked={part.on}
        aria-busy={busy || undefined}
        aria-label={label}
        aria-describedby={describedBy ?? undefined}
        className={`switch switch-sm${busy ? " is-busy" : ""}${part.inherited ? " is-inherited" : ""}`}
        onClick={(event) => {
          if (!busy) onTurn(!part.on, event.currentTarget);
        }}
      >
        <SwitchFace on={part.on} />
      </button>
      {part.sharing && (
        <span className="setup-override">
          <span className={`storage storage-${part.sharing}`} title={copy.setup.sharingTitle[part.sharing]}>
            <SharingIcon sharing={part.sharing} />
            {copy.setup.sharing[part.sharing]}
          </span>
        </span>
      )}
    </span>
  );
}

function Problems({ problems }: { problems: InventoryProblem[] }) {
  if (problems.length === 0) return null;
  return (
    <section className="setup-problems" aria-labelledby="bundles-problems-title">
      <h3 id="bundles-problems-title">{copy.setup.problemsHeading}</h3>
      <ul>
        {problems.map((p) => (
          <li key={p.kind === "danglingLink" ? p.link.path : p.file.path}>{p.kind === "danglingLink" ? copy.setup.danglingLink(p.link.shown) : copy.setup.unreadableFile(p.file.shown)}</li>
        ))}
      </ul>
    </section>
  );
}
