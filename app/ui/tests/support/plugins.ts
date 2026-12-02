// Plugin lists shaped like the core's for the machine fixture (see
// plugins_reach_the_ui_in_the_shape_bridge_core_ts_expects in
// app/src-tauri/src/plugins.rs), for the faked list_plugins command.
import { ACME } from "./projects";
import { shown } from "./inventory";

type Opts = {
  version?: string | null;
  description?: string | null;
  contents?: Partial<{ skills: number; mcpServers: number; commands: number; agents: number; hooks: number }>;
  hookEvents?: string[];
  runsCode?: boolean;
  noSwitch?: string | null;
  stateUnknown?: boolean;
  installed?: unknown;
  folder?: string | null;
  project?: unknown;
};

export function plugin(harness: "claude" | "codex" | "opencode", key: string, state: "on" | "off", opts: Opts = {}) {
  const [name, marketplace] = key.includes("@") ? [key.slice(0, key.lastIndexOf("@")), key.slice(key.lastIndexOf("@") + 1)] : [key, opts.folder ? "files" : "npm"];
  const contents = { skills: 0, mcpServers: 0, commands: 0, agents: 0, hooks: 0, ...opts.contents };
  return {
    id: `${harness}:${key}`,
    key,
    name,
    marketplace,
    harness,
    description: opts.description ?? null,
    version: opts.version ?? null,
    folder: opts.folder === null ? null : shown(opts.folder ?? `.claude/plugins/cache/${marketplace}/${name}/${opts.version ?? "local"}`),
    contents,
    hookEvents: opts.hookEvents ?? [],
    runsCode: opts.runsCode ?? contents.hooks > 0,
    state,
    stateUnknown: opts.stateUnknown ?? false,
    installed: opts.installed ?? { kind: "user" },
    noSwitch: opts.noSwitch ?? null,
    ...(opts.project ? { project: opts.project } : {}),
  };
}

const HARNESSES = ["claude", "codex", "opencode"];

function counts(harness: string, plugins: { state: string; noSwitch: string | null }[]) {
  return HARNESSES.map((h) => ({
    harness: h,
    on: h === harness ? plugins.filter((p) => p.noSwitch === null && p.state === "on").length : 0,
    of: h === harness ? plugins.filter((p) => p.noSwitch === null).length : 0,
    managedElsewhere: h === harness ? plugins.filter((p) => p.noSwitch !== null).length : 0,
  }));
}

function group(harness: string, marketplace: string, repository: string | null, plugins: ReturnType<typeof plugin>[]) {
  return { id: `${harness}:${marketplace}`, harness, marketplace, repository, plugins, counts: counts(harness, plugins) };
}

function plugins(scope: unknown, project?: (on: "on" | "off", setHere: string | null, sw?: unknown) => unknown) {
  const p = (on: "on" | "off", setHere: string | null = null, sw?: unknown) => (project ? { project: project(on, setHere, sw) } : {});
  return {
    scope,
    harnesses: HARNESSES,
    groups: [
      group("claude", "acme-tools", "acme-labs/acme-tools", [
        plugin("claude", "commit-helper@acme-tools", "on", {
          version: "1.2.0",
          description: "Write commit messages.",
          contents: { skills: 1, commands: 2, agents: 1, hooks: 1 },
          hookEvents: ["PreToolUse"],
          ...p("on"),
        }),
        plugin("claude", "eng-kit@acme-tools", "on", { version: "2.0.0", description: "Engineering habits.", contents: { skills: 2 }, ...p("on") }),
        plugin("claude", "pdf-kit@acme-tools", "off", { version: "0.3.1", description: "Read and fill PDF forms.", contents: { mcpServers: 1 }, ...p("off") }),
      ]),
      group("codex", "acme-tools", "https://github.com/acme-labs/acme-tools.git", [
        plugin("codex", "lint-pack@acme-tools", "on", {
          version: "1.4.0",
          description: "Lint fixes for Codex.",
          contents: { skills: 1, mcpServers: 1, hooks: 1 },
          hookEvents: ["SessionStart"],
          folder: ".codex/plugins/cache/acme-tools/lint-pack/1.4.0",
          ...p("on", null, { kind: "saves", sharing: "sharedViaGit", choices: ["sharedViaGit"] }),
        }),
      ]),
      group("codex", "openai-curated-remote", null, [
        plugin("codex", "visualize@openai-curated-remote", "on", {
          version: "1.0.89",
          description: "Draw charts.",
          contents: { skills: 1 },
          noSwitch: "codexRemotePlugin",
          folder: ".codex/plugins/cache/openai-curated-remote/visualize/1.0.89",
          ...p("on", null, { kind: "notPossible", reason: "codexRemotePlugin" }),
        }),
      ]),
      group("opencode", "files", null, [
        plugin("opencode", "acme.notify", "on", { runsCode: true, folder: ".config/opencode/plugins/notify.ts", ...p("on", null, { kind: "saves", sharing: "sharedViaGit", choices: ["sharedViaGit"] }) }),
      ]),
      group("opencode", "npm", null, [
        plugin("opencode", "opencode-wakatime", "on", { version: "1.2.0", runsCode: true, folder: null, noSwitch: "openCodeIdUnknown", ...p("on", null, { kind: "notPossible", reason: "openCodeIdUnknown" }) }),
      ]),
    ],
    problems: [],
  };
}

/** Everywhere, as the core lists the machine fixture's plugins. */
export const PLUGINS = plugins("global");

/** In acme-web: each plugin follows Everywhere unless the project sets it. */
export const ACME_PLUGINS = plugins({ project: ACME }, (everywhere, setHere, sw) => ({
  everywhere,
  setHere,
  switch: sw ?? { kind: "saves", sharing: "justMe", choices: ["justMe", "sharedViaGit"] },
}));
