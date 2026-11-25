// The one place UI text comes from. v0.1 ships English only; adding a
// language means adding a `Copy` object and choosing it here.
import { en, type Copy } from "./en";

export type { Copy };
export const copy: Copy = en;
