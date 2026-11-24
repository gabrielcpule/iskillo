# Install exactly what the Safety Check checked, and pin MCP Servers to that version

What gets installed must be the content the Safety Check reviewed. When iskillo installs an Item itself, it installs from the local copy it fetched and scanned, pinned to that commit SHA. When it installs through a Harness's own installer (for example `claude plugin`), it hashes the installed result afterwards. If the result differs from what was scanned, iskillo turns the Item off, re-runs the Safety Check and shows the difference. MCP Servers that iskillo installs are written with the exact scanned version (`npx some-server@1.4.2`), never `@latest`. Without this, the Safety Check (iskillo's main selling point) would be review theater: a floating version can change after the check without the user ever seeing it.

## Consequences

- MCP Servers installed by iskillo don't auto-update. Every new version goes through Update and its "what changed" view. MCP Servers installed by other means are left as they are.
- Some native installers can't install a specific SHA, so the post-install hash check is required on those paths, not optional.
