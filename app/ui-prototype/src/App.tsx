// PROTOTYPE. Default: the Final flow built from the chosen variants (?page=home|setup|detail|add|safety|activity).
// For reference, the original 3 variants per question stay reachable with ?screen=scope|safety|firstrun&variant=A|B|C (plus &repo=risky|clean on safety).
import { useEffect, useState, type ComponentType } from "react";
import { FinalBar, PrototypeSwitcher } from "./PrototypeSwitcher";
import { FINAL_PAGES, FinalApp } from "./final/FinalApp";
import type { NavParams, Page } from "./nav";
import { Toast } from "./ui";
import { ScopeA } from "./screens/scope/ScopeA";
import { ScopeB } from "./screens/scope/ScopeB";
import { ScopeC } from "./screens/scope/ScopeC";
import { SafetyA } from "./screens/safety/SafetyA";
import { SafetyB } from "./screens/safety/SafetyB";
import { SafetyC } from "./screens/safety/SafetyC";
import { FirstRunA } from "./screens/firstrun/FirstRunA";
import { FirstRunB } from "./screens/firstrun/FirstRunB";
import { FirstRunC } from "./screens/firstrun/FirstRunC";
import { SAFETY } from "./fixtures";

const SCREENS = {
  scope: {
    name: "1. Scope view at scale",
    variants: [
      { key: "A", name: "Switchboard list", C: ScopeA },
      { key: "B", name: "Coverage matrix", C: ScopeB },
      { key: "C", name: "One question at a time", C: ScopeC },
    ],
  },
  safety: {
    name: "2. Safety Check",
    variants: [
      { key: "A", name: "Verdict-first report", C: SafetyA },
      { key: "B", name: "Evidence explorer", C: SafetyB },
      { key: "C", name: "Guided steps", C: SafetyC },
    ],
  },
  firstrun: {
    name: "3. First launch: Check my setup",
    variants: [
      { key: "A", name: "Full-page report", C: FirstRunA },
      { key: "B", name: "Modal walkthrough", C: FirstRunB },
      { key: "C", name: "Home section", C: FirstRunC },
    ],
  },
} as const;
type ScreenKey = keyof typeof SCREENS;

function readParams() {
  const p = new URLSearchParams(window.location.search);
  const screen = (p.get("screen") ?? "scope") as ScreenKey;
  return {
    screen: SCREENS[screen] ? screen : "scope",
    variant: p.get("variant") ?? "A",
    repo: (p.get("repo") === "clean" ? "clean" : "risky") as "risky" | "clean",
  };
}

const PAGES: Page[] = ["home", "setup", "detail", "add", "safety", "activity", "updates", "settings"];
function readFinal(): { page: Page; params: NavParams } {
  const p = new URLSearchParams(window.location.search);
  const page = (p.get("page") ?? "home") as Page;
  const repo = p.get("repo");
  return {
    page: PAGES.includes(page) ? page : "home",
    params: {
      item: p.get("item") ?? undefined,
      repo: repo === "clean" || repo === "risky" ? repo : undefined,
      highlight: p.get("highlight") ?? undefined,
    },
  };
}

// No ?screen= means the Final flow. ?screen=scope|safety|firstrun&variant=A|B|C keeps the old variants for reference.
export function App() {
  const [legacy, setLegacy] = useState(() => new URLSearchParams(window.location.search).has("screen"));
  return legacy ? <VariantsApp onFinal={() => { window.history.pushState(null, "", "?page=home"); setLegacy(false); }} /> : <FinalRoot onVariants={(screen) => { window.history.pushState(null, "", `?screen=${screen}&variant=A`); setLegacy(true); }} />;
}

function FinalRoot({ onVariants }: { onVariants: (screen: string) => void }) {
  const [state, setState] = useState(readFinal);
  const [firstRunSeen, setFirstRunSeen] = useState(false);
  const [homeKey, setHomeKey] = useState(0);
  useEffect(() => {
    const onPop = () => setState(readFinal());
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, []);
  const go = (page: Page, params: NavParams = {}) => {
    const q = new URLSearchParams({ page });
    for (const [k, v] of Object.entries(params)) if (v) q.set(k, v);
    window.history.pushState(null, "", `?${q.toString()}`);
    setState({ page, params });
    window.scrollTo(0, 0);
  };
  const legacyFor: Partial<Record<Page, string>> = { home: "firstrun", setup: "scope", safety: "safety" };
  const idx = Math.max(0, FINAL_PAGES.findIndex((p) => p.key === state.page));
  return (
    <>
      <a className="skip" href="#main">Skip to content</a>
      <FinalApp key={homeKey} page={state.page} params={state.params} go={go} firstRunSeen={firstRunSeen} setFirstRunSeen={setFirstRunSeen} />
      <Toast />
      <FinalBar
        pages={FINAL_PAGES.map((p) => ({ key: p.key, name: p.name }))}
        current={FINAL_PAGES[idx].key}
        onPage={(k) => { const fp = FINAL_PAGES.find((p) => p.key === k)!; go(fp.key, fp.params); }}
        repo={state.page === "safety" ? state.params.repo ?? "risky" : undefined}
        onRepo={(r) => go("safety", { repo: r })}
        onReplay={state.page === "home" && firstRunSeen ? () => { setFirstRunSeen(false); setHomeKey((k) => k + 1); } : undefined}
        variantsScreen={legacyFor[state.page]}
        onVariants={onVariants}
      />
    </>
  );
}

function VariantsApp({ onFinal }: { onFinal: () => void }) {
  const [params, setParams] = useState(readParams);
  useEffect(() => {
    const onPop = () => setParams(readParams());
    window.addEventListener("popstate", onPop);
    return () => window.removeEventListener("popstate", onPop);
  }, []);

  const update = (next: Record<string, string>) => {
    const p = new URLSearchParams(window.location.search);
    for (const [k, v] of Object.entries(next)) p.set(k, v);
    if ((next.screen ?? params.screen) !== "safety") p.delete("repo");
    window.history.replaceState(null, "", `?${p.toString()}`);
    setParams(readParams());
    window.scrollTo(0, 0);
  };

  const screen = SCREENS[params.screen];
  const v = screen.variants.find((x) => x.key === params.variant) ?? screen.variants[0];
  const Comp = v.C as ComponentType<{ fixture: typeof SAFETY.risky }>;

  return (
    <>
      <a className="skip" href="#main">Skip to content</a>
      <Comp key={`${params.screen}-${v.key}-${params.repo}`} fixture={SAFETY[params.repo]} />
      <Toast />
      <PrototypeSwitcher
        screens={Object.entries(SCREENS).map(([key, s]) => ({ key, name: s.name }))}
        screen={params.screen}
        variants={screen.variants.map(({ key, name }) => ({ key, name }))}
        variant={v.key}
        extra={
          params.screen === "safety"
            ? { label: "Example", param: "repo", value: params.repo, options: [{ key: "risky", name: "Risky plugin" }, { key: "clean", name: "Clean skill" }] }
            : undefined
        }
        onChange={update}
        onFinal={onFinal}
      />
    </>
  );
}
