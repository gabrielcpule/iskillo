# Installing never runs code

Install only copies files and writes settings. Nothing an Item contains (install scripts, hooks, package lifecycle scripts, MCP Server commands) runs as part of Install. Code can only run once the Item is turned on and an AI tool uses it. Without this guarantee, "Install, keep it off", the safe default after a Safety Check with high-risk Findings (ADR 0005, Q13), would protect nothing: a turned-off Plugin whose `install.sh` already ran has already done its damage. The design review of the prototype flagged this gap as the single biggest trust risk, and the user chose to make it a hard promise rather than switch risky installs to "Don't install" by default.

## Consequences

- Every install path must be audited for implicit execution: npm/pnpm installs use `--ignore-scripts`, and nothing in a fetched repo is executed. Where iskillo installs through a Harness's own installer (e.g. `claude plugin install`), it must confirm that installer runs nothing, or install the files itself.
- Dependencies an Item needs at runtime (e.g. `npm install` for an MCP Server) are installed without lifecycle scripts. If an Item can't work without its scripts, the Safety Check says so, and running them becomes an explicit, separately confirmed step at Turn on.
- The UI states the promise in the Safety Check verdict and in the Install dialog ("Installing won't run install.sh. It can only run once you turn the Plugin on.").
- This needs automated tests: installing a fixture whose scripts would leave a marker file must leave no marker.
