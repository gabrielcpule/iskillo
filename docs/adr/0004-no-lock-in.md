# No lock-in: Harnesses must keep working if iskillo is uninstalled

Everything a Harness needs to run lives in that Harness's own config files and the shared Library lock file. iskillo's own data folder holds only extras: backups, Pin records, MCP tool-schema pins, Bundle definitions, settings and the activity log. Deleting iskillo and its data folder must leave every Harness behaving exactly as it did. This rules out tempting shortcuts, such as routing MCP Servers through an iskillo proxy or gateway (as MCPM and Docker MCP Toolkit do) or keeping the source of truth in an iskillo database (as SQLite-based managers do). Users try iskillo without committing to it forever, and other tools keep working alongside it.

## Consequences

- iskillo must reconstruct its view from native files on every launch and can't assume its records are current.
- Features that would need iskillo running at Harness runtime (proxies, wrappers, launch shims) are out of scope.
