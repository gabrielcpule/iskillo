# iskillo

iskillo lets people see, add, update and turn on or off the things that extend their AI coding tools, per tool and per project, without editing config files by hand.

## Where things apply

**Harness**:
An AI coding tool that iskillo manages (Claude Code, Codex, OpenCode). Shown to users as "AI tool".
_Avoid_: agent, client, IDE, tool (in code and docs)

**Project**:
A folder the user works in with one or more Harnesses.
_Avoid_: workspace, repo, directory

**Scope**:
Where a setting applies for a Harness: **Global** (everywhere for that Harness) or a **Project**.
_Avoid_: level, context, target

**Just me**:
A Project-scoped setting stored only for the current user, never shared with teammates.
_Avoid_: local, private, personal

**Shared via git**:
A Project-scoped setting stored in the Project's own files, so teammates receive it.
_Avoid_: team setting, committed, public

## What gets managed

**Item**:
A single manageable extension: a Skill, an MCP Server or a Plugin.
_Avoid_: extension, add-on, package, asset

**Skill**:
A folder of instructions (and optional scripts) that a Harness can load on demand.
_Avoid_: prompt, command, rule

**MCP Server**:
A program or remote endpoint that gives a Harness extra tools through the Model Context Protocol.
_Avoid_: MCP, server, connector, integration

**Plugin**:
A Harness-specific package that can bundle Skills, MCP Servers, commands and hooks in that Harness's own format.
_Avoid_: extension, add-on

**Bundle**:
A group of Items and outside parts (programs, hooks, instruction-file lines) that together make up one tool the user installed, such as headroom or RTK.
_Avoid_: suite, pack, composite tool

**Managed elsewhere**:
An Item iskillo shows but doesn't own, such as an account connector, an organization policy or another installer's Item.
_Avoid_: external, foreign, read-only item

## Where things come from

**Source**:
The origin of an Item: a catalog (skills.sh, the MCP Registry, a marketplace), a pasted repository link, or another installer.
_Avoid_: origin, provider, registry (as a general term)

**Library**:
The single shared collection of installed Skills that several Harnesses and installers draw from.
_Avoid_: store, repository, cache, vault

**Placement**:
How a Skill in the Library reaches a given Harness: **Native** (the Harness reads the Library directly), **Linked** (pointed to from the Harness's own folder), **Pinned** (a frozen copy) or **Managed elsewhere**.
_Avoid_: install location, mount, binding

**Pin**:
To freeze a Harness's copy of a Skill so Library updates no longer reach it there.
_Avoid_: lock, freeze, fork

## Actions

**Install**:
To add an Item from a Source, choosing which Harnesses and which Scope get it.
_Avoid_: add, download, import

**Turn on / Turn off**:
To make an installed Item active or inactive for one Harness in one Scope, without removing anything.
_Avoid_: enable, disable, activate, toggle (in user-facing text), remove

**Uninstall**:
To remove an Item from the Library and from every Harness that uses it.
_Avoid_: delete, remove (when Turn off is meant)

**Update**:
A newer version of an installed Item, presented with what changed before it's applied.
_Avoid_: upgrade, sync, refresh

## Safety

**Safety Check**:
The review an Item goes through before Install or Update: what's inside it, what it can do, and any warning signs.
_Avoid_: scan, audit, vetting

**Finding**:
A single warning sign raised by a Safety Check, with a severity.
_Avoid_: issue, alert, flag, vulnerability

**Safety Report**:
The full result of one Safety Check: inventory, Findings, Source signals and any AI explanation.
_Avoid_: scan result, audit report

**Explain this**:
An optional plain-language explanation of an Item written by the user's own Harness, which can add concerns but never remove Findings.
_Avoid_: AI scan, AI review, AI verdict

**Check my setup**:
A Safety Check run over Items that are already installed.
_Avoid_: health check, audit, full scan

**Compatibility**:
Whether an Item works in a given Harness: **Works**, **Partial** (with reasons) or **Unsupported**.
_Avoid_: support level, compat status
