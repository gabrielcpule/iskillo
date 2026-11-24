# Tauri 2 with a Rust core library, not Electron or a local web app

iskillo is a Tauri 2 desktop app. All domain logic lives in a Rust library crate (`iskillo-core`), with two thin front ends: the Tauri shell (React + TypeScript UI) and a developer CLI (`iskillo-cli`). The core job is rewriting other tools' config files without breaking them. Rust has the strongest format-preserving editors (`toml_edit` for Codex's TOML, CST-based JSONC editing for OpenCode), mature crates for Windows junctions, keychain access and file watching, and a small installer (~10–15 MB) for non-expert users. Comparable apps (cc-switch, Skills Manager) already proved Tauri on all three desktop OSes.

## Considered Options

- **Electron, TypeScript everywhere**: could import the `npx skills` and add-mcp code directly, but the app is ~100–150 MB and tools that preserve TOML formatting are weaker.
- **Local web app via `npx iskillo`**: fastest to build, but it requires Node and a terminal, the very barrier iskillo exists to remove.

## Consequences

- Logic from `npx skills` and add-mcp has to be ported (their data model and paths), not imported.
- Linux uses WebKitGTK, so UI work must be tested there as well as on macOS and Windows.
