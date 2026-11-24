// FINAL flow: the chosen variants wired into one clickable app.
// Home (first-launch modal + AI tool table) -> My setup (Scope A) -> Item detail (matrix)
// Search and add -> Safety Check A (+ B's files) -> Install dialog -> My setup with the new Item.
import { useCallback, useState } from "react";
import { SAFETY } from "../fixtures";
import { NavCtx, type Nav, type NavParams, type Page } from "../nav";
import { ScopeA } from "../screens/scope/ScopeA";
import { SafetyA } from "../screens/safety/SafetyA";
import { FirstRunB } from "../screens/firstrun/FirstRunB";
import { useFixes } from "../screens/firstrun/common";
import { ItemDetail } from "./ItemDetail";
import { InstallDialog } from "./InstallDialog";
import { ActivityPage, Placeholder, SearchAdd } from "./Pages";

export const FINAL_PAGES: { key: Page; name: string; params?: NavParams }[] = [
  { key: "home", name: "Home + Check my setup" },
  { key: "setup", name: "My setup (Scope view)" },
  { key: "detail", name: "Item detail", params: { item: "skill:firecrawl-scrape" } },
  { key: "add", name: "Search and add" },
  { key: "safety", name: "Safety Check", params: { repo: "risky" } },
  { key: "activity", name: "Activity" },
];

export function FinalApp({ page, params, go, firstRunSeen, setFirstRunSeen }: { page: Page; params: NavParams; go: Nav["go"]; firstRunSeen: boolean; setFirstRunSeen: (v: boolean) => void }) {
  const fixes = useFixes();
  const [install, setInstall] = useState<null | { repo: "risky" | "clean"; on: boolean; ack: boolean }>(null);
  const nav: Nav = { page, params, go };
  const repo = params.repo ?? "risky";
  const closeInstall = useCallback(() => setInstall(null), []);

  return (
    <NavCtx.Provider value={nav}>
      {page === "home" && <FirstRunB key="home" fixes={fixes} startClosed={firstRunSeen} onClosed={() => setFirstRunSeen(true)} />}
      {page === "setup" && <ScopeA key={`setup-${params.highlight ?? ""}`} onOpenItem={(id) => go("detail", { item: id })} highlightId={params.highlight} />}
      {page === "detail" && <ItemDetail key={params.item} itemId={params.item} />}
      {page === "add" && <SearchAdd />}
      {page === "safety" && <SafetyA key={repo} fixture={SAFETY[repo]} onInstall={(on, ack) => setInstall({ repo, on, ack })} />}
      {page === "activity" && <ActivityPage />}
      {page === "updates" && <Placeholder active="updates" title="Updates" />}
      {page === "settings" && <Placeholder active="settings" title="Settings" />}
      {install && <InstallDialog key={`${install.repo}-${install.on}`} fx={SAFETY[install.repo]} wantOn={install.on} riskAck={install.ack} onClose={closeInstall} />}
    </NavCtx.Provider>
  );
}
