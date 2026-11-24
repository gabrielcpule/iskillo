# iskillo

Desktop app (Tauri 2: Rust core + React/TypeScript UI) that lets people see, install, update and enable/disable skills, MCP servers and plugins across AI coding harnesses (Claude Code, Codex, OpenCode), per harness and per project.

- Design / decision record: `docs/superpowers/specs/2026-11-23-iskillo-design.md`
- Prior-art research: `docs/research/2026-11-23-prior-art.md`

## Agent skills

### Issue tracker

Issues and specs live in GitHub Issues (`gabrielcpule/iskillo`) via the `gh` CLI. See `docs/agents/issue-tracker.md`.

### Triage labels

Default five-role vocabulary (`needs-triage`, `needs-info`, `ready-for-agent`, `ready-for-human`, `wontfix`). See `docs/agents/triage-labels.md`.

### Domain docs

Single-context: `GLOSSARY.md` + `docs/adr/` at the repo root. See `docs/agents/domain.md`.
