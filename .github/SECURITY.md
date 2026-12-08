# Security policy

iskillo reads and edits the settings files of AI coding tools, and those files
often hold API keys and tokens. Please report security problems privately.

## Supported versions

iskillo hasn't had a release yet. Until v1, only the latest release (and
`main`) gets security fixes.

## How to report

Use GitHub's private vulnerability reporting:
[Report a vulnerability](https://github.com/gabrielcpule/iskillo/security/advisories/new).

- Don't open a public issue, discussion or pull request about it.
- Don't paste real settings files or keys. Describe the shape of the file, or
  use made-up values.
- Say what you expected, what happened, the OS, the iskillo version (or
  commit) and which AI tools were involved.

## In scope

- **Secrets leaving the core.** Settings-file contents reaching the UI, logs,
  error messages, Activity or the network.
- **Writes outside a Plan.** Any file written that the shown Plan didn't name,
  a write through a link or junction that leads out of a Project, or a change
  that skips Activity.
- **Undo putting back the wrong bytes**, or putting back a file it shouldn't.
- **Installing running code.** Installing a Skill must never run anything from
  it.
- **The updater** accepting an update that isn't signed with iskillo's key, or
  installing one without asking.
- **The Safety Check** running or installing something it should only read, or
  a crafted repository making iskillo read or write outside its own copy.
- **The network.** A request to a host outside the allowed list, or a request
  that sends more than the documented data (see the README).
- **The app's IPC**: Tauri commands reachable from content that isn't
  iskillo's own UI.

## Not a vulnerability

- The Safety Check missing a risky pattern. It's advisory, so please open a
  normal issue, unless the miss makes iskillo run or install something.
- Attacks that already need code running as your user, or write access to your
  home folder.
- What an AI tool does with a Skill or MCP server after you turn it on.

## What to expect

iskillo has one maintainer, so this is best effort: an acknowledgement within
7 days, then updates as the fix goes. Fixes are announced as GitHub Security
Advisories, crediting you if you want.
