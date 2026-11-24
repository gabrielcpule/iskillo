// PROTOTYPE navigation for the Final flow. Variant screens render without it (links stay inert).
import { createContext, useContext } from "react";

export type Page = "home" | "setup" | "detail" | "add" | "safety" | "activity" | "updates" | "settings";
export type NavParams = { item?: string; repo?: "risky" | "clean"; highlight?: string };
export type Nav = { page: Page; params: NavParams; go: (page: Page, params?: NavParams) => void };

export const NavCtx = createContext<Nav | null>(null);
export const useNav = () => useContext(NavCtx);
