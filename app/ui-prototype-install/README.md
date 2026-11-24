# PROTOTYPE, throwaway: Install targeting + Item detail

> Three variants each of screen (4) **Install targeting** and screen (5) **Item detail**, switchable via `?screen=install|detail&variant=A|B|C`, with fixtures shaped like the author's machine (151 Skills, 4 MCP Servers, 22 Plugins, Projects with worktrees, 1 missing folder).
> The sibling prototype on `prototype/ui` (`app/ui-prototype/`) covers Scope view, Safety Check and first-launch Check my setup. Don't merge either into `main`: fold the winning decisions into the spec instead.

## Run

```sh
npm --prefix app/ui-prototype-install install
npm --prefix app/ui-prototype-install run dev   # http://localhost:5181
```

The yellow bar at the bottom switches screen, variant (← → or arrow keys) and fixture. "Prototype state" (bottom right) shows the full in-memory state and every file a change would write. Nothing is persisted.

## Fixtures

- Install (`&entry=`): `clean` (Skill: Works, Works, Partly works), `risky` (Claude Code Plugin with 2 high Findings, so Codex and OpenCode are unsupported), `mcp` (MCP Server that needs `LINEAR_API_KEY`; OpenCode is unsupported because of OAuth).
- Item detail (`&item=`): `firecrawl` (Linked in Claude Code, on in 2 Projects as Just me), `frontend` (Pinned in Codex, update available, Partly works in OpenCode), `accelerate` (installed by Orchestra: you can turn it on or off, but not uninstall it here), `gmail` (account connector, Managed elsewhere, read-only).

## Variants and trade-offs

### (4) Install targeting

| | Shape | Good at | Weak at |
|---|---|---|---|
| **A, Single sheet** | One dialog: AI tool checkboxes, Where, Turn on now, then a live "What will happen" list and a collapsible list of files | Fastest for the common case (Global, all AI tools, 1 click). The consequences sit right under the controls. | Gets long at Project scope with 3 sharing choices. The risk gate scrolls below the fold. |
| **B, Stepped page** | Full page: Where → Which AI tools → Review table (AI tool / what changes / file / Just me or Shared) | The clearest disclosure. The Review table is the best "what will iskillo touch" view of the three. | 3 steps for a 1-click case. It leaves the Safety Check context behind. |
| **C, Target grid** | AI tool × Scope grid. Pick a row, then the cells. "Turned off for you" and "Off elsewhere" cells are hatched. | It makes the hidden consequence of the Library model visible (Native AI tools get turned off, global off + project on). It's the same mental model as Item detail A. | Dense with 8 Project rows in a dialog. The "one row only" rule is learned by clicking. |

### (5) Item detail

| | Shape | Good at | Weak at |
|---|---|---|---|
| **A, Matrix first** | AI tool × (Everywhere + every Project/worktree) table of switches, with Placement, Compatibility and Pin in the column headers | Answers "where is this on" at a glance. Inherited cells look different (tinted) from exceptions (Just me / Shared tags). Arrow-key grid. | Grows with Project count. Most cells are "Follows …" noise. |
| **B, Card per AI tool** | One card per AI tool: main switch, "Works here?", "How it gets here", Pin, Project exceptions list | Reads like phone permissions. It explains Placement and Pin unavailability in place. It only lists exceptions, so it scales. | Comparing AI tools means reading across 3 cards. |
| **C, Summary + drawer** | One sentence per AI tool ("Off, except in iskillo and career-ops." + Just me tag). "Change" opens a side drawer with every Project. | The most non-expert friendly. The summary is the answer, and the controls are one step away. | Hides Placement/Pin under "How it's set up". 2 clicks to change anything. |

## Open issues the prototype surfaced (for the spec)

1. **Project-scope install touches global config.** Installing a Library Skill "just for iskillo" has to turn it off globally in every AI tool, then turn it on in the Project. Users will read "Turn it off everywhere except iskillo" as surprising. The spec should state this and the UI should explain it.
2. **OpenCode has no Just me, so Install blocks.** At Project scope, OpenCode's segmented control has no valid default. The prototype blocks Install until the user picks Shared via git or unticks OpenCode. Decide if that's the rule.
3. **Worktree inheritance is assumed, not verified.** The prototype has worktrees follow their repo. But `.claude/settings.local.json` is gitignored, so a fresh worktree has no copy, and in Claude Code it probably does not inherit. Verify per AI tool before the spec promises "grouped under main repo" behaviour (Q9).
4. **Uninstall for another installer's Items** isn't in the design doc. The prototype disables it with "uninstall it with Orchestra", while Turn on/off stays available (matching "Other installers' stores… togglable per harness").
