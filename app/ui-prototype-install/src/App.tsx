// PROTOTYPE, throwaway. Three variants each of (4) Install targeting and (5) Item detail, switchable via
// ?screen=install|detail&variant=A|B|C, plus &entry= / &item= to swap fixtures. Built from the 2026-11-24 handoff.
import { useCallback, useEffect, useState } from 'react';
import { COUNTS, DETAIL_ITEMS, HARNESSES, INSTALL_ENTRIES, TOP_PROJECTS, type InstallEntry } from './fixtures';
import { CompatBadge, FindingsSummary, HarnessName } from './ui';
import { useInstall, type InstallApi } from './install/model';
import { InstallA, name as nameA } from './install/InstallA';
import { InstallB, name as nameB } from './install/InstallB';
import { InstallC, name as nameC } from './install/InstallC';
import { useItem, type ItemApi } from './detail/model';
import { DetailA, name as dA } from './detail/DetailA';
import { DetailB, name as dB } from './detail/DetailB';
import { DetailC, name as dC } from './detail/DetailC';
import { PrototypeSwitcher } from './PrototypeSwitcher';
import { Inspector } from './Inspector';

export type Screen = 'install' | 'detail';
const VARIANTS = ['A', 'B', 'C'] as const;
const NAMES: Record<Screen, Record<string, string>> = {
  install: { A: nameA, B: nameB, C: nameC },
  detail: { A: dA, B: dB, C: dC },
};

function readParams() {
  const q = new URLSearchParams(location.search);
  const screen = (q.get('screen') === 'detail' ? 'detail' : 'install') as Screen;
  const variant = VARIANTS.includes(q.get('variant') as never) ? (q.get('variant') as string) : 'A';
  const entry = q.get('entry') ?? 'clean';
  const item = q.get('item') ?? 'firecrawl';
  return { screen, variant, entry, item };
}

export default function App() {
  const [params, setParams] = useState(readParams);
  const update = useCallback((patch: Partial<ReturnType<typeof readParams>>) => {
    setParams((p) => {
      const next = { ...p, ...patch };
      const q = new URLSearchParams(next as Record<string, string>);
      history.replaceState(null, '', `?${q}`);
      return next;
    });
  }, []);
  useEffect(() => {
    if (!location.search) update({});
  }, [update]);

  const entry = INSTALL_ENTRIES.find((e) => e.key === params.entry) ?? INSTALL_ENTRIES[0];
  const item = DETAIL_ITEMS.find((i) => i.key === params.item) ?? DETAIL_ITEMS[0];

  return (
    <div className="app">
      <a href="#main" className="skip">
        Skip to content
      </a>
      <Rail screen={params.screen} />
      <main id="main" className="main">
        {params.screen === 'install' ? (
          <InstallScreen
            key={`${entry.key}-${params.variant}`}
            entry={entry}
            variant={params.variant}
            onOpenDetail={() => update({ screen: 'detail', item: 'firecrawl' })}
          />
        ) : (
          <DetailScreen key={`${item.key}-${params.variant}`} itemKey={item.key} variant={params.variant} />
        )}
      </main>
      <PrototypeSwitcher
        screen={params.screen}
        variant={params.variant}
        variants={[...VARIANTS]}
        names={NAMES[params.screen]}
        onVariant={(v) => update({ variant: v })}
        onScreen={(s) => update({ screen: s, variant: 'A' })}
        fixture={params.screen === 'install' ? params.entry : params.item}
        fixtures={
          params.screen === 'install'
            ? INSTALL_ENTRIES.map((e) => ({ key: e.key, label: e.label }))
            : DETAIL_ITEMS.map((i) => ({ key: i.key, label: i.label }))
        }
        onFixture={(k) => update(params.screen === 'install' ? { entry: k } : { item: k })}
      />
    </div>
  );
}

function Rail({ screen }: { screen: Screen }) {
  const nav = [
    { label: 'Home', current: false },
    { label: 'Skills, MCP Servers, Plugins', current: screen === 'detail' },
    { label: 'Search and install', current: screen === 'install' },
    { label: 'Updates', current: false },
    { label: 'Activity', current: false },
  ];
  return (
    <nav className="rail" aria-label="iskillo">
      <p className="wordmark">iskillo</p>
      <ul className="rail-nav">
        {nav.map((n) => (
          <li key={n.label}>
            <a href="#main" aria-current={n.current ? 'page' : undefined} className={n.current ? 'is-current' : ''} onClick={(e) => e.preventDefault()}>
              {n.label}
            </a>
          </li>
        ))}
      </ul>
      <p className="rail-head">AI tools</p>
      <ul className="rail-list">
        {HARNESSES.map((h) => (
          <li key={h.id}>
            <HarnessName id={h.id} />
          </li>
        ))}
      </ul>
      <p className="rail-head">Projects</p>
      <ul className="rail-list">
        {TOP_PROJECTS.slice(0, 5).map((p) => (
          <li key={p.id} className="rail-project">
            {p.name}
          </li>
        ))}
      </ul>
      <p className="rail-foot">
        {COUNTS.skills} Skills, {COUNTS.skillsOnInClaude} on in Claude Code. {COUNTS.mcp} MCP Servers, {COUNTS.plugins} Plugins, {COUNTS.bundles} Bundles.
      </p>
    </nav>
  );
}

// ---------- Install ----------
function SafetyBackdrop({ entry, onInstall }: { entry: InstallEntry; onInstall: () => void }) {
  return (
    <section className="page safety" aria-labelledby="sc-title">
      <p className="kind">Safety Check</p>
      <h2 id="sc-title" className="page-title">
        Before you install {entry.name}
      </h2>
      <p className="meta-line">
        {entry.kind} from <code className="path">{entry.source}</code>
      </p>
      <dl className="facts facts-stack">
        <div>
          <dt>What’s inside</dt>
          <dd>{entry.contains}</dd>
        </div>
        <div>
          <dt>What it can do</dt>
          <dd>
            <FindingsSummary entry={entry} />
          </dd>
        </div>
        <div>
          <dt>Where it comes from</dt>
          <dd>{entry.signals}</dd>
        </div>
        <div>
          <dt>Works with</dt>
          <dd className="compat-row">
            {HARNESSES.map((h) => (
              <span key={h.id}>
                <HarnessName id={h.id} /> <CompatBadge compat={entry.compat[h.id]} short />
              </span>
            ))}
          </dd>
        </div>
      </dl>
      <p className="hint">The Safety Check screen itself is prototyped on prototype/ui. This is a stand-in so the install step has context.</p>
      <div className="actions actions-page">
        <button className="btn btn-primary" onClick={onInstall}>
          Choose where to install
        </button>
      </div>
    </section>
  );
}

function InstallScreen({ entry, variant, onOpenDetail }: { entry: InstallEntry; variant: string; onOpenDetail: () => void }) {
  const api = useInstall(entry);
  const [open, setOpen] = useState(true);
  const close = useCallback(() => setOpen(false), []);
  const props = { api, onClose: close, onOpenDetail };
  return (
    <>
      {!(open && variant === 'B') && <SafetyBackdrop entry={entry} onInstall={() => setOpen(true)} />}
      {open && variant === 'A' && <InstallA {...props} />}
      {open && variant === 'B' && <InstallB {...props} />}
      {open && variant === 'C' && <InstallC {...props} />}
      <Inspector title="Install choices" data={installState(api)} />
    </>
  );
}

const installState = (api: InstallApi) => ({
  choices: api.choices,
  done: api.done,
  blockers: api.plan.blockers,
  writes: api.plan.steps.filter((s) => s.file).map((s) => `${s.file}${s.sharing ? ` (${s.sharing})` : ''}: ${s.text}`),
});

// ---------- Item detail ----------
function DetailScreen({ itemKey, variant }: { itemKey: string; variant: string }) {
  const api = useItem(DETAIL_ITEMS.find((i) => i.key === itemKey)!);
  return (
    <>
      {variant === 'A' && <DetailA api={api} />}
      {variant === 'B' && <DetailB api={api} />}
      {variant === 'C' && <DetailC api={api} />}
      <Inspector title="Item state" data={detailState(api)} />
    </>
  );
}

const detailState = (api: ItemApi) => ({
  writesSoFar: api.history.flatMap((h) => h.change.map((c) => `${c.file}${c.sharing ? ` (${c.sharing})` : ''}: ${c.text}`)),
  placements: Object.fromEntries(Object.entries(api.snap.placements).map(([k, v]) => [k, v.kind])),
  states: api.snap.states,
  uninstalled: api.snap.uninstalled,
});
