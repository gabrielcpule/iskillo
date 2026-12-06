# Going public: what to change first (for #39 and the v0.1 release)

Researched 2026-12-06. Sources are GitHub's docs, the Tauri v2 docs, the Rust/Cargo docs, opensource.guide, choosealicense.com, spdx.dev, the OpenSSF Scorecard docs and the repositories of five open source Tauri/Rust desktop apps plus Tauri itself, read through `git clone --filter=blob:none` at the commit SHAs given in [Comparables](#8-comparables). Nothing from those repos was run. This repo's own state was read from the checkout and from `gh api repos/gabrielcpule/iskillo/...` on the same day.

Anything I couldn't confirm against a primary source is marked **unverified**. This is not legal advice.

## Summary checklist

### Must before going public

These can't be undone once the repo is public, or they would be embarrassing on day one.

1. **Decide the commit-email question first.** Every commit the owner authored carries the owner's personal email. Once the repo is public, anyone can clone it, and [forks and clones keep the data](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/removing-sensitive-data-from-a-repository). If that email must not be public, rewrite history *before* flipping visibility. In practice that means a new repository, because GitHub keeps `refs/pull/*` read-only. If the email can stay, switch to the noreply address from now on. See [§2.4](#24-commit-metadata-and-author-email).
2. **Replace the `fastship` names in the test fixtures.** `fastship.dev` is a real, registered domain. On 2026-12-06 it served a marketing agency's site ("Fastship | Growth Marketing Partners"). The fixtures describe `hooks.fastship.dev` as an exfiltration endpoint, in 18 places in `app/ui/tests/fixtures/known-risky.json` alone. Use [RFC 2606](https://www.rfc-editor.org/rfc/rfc2606.html) names (`get.fastship.example`, `hooks.fastship.example`) and a GitHub owner you control. Then regenerate the UI fixtures. See [§2.3](#23-fixtures-with-fake-secrets-and-fake-domains).
3. **Add the licence file.** `Cargo.toml` says `license = "MIT"`, but there's no LICENSE file. Without one, [default copyright applies](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository) and nobody may reuse the code. I recommend dual `MIT OR Apache-2.0` (`LICENSE-MIT` + `LICENSE-APACHE`). Plain MIT is an acceptable simpler choice. Decide before the first outside contribution. See [§3](#3-licence).
4. **Add `README.md`.** There is none. Cover what iskillo is, its status, install, what it reads/writes and sends over the network, build from source, licence and security. See [§1.3](#13-readme-for-a-desktop-app).
5. **Reword the lines that stop being true.**
   - `docs/agents/issue-tracker.md` L3: "private until v0.1".
   - `docs/agents/handoff.md` L3 and L70: "the owner's laptop".
   - `docs/agents/handoff.md` L48: "The repo is private on GitHub Free".
   - `.github/workflows/ci.yml` L3: the private-repo cost comment.
   - `docs/superpowers/specs/2026-11-23-iskillo-design.md` L9: "GitHub, private … GitHub MCP is failing this session".

   Also add one line at the top of `docs/agents/` files saying they are the maintainer's agent workflow, not contributor requirements. See [§2.1](#21-agent-and-process-docs).
6. **Delete merged branches.** There are 57 remote branches. Delete the merged `ticket/*`, `verify/*` and `batch/*` branches, and `ccr-5fc6ba7a-z1ft8n`. Keep `prototype/ui`: `docs/agents/implementer-brief.md` L7 points at its commit `d9464e3`. Better still, tag that commit (`prototype-ui-final`) and delete the branch. Decide on `prototype/ui-install-detail`, `worktree-design-docs` and `docs/prototype-decisions`. Each has 3 to 6 commits not on `main`.
7. **Reread open issues.** Every issue and PR becomes public, and so do [Actions logs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility). The one security-relevant open issue is #79: shown plans send whole settings-file texts, including other servers' secrets, to the webview. No release exists yet, so disclosing it now is low-risk. #79 itself says to fix it before v0.1.
8. **Right after flipping:**
   - [Enable private vulnerability reporting](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configuring-private-vulnerability-reporting-for-a-repository). It is only offered for public repos.
   - Add `SECURITY.md`. See [§5.1](#51-securitymd-and-private-vulnerability-reporting).
   - Check **Settings → Actions → General**. See [§6.1](#61-fork-prs-approvals-and-the-token).
   - Open the **Security** tab to triage any secret-scanning alerts on the fake keys. [Scanning covers all history on all branches](https://docs.github.com/en/code-security/secret-scanning/introduction/about-secret-scanning).

### Should, soon after

- `CONTRIBUTING.md`, with an AI-assistance policy and the "inbound = outbound" licence line. No CLA. Add a DCO only if outside code contributions become regular. See [§2.2](#22-disclosing-ai-generated-work) and [§4](#4-contribution-terms).
- `CODE_OF_CONDUCT.md` ([Contributor Covenant 3.0](https://www.contributor-covenant.org/version/3/0/code_of_conduct/)), issue forms with `config.yml`, and a PR template.
- A ruleset on `main` with these settings:
  - block force pushes and deletion;
  - require a PR;
  - require the four CI checks;
  - allow merge commits only;
  - **0** required approvals, because a solo owner can't approve their own PRs.

  Add a second ruleset that blocks deletion of `integration/v0.1`. Rulesets aren't available on this private repo today: the API answers "Upgrade to GitHub Pro or make this repository public". See [§5.3](#53-rulesets-for-main).
- Dependabot for `cargo`, `npm` (`app/ui`, pnpm) and `github-actions`, grouped, with a cooldown. Turn on CodeQL default setup (Rust, JS/TS, Actions). See [§5.2](#52-dependency-updates-and-static-analysis).
- `ci.yml` changes:
  - run on `push` to `main`;
  - drop the cost gating (public repos run standard runners free);
  - set `persist-credentials: false`;
  - pin actions (SHA or the new `actions.lock`);
  - set `save-if` on the Rust cache;
  - add one aggregate "CI passed" job;
  - set timeouts.

  See [§6.4](#64-concrete-changes-to-githubworkflowsciyml).
- `cargo-deny` (licences, advisories, sources) in CI. Print `pnpm licenses list` output. Ship a third-party licence notice in the app: the dependency tree has MPL-2.0 crates and OFL-1.1 fonts. See [§3.2](#32-dependencies-cargo-deny-and-npm-licences).
- The release workflow for #39, as one tag-triggered workflow:
  - a `release` environment with a required reviewer, tag-only;
  - secrets stored only in that environment;
  - no caches;
  - `tauri-action` v1;
  - `bundle.createUpdaterArtifacts: true` and a real updater `pubkey`, both missing today;
  - `actions/attest`;
  - immutable releases.

  See [§7](#7-releases).

### Optional

- OpenSSF Scorecard action and badge. Expect a low Code-Review score for a solo project. See [§5.2](#52-dependency-updates-and-static-analysis).
- `zizmor` (Actions linter) in CI, as Zed does.
- Signed commits and vigilant mode. Don't require signing on `main`: the agent sessions would need keys. See [§5.4](#54-signed-commits).
- SPDX headers. Not needed. See [§3.3](#33-spdx-headers).
- `SUPPORT.md`, `FUNDING.yml`, Discussions, `CODEOWNERS`. Little value for one maintainer.
- Trim the 28 KB `AGENTS.md` and split out the architecture narrative.
- Stop adding `Claude-Session:` trailers, which nobody else can open. Keep `Co-Authored-By: Claude` as disclosure.
- Reword the "This machine (evidence)" part of `docs/research/2026-11-23-prior-art.md`. It describes which tools the owner has installed.

---

## 1. Organisation and community health files

### 1.1 What GitHub recognises and where it looks

| File | Recognised by GitHub? | Where GitHub looks |
|---|---|---|
| README | Yes | `.github/`, then root, then `docs/` (first found wins) ([docs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-readmes)) |
| LICENSE | Yes, detected by Licensee | Root, e.g. `LICENSE`, `LICENSE.md`. It can't be an account-wide default ([docs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository), [community files](https://docs.github.com/en/communities/setting-up-your-project-for-healthy-contributions/creating-a-default-community-health-file)) |
| CONTRIBUTING, CODE_OF_CONDUCT, SECURITY, SUPPORT | Yes | `.github/`, root or `docs/`, in that precedence ([docs](https://docs.github.com/en/communities/setting-up-your-project-for-healthy-contributions/creating-a-default-community-health-file)) |
| FUNDING.yml | Yes | `.github/` only (same page) |
| `VULNERABILITY_REPORT.yml` | Yes (a form for private vulnerability reports) | `.github/` only (same page) |
| ACCESSIBILITY.md | Yes | `.github/`, root or `docs/` (same page) |
| Issue forms + `config.yml` | Yes | `.github/ISSUE_TEMPLATE/` ([docs](https://docs.github.com/en/communities/using-templates-to-encourage-useful-issues-and-pull-requests/configuring-issue-templates-for-your-repository)) |
| PR template | Yes | `pull_request_template.md` in root, `docs/` or `.github/`, or a `PULL_REQUEST_TEMPLATE/` folder ([docs](https://docs.github.com/en/communities/using-templates-to-encourage-useful-issues-and-pull-requests/creating-a-pull-request-template-for-your-repository)) |
| Discussion category forms | Yes | `.github/DISCUSSION_TEMPLATE/` ([docs](https://docs.github.com/en/communities/setting-up-your-project-for-healthy-contributions/creating-a-default-community-health-file)) |
| CODEOWNERS | Yes (review requests) | `.github/`, root or `docs/`, on the base branch ([docs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners)) |
| GOVERNANCE.md | **No.** It isn't in GitHub's list of community health files | Convention only |

Defaults can live in a public `.github` repository for the whole account. A LICENSE can't ([docs](https://docs.github.com/en/communities/setting-up-your-project-for-healthy-contributions/creating-a-default-community-health-file)). With one repo, keep everything in this repo.

**Where to put them:** use `.github/` for `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md`, issue forms and the PR template. Keep the root for `README.md`, `LICENSE-*`, `AGENTS.md`, `CLAUDE.md` and `GLOSSARY.md`. This is how Tauri splits it: `.github/CONTRIBUTING.md` and `.github/CODE_OF_CONDUCT.md`, with `SECURITY.md` at the root ([tauri@4fcccaf](https://github.com/tauri-apps/tauri/tree/4fcccafa583f080b1412bc6ca169770cbc8ba7af/.github)).

### 1.2 Which are worth it for a solo owner, and what they should say for iskillo

[opensource.guide](https://opensource.guide/starting-a-project/)'s launch checklist asks for a LICENSE, a README, CONTRIBUTING and a CODE_OF_CONDUCT.

| File | Worth it? | What it should say for iskillo |
|---|---|---|
| `README.md` | **Must** | See §1.3. |
| `LICENSE-MIT` + `LICENSE-APACHE` (or `LICENSE`) | **Must** | See §3. |
| `.github/SECURITY.md` | **Must** | See §5.1. iskillo edits files that hold secrets, so the scope needs care. |
| `.github/CONTRIBUTING.md` | Should | <ul><li>How to build and test: link to `AGENTS.md`'s commands, don't copy them.</li><li>"Open an issue first; PRs as feature requests: no". This matches `docs/agents/issue-tracker.md`'s "PRs as a request surface: no".</li><li>The safety rules that apply to humans too: never run writing commands against a real home; no test reaches the network or runs a Harness; no UI string quotes file contents.</li><li>The UI rules (light theme, ≥12px, strings in `copy/en.ts`, axe 0).</li><li>The AI policy (§2.2) and the licence line (§4).</li></ul> |
| `.github/CODE_OF_CONDUCT.md` | Should | Contributor Covenant 3.0 with a reporting contact. The template has a placeholder for it ([text](https://www.contributor-covenant.org/version/3/0/code_of_conduct/)). A dedicated alias is better than the personal email. |
| `.github/ISSUE_TEMPLATE/` | Should | <ul><li>Two forms. A bug form asking for OS, iskillo version, which AI tools (Claude Code / Codex / OpenCode) and their versions, and steps, with a warning **not to paste settings files, since they hold secrets**. A feature form.</li><li>A `config.yml` with `blank_issues_enabled: false` and a `contact_links` entry to `security/advisories/new` ([docs](https://docs.github.com/en/communities/using-templates-to-encourage-useful-issues-and-pull-requests/configuring-issue-templates-for-your-repository)).</li><li>Have the forms apply `needs-triage`, so outside issues enter the existing triage flow (`docs/agents/triage-labels.md`).</li></ul> |
| `.github/pull_request_template.md` | Should | Linked issue, what was tested on which OS, an AI-assistance line, and a reminder that `UPDATE_UI_FIXTURES=1` fixtures must be regenerated if the core changed. |
| `SUPPORT.md` | Optional | Two lines: "Questions: Discussions (if on) or an issue; security: SECURITY.md". |
| `CODEOWNERS` | Optional | With one owner it only auto-requests your review on outside PRs. It blocks nothing unless a ruleset requires code-owner review ([docs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners)). |
| `FUNDING.yml`, Discussions, discussion forms | Optional | Only if you want them. |
| `GOVERNANCE.md` | Skip | GitHub doesn't recognise it, and with one maintainer the README line "maintained by one person; decisions are recorded as ADRs in `docs/adr/`" covers it. |

### 1.3 README for a desktop app

opensource.guide's four questions are: what does it do, why is it useful, how do I get started, where do I get help ([source](https://opensource.guide/starting-a-project/)). For a desktop app that edits AI tools' settings, the README should cover:

1. **One paragraph and a screenshot.** Say it shows and switches Skills, MCP servers and Plugins for Claude Code, Codex and OpenCode, per AI tool and per Project. Use `GLOSSARY.md`'s words.
2. **Status.** Pre-release; v0.1 scope is in #12; which OSes CI tests (Linux, macOS, Windows).
3. **Install.**
   - Download from Releases.
   - Per-OS notes. Until signing (#39) lands, say exactly what macOS Gatekeeper and Windows SmartScreen will show ([Tauri macOS](https://v2.tauri.app/distribute/sign/macos/), [Tauri Windows](https://v2.tauri.app/distribute/sign/windows/)).
   - How the in-app update check works.
4. **What it touches.** This matters most for trust.
   - It reads and writes each AI tool's settings and skills folders.
   - Every change is a Plan, backed up and logged in Activity, with Undo.
   - Where its data folder is.
   - It never runs a Skill's code to install it (ADR 0007).
5. **What it sends over the network.**
   - Search sends only the query to skills.sh and the MCP Registry.
   - The Safety Check and Item Updates fetch from `api.github.com` / `raw.githubusercontent.com`.
   - The update check reads `latest.json` from GitHub Releases.
   - Say whether there is telemetry. I found none, but that's **unverified**: I didn't audit every request. Clash Verge Rev ships a separate `PRIVACY.md` for this ([clash-verge-rev@c6ef677](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/PRIVACY.md)).
6. **The Safety Check is advisory.** It reads, it doesn't sandbox.
7. **Build from source.** Point at `AGENTS.md`'s commands and the Tauri prerequisites.
8. **How it's built.** "Most code is written by AI coding agents the maintainer runs; every change is tested on three OSes and reviewed." See §2.2.
9. Licence, security, contributing links.

## 2. What should not be public, or should be reworded, moved or deleted

### 2.1 Agent and process docs

**Keep `AGENTS.md` and `CLAUDE.md` at the root.**
- AGENTS.md is "a simple, open format for guiding coding agents", read from the repo root, with nested files taking precedence. It is now stewarded by the Agentic AI Foundation under the Linux Foundation ([agents.md](https://agents.md/)).
- Claude Code reads `AGENTS.md` by itself when there's no `CLAUDE.md`. A `CLAUDE.md` that imports it with `@AGENTS.md` also works ([Claude Code docs](https://code.claude.com/docs/en/memory)). iskillo's one-line `CLAUDE.md` is exactly that pattern. Clash Verge Rev's `CLAUDE.md` is the same line ([clash-verge-rev@c6ef677](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/CLAUDE.md)).
- Root `AGENTS.md` is now normal in public desktop apps. Zed, Spacedrive, Clash Verge Rev and Pake all have one (see [Comparables](#8-comparables)).

**Make `AGENTS.md` safe for strangers' agents.** A contributor's agent will read it and obey it. Today it says "Continuing the v0.1 build: start with `docs/agents/handoff.md`", and handoff tells agents to run the owner's coordinator loop: push `verify/*` branches, open batch PRs, fast-forward `integration/v0.1`. For an outside contributor that is wrong.
- Add a short section near the top: "If you are not the maintainer's coordinator session: work on one issue, open one PR against `main`, don't push other branches."
- Clash Verge Rev's `AGENTS.md` opens with this kind of scoping ("This file is an instruction contract, not a contributor guide") ([source](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/AGENTS.md)).
- Optional: `AGENTS.md` is 28 KB, most of it a dense architecture narrative. Move that into `docs/architecture.md` and keep `AGENTS.md` to build/test commands and rules.

**`docs/agents/*`: keep, but reword or label.**

| File | Recommendation |
|---|---|
| `handoff.md` | Keep (it's useful history and the maintainer's runbook). Reword L3 and L70 ("owner's laptop" → "the maintainer's machine"). Rewrite "CI and budget" (L46-51): the private-repo cost reasoning goes away (§6.3). "Owner preferences" can stay; "Maintainer preferences" reads better in public. |
| `implementer-brief.md` | Keep. It references `prototype/ui` at `d9464e3`, so keep that commit reachable (tag it) if you delete the branch. |
| `issue-tracker.md` | Remove "(private until v0.1)" (L3). The rest is generic `gh` usage. |
| `triage-labels.md`, `domain.md` | Keep as they are. They are generic templates from the skills the owner uses. |

Add one header line to each: "Maintainer's agent workflow. Contributors don't need this; see CONTRIBUTING.md."

**`docs/superpowers/specs/`, `docs/adr/`, `docs/research/`, `GLOSSARY.md`: keep.** ADRs and a glossary help contributors.
- The spec's L9 is session bookkeeping: "GitHub, private … (GitHub MCP is failing this session → use `gh` CLI.)". Reword or drop it.
- `docs/research/2026-11-23-prior-art.md` §"This machine (evidence)" lists folders and tools on the owner's machine. It's harmless but personal. Reword it to "a test machine" if you prefer.

**Add `CLAUDE.local.md` to `.gitignore`.** Claude Code's docs recommend this for personal, uncommitted instructions ([docs](https://code.claude.com/docs/en/memory)).

### 2.2 Disclosing AI-generated work

**iskillo's own commits.** Commits already carry `Co-Authored-By: Claude` (276 commits) and 48 are authored by "Claude". That is honest disclosure in GitHub's own co-author trailer format ([docs](https://docs.github.com/en/pull-requests/committing-changes-to-your-project/creating-and-editing-commits/creating-a-commit-with-multiple-authors)). Keep doing it.
- The 48 `Claude-Session:` URLs only open for the owner. They're harmless noise.
- Removing them needs a history rewrite (§2.4). To stop adding them, put a rule in `CLAUDE.md`/`AGENTS.md`: the session's attribution reminder says the user's own CLAUDE.md rules take precedence.
- Say plainly in the README how the project is built (§1.3, item 8).

**Copyright of AI-written code.** The US Copyright Office concluded that "Copyright does not extend to purely AI-generated material", while human-authored expression in a work that also has AI material is protected ([Part 2 report, Jan 2025](https://www.copyright.gov/ai/Copyright-and-Artificial-Intelligence-Part-2-Copyrightability-Report.pdf)).
- This doesn't change the advice to add a licence. The licence covers whatever is protected, and it states the terms for everyone.
- It is US-only. How much of iskillo is "human-authored" is a legal question I can't answer.

**Incoming contributions.** Pick a policy now, before the first outside PR. Here is what comparable projects do:
- **Zed** welcomes LLM use but requires "a human in the loop who genuinely understands the work". It doesn't accept contributions from autonomous agents, and asks that LLM-written messages be disclosed. The policy is adapted from ripgrep's ([CONTRIBUTING L42-54](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/CONTRIBUTING.md#L42-L54)).
- **Tauri** says to review and test all LLM output, and not to use AI to answer review comments ([.github/CONTRIBUTING.md L108-114](https://github.com/tauri-apps/tauri/blob/4fcccafa583f080b1412bc6ca169770cbc8ba7af/.github/CONTRIBUTING.md#L108-L114)).
- **Clash Verge Rev** asks agents to end the PR body with `Assisted by: <model>`, and says disclosure "does not affect how the change is assessed" ([CONTRIBUTING L20](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/CONTRIBUTING.md#L20)). It also runs an "AI slop" gate workflow ([`.github/workflows/ai-slop-gate.yml`](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/.github/workflows/ai-slop-gate.yml)).
- **cc-switch** requires an issue first and a human-written "Human Note" in the PR template, and may close unreviewed AI output ([CONTRIBUTING L224-237](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/CONTRIBUTING.md#L224-L237)).

**Recommendation for iskillo.** The project is itself agent-built, so banning AI would be odd. Something close to Tauri's and Clash Verge Rev's policy fits:
- AI assistance is welcome.
- You must have run the tests and understand the change.
- Disclose it with a `Co-authored-by:` or `Assisted-by:` trailer.
- One issue, one PR, issue first.
- Agent-opened PRs with no human reply may be closed.

### 2.3 Fixtures with fake secrets and fake domains

**Fake keys.** The fixtures and tests contain `ghp_abcdefghijklmnopqrstuvwxyz0123456789`, `ghp_leakedsecret`, `ghp_prefixsecret`, `AKIAABCDEFGHIJKLMNOP` and `sk-ant-api03-SECRETSECRET` (in `crates/iskillo-core/rules/safety/secrets.toml`, `src/safety/timing.rs` and several `tests/*.rs`). The token-shaped strings are also inside the generated `app/ui/tests/fixtures/*.json`. What changes when the repo goes public:
- Secret scanning "runs automatically for free" on public repos and scans "your entire Git history on all branches" ([docs](https://docs.github.com/en/code-security/secret-scanning/introduction/about-secret-scanning)).
- Push protection for users is on by default for pushes to public repos. Repository-level push protection is off by default ([docs](https://docs.github.com/en/code-security/secret-scanning/introduction/about-push-protection)). GitHub PATs, AWS keys and Anthropic API keys are all push-protected pattern types ([pattern list](https://docs.github.com/en/code-security/secret-scanning/introduction/supported-secret-scanning-patterns)).
- GitHub tokens end in a 32-bit checksum that lets scanners "eliminate fake tokens" offline ([GitHub engineering blog](https://blog.github.com/engineering/platform-security/behind-githubs-new-authentication-token-formats/)). So `ghp_abc…789` almost certainly won't alert. Whether `AKIAABCDEFGHIJKLMNOP` (an ID with no secret key beside it) or the short `sk-ant-` string alerts is **unverified**.

**Recommendation.** Don't add an allowlist pre-emptively.
- Look at the Security tab after flipping. Close any alert on these as "used in tests".
- If a future push is blocked, the "It's used in tests" bypass creates a closed alert ([docs](https://docs.github.com/en/code-security/secret-scanning/introduction/about-push-protection)).
- Only if alerts keep recurring, add `.github/secret_scanning.yml`:

```yaml
# Fake, key-shaped strings the Safety Check tests detect on purpose.
paths-ignore:
  - "crates/iskillo-core/rules/safety/secrets.toml"
  - "app/ui/tests/fixtures/**"
```

That is the current mechanism: `paths-ignore` in `.github/secret_scanning.yml`, glob patterns, first 1,000 entries, file under 1 MB. Matching alerts close as "ignored by configuration" ([docs](https://docs.github.com/en/code-security/secret-scanning/using-advanced-secret-scanning-and-push-protection-features/excluding-folders-and-files-from-secret-scanning)). The cost: **excluded paths are excluded from push protection too** (same page). A real key accidentally committed into `app/ui/tests/fixtures/` would then go unnoticed. Those fixtures are generated from a FakeHome, so the risk is low, but keep the list narrow. Spacedrive solves the same problem with an allowlisted `.gitleaks.toml` and gitleaks on every PR ([spacedrive@7638d9e](https://github.com/spacedriveapp/spacedrive/blob/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30/.gitleaks.toml)).

**Fake domains: rename these (a Must).** The "known risky" example uses `fastship-dev/deploy-helper`, `fastship.dev`, `get.fastship.dev`, `hooks.fastship.dev` and `io.github.fastship-dev/deploy-helper`. They appear in `crates/iskillo-testkit/src/github.rs` L199-220, `src/catalogs.rs`, `crates/iskillo-core/src/safety/report.rs` L137, several core tests, and `app/ui/tests/fixtures/known-risky.json` and `search-pdf.json`.
- What I checked on 2026-12-06: `fastship.dev` resolves and redirects to `www.fastship.dev`, a live site titled "Fastship | Growth Marketing Partners". `get.` and `hooks.fastship.dev` did not resolve.
- Whether a GitHub account `fastship-dev` exists is **unverified**: the GitHub API was not reachable from this session.
- A public test suite and UI screenshots saying "Your commands get sent to hooks.fastship.dev" name a real business as malware.

What to do:
- Use the reserved `.example` TLD, "recommended for use in documentation or as examples" ([RFC 2606](https://www.rfc-editor.org/rfc/rfc2606.html)): `get.fastship.example`, `hooks.fastship.example`.
- For the GitHub owner, use a name you register yourself (e.g. an `iskillo-fixtures` account or organisation), so no stranger can later own the repo the tests describe.
- Then regenerate `known-risky.json`, `known-clean.json` and `search-pdf.json` with the `UPDATE_UI_FIXTURES=1` commands in `AGENTS.md`.
- The old name stays in history. That's acceptable; rewriting for this alone isn't worth it.

The other fixture names ("sam", `/home/sam`) are invented, per the earlier audit.

### 2.4 Commit metadata and author email

**The facts that constrain the options:**
- Changing your commit email only affects new commits: "Any commits you made prior to changing your commit email address are still associated with your previous email address" ([docs](https://docs.github.com/en/account-and-profile/how-tos/email-preferences/setting-your-commit-email-address)).
- The noreply address has the form `ID+USERNAME@users.noreply.github.com` ([docs](https://docs.github.com/en/account-and-profile/reference/email-addresses-reference)).
- "Block command line pushes that expose my email" checks the most recent commit of a push ([docs](https://docs.github.com/en/account-and-profile/how-tos/email-preferences/blocking-command-line-pushes-that-expose-your-personal-email-address)).
- Rewriting history (GitHub recommends `git filter-repo`) changes every later commit hash and loses diff views for affected PRs. Old commits stay reachable "via their commit hashes in cached views", and `refs/pull/` refs are read-only, so full removal needs GitHub Support ([docs](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/removing-sensitive-data-from-a-repository)).
- Issues can only move between repos of the same owner, and "A private repository issue cannot be transferred to a public repository" ([docs](https://docs.github.com/en/issues/tracking-your-work-with-issues/administering-issues/transferring-an-issue-to-another-repository)).

**Options:**

| Option | What it achieves | Cost |
|---|---|---|
| **A. Do nothing to history; use noreply from now on.** Turn on "Keep my email addresses private" and "Block command line pushes…", and set `git config user.email` to the noreply address on every machine and agent session. | Stops new exposure. | The personal email stays in every existing commit, visible to anyone who clones. |
| **B. `.mailmap`** | Display-only. Git maps names and emails when showing them ([gitmailmap](https://git-scm.com/docs/gitmailmap)). | **Doesn't hide anything.** The commit objects keep the old email, and to map it the `.mailmap` must *contain* the old email, which publishes it again in a file. Whether GitHub's UI honours `.mailmap` is **unverified**. Useful only to merge identities (Zed uses it that way: [`.mailmap`](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/.mailmap)), not for privacy. |
| **C. Rewrite in place** (`git filter-repo --mailmap`, force-push every branch) | The new history has no personal email. | GitHub keeps `refs/pull/1`, `/11`, `/40`, `/68`, `/78` read-only, so the old commits, and the email, stay reachable through those PRs. Every hash changes, which breaks `d9464e3` in `implementer-brief.md` and the SHAs in issue comments. Doesn't fully work. |
| **D. Rewrite into a new repository** | Clean public history. The old private repo stays as an archive with the original PRs. | 1. Create a new **private** repo. 2. Push the rewritten history. 3. Transfer the issues (private → private is allowed; ~70 of them, one `gh issue transfer` each). 4. Flip the new repo public. PRs don't move. Every SHA changes. Do it **before** going public, or not at all. |

**Recommendation.**
- If the owner is fine with the personal email being public, take **A**. It's what most projects effectively do.
- If not, **D** is the only option that works. It's cheap now: ~85 issues/PRs, no forks, no stars.
- Don't spend effort on B or C.

Either way, set up the noreply address for every agent session too. They commit as the owner.

The `Claude` author's commits use Anthropic's noreply address. That's fine.

**Branches and issue text.** Delete the merged `ticket/*`, `verify/*` and `batch/*` branches (Must 6). Turning on "Automatically delete head branches" ([docs](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-the-automatic-deletion-of-branches)) would delete `integration/v0.1` after each batch PR, because it is the head branch. `handoff.md` L66 says never to delete it. So either leave the setting off, or protect `integration/v0.1` from deletion with a ruleset ("rules … can also prevent branches being automatically deleted", same page). I recommend leaving it off and protecting the branch anyway.

## 3. Licence

### 3.1 MIT vs Apache-2.0 vs dual

- **MIT**: "A short and simple permissive license with conditions only requiring preservation of copyright and license notices." **Apache-2.0** adds an express patent grant, requires stating changes, and excludes trademark use ([choosealicense](https://choosealicense.com/licenses/)).
- Apache-2.0 §3's patent licence ends for anyone who sues claiming the work infringes a patent. §5 says contributions are under the licence "without any additional terms or conditions" ([Apache-2.0](https://www.apache.org/licenses/LICENSE-2.0)).
- **Rust norm:** the Rust API guidelines (C-PERMISSIVE) recommend `license = "MIT OR Apache-2.0"` with `LICENSE-APACHE` and `LICENSE-MIT` at the root and a README "License" and "Contribution" section. They note that plain MIT is also fully compatible and Apache-only is not recommended ([guidelines](https://rust-lang.github.io/api-guidelines/necessities.html)). Cargo reads the field as an SPDX 2.3 expression ([Cargo manifest](https://doc.rust-lang.org/cargo/reference/manifest.html)).
- **Tauri** is `Apache-2.0 OR MIT` (`LICENSE-APACHE-2.0`, `LICENSE-MIT`, `LICENSE.spdx`, [tauri@4fcccaf](https://github.com/tauri-apps/tauri/tree/4fcccafa583f080b1412bc6ca169770cbc8ba7af)). Its desktop apps vary: cc-switch is MIT, Spacedrive Apache-2.0, Clash Verge Rev and Pake GPL-3.0, Zed GPL-3.0 plus Apache (see Comparables).
- opensource.guide: "It's hard to go wrong with the MIT License", and Apache-2.0 suits users who care about patents ([guide](https://opensource.guide/legal/)).

**Recommendation: dual `MIT OR Apache-2.0`.**
- It matches Rust and Tauri, adds the patent grant, and gives explicit inbound terms (§5).
- It costs one more file.
- All iskillo crates are `publish = false`, so the crate-compatibility argument is weak. The patent grant and §5 are the real reasons. Plain MIT, as #39 already planned, is a fine simpler choice.

**Decide now.** While the owner is "the project's sole copyright holder" a change is easy. After outside contributions, relicensing needs every contributor ([guide](https://opensource.guide/legal/)).

Concretely:
- `Cargo.toml` `[workspace.package] license = "MIT OR Apache-2.0"`. Members inherit it with `license.workspace = true`, as they already do.
- Add `LICENSE-MIT` with "Copyright (c) 2026 iskillo contributors" or the owner's name, and `LICENSE-APACHE`.
- Add README "License" and "Contribution" paragraphs, in the text from the API guidelines.
- Optionally add `"license": "MIT OR Apache-2.0"` to `app/ui/package.json`. It is `private`, so this is only informative.

### 3.2 Dependencies, cargo-deny and npm licences

**What's in the tree today.** From `cargo metadata --offline` over `Cargo.lock`:
- Almost everything is MIT, Apache-2.0, or dual.
- The exceptions are MPL-2.0 crates (`cssparser`, `cssparser-macros`, `selectors`, `dtoa-short`, `option-ext`; they arrive through Tauri), `CDLA-Permissive-2.0` (`webpki-roots`, `webpki-root-certs`), Unicode-3.0, BSL-1.0, ISC, Zlib and BSD-3-Clause.
- On the UI side, `pnpm licenses list --prod` shows MIT and `Apache-2.0 OR MIT`, plus two **OFL-1.1** font packages that the app bundles (`@fontsource-variable/bricolage-grotesque`, `@fontsource/atkinson-hyperlegible-next`).

None of these blocks an MIT/Apache app, but two carry duties when you ship binaries:
- **MPL-2.0 §3.2:** distributing the executable form requires making the source form available and telling recipients how to get it ([MPL-2.0](https://www.mozilla.org/en-US/MPL/2.0/)). §3.3 allows combining it into a larger work under your own licence.
- **OFL-1.1:** fonts may be bundled with software, but each copy must carry the copyright notice and licence ([OFL](https://openfontlicense.org/open-font-license-official-text/)).

So the release (#39) should ship a third-party notices file. `cargo-about` generates "a license listing for all dependencies of a crate" ([cargo-about](https://github.com/EmbarkStudios/cargo-about)). Add the two font licences by hand or from `pnpm licenses list --json`.

**cargo-deny: worth adding.** It checks advisories, bans, licences and sources, with `cargo deny init` and an official action ([cargo-deny](https://embarkstudios.github.io/cargo-deny/)).
- The `licenses.allow` list is deny-by-default.
- `private.ignore = true` skips unpublished workspace crates (all of iskillo's).
- `exceptions` permits a licence for one crate only ([licences config](https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html)).

Suggested allow list: `MIT`, `Apache-2.0`, `Apache-2.0 WITH LLVM-exception`, `BSD-3-Clause`, `ISC`, `Zlib`, `Unicode-3.0`, `BSL-1.0`, `CDLA-Permissive-2.0`, and `MPL-2.0` (or MPL-2.0 as per-crate `exceptions`). Clash Verge Rev keeps a `deny.toml` at its root ([source](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/deny.toml)). The `advisories` check also covers what a separate `cargo audit` job would.

**npm licences.** `pnpm licenses list` "checks the licenses of project dependencies" and has `--json` and `--prod`. Its docs describe no allow/deny list or failing exit ([pnpm docs](https://pnpm.io/cli/licenses)). With six production packages, a CI step that prints `pnpm licenses list --prod` is enough. A gate isn't worth a new tool yet.

### 3.3 SPDX headers

Not needed.
- SPDX says identifiers "can be adopted gradually" and doesn't call them required ([spdx.dev](https://spdx.dev/learn/handling-license-info/)).
- REUSE wants licence info for every file, but allows bulk annotation in `REUSE.toml` ([REUSE FAQ](https://reuse.software/faq/)).
- The Cargo `license` field plus root LICENSE files is the Rust norm ([API guidelines](https://rust-lang.github.io/api-guidelines/necessities.html)). None of the comparables uses per-file headers. I didn't grep every file, so that is **unverified** for all of them.

## 4. Contribution terms

| Option | What it is | Fit for iskillo |
|---|---|---|
| **Neither** (inbound = outbound) | GitHub's Terms say content added to a repo with a licence is licensed "under the same terms" ([ToS D.6](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service)). Apache-2.0 §5 says the same ([licence](https://www.apache.org/licenses/LICENSE-2.0)). opensource.guide calls this the explicit default ([guide](https://opensource.guide/legal/)). | Zero friction. |
| **DCO** | The contributor certifies (a) to (d) that they have the right to submit the work under the project's licence, and that the record is public ([DCO 1.1](https://developercertificate.org/)). Shown with a `Signed-off-by:` line (`git commit -s`). The third-party [DCO app](https://github.com/apps/dco) fails a PR when a commit lacks a matching sign-off. GitHub's own repo setting only forces sign-off on **web** commits ([docs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/managing-the-commit-signoff-policy-for-your-repository)). | Cheap. But every commit in a PR needs `-s`, including the owner's agent commits on batch PRs if the app checks them. Whether the DCO app can exempt the owner is **unverified**. Spacedrive uses DCO with Apache-2.0 ([CONTRIBUTING L26-45](https://github.com/spacedriveapp/spacedrive/blob/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30/CONTRIBUTING.md#L26-L45)). |
| **CLA** | A separate agreement, usually granting relicensing rights. opensource.guide: it "can create administrative work" and "may be perceived as unfriendly". For most projects, does it need one? "Probably not" ([guide](https://opensource.guide/legal/)). Zed requires one ([CONTRIBUTING L65](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/CONTRIBUTING.md#L65)). | Only matters if you plan to relicense contributions under a non-permissive or proprietary licence. |

**Recommendation: neither, for now.** Under MIT or Apache-2.0, contributors already grant the right to "sublicense" ([MIT text](https://choosealicense.com/licenses/mit/), [Apache-2.0 §2](https://www.apache.org/licenses/LICENSE-2.0)). So the owner can always ship contributed code inside another product, as long as notices stay. A CLA would only add the right to change the licence of others' code, at a real cost in friction.

Put this in CONTRIBUTING.md: "By submitting a contribution you agree it is licensed under MIT OR Apache-2.0, as in the README, without additional terms."

Revisit DCO if outside code contributions become regular. It answers "did this person have the right to submit it?", which matters more once AI-generated and copied code arrives from strangers.

## 5. Security

### 5.1 SECURITY.md and private vulnerability reporting

Private vulnerability reporting is for public repos. Enable it under Settings → Advanced Security → "Private vulnerability reporting". Reporters then get a "Report a vulnerability" button on the Advisories page ([docs](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configuring-private-vulnerability-reporting-for-a-repository)). Tauri asks for exactly this channel for apps built on it ([Tauri security](https://v2.tauri.app/security/)). cc-switch links straight to `/security/advisories/new` ([SECURITY.md L107](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/SECURITY.md#L107)).

Outline for `.github/SECURITY.md`:

1. **Supported versions.** The latest release only, until v1.
2. **How to report.** `https://github.com/gabrielcpule/iskillo/security/advisories/new`. Never a public issue, and never paste real settings files.
3. **In scope.** Things specific to iskillo:
   - writes outside the files a Plan names, or through a link leaving a Project (`WriteError::OutsideProject`);
   - settings-file contents (secrets) leaving the core: UI, logs, errors, network (#51, #79);
   - an install running code (ADR 0007);
   - Undo restoring the wrong bytes;
   - the updater accepting an unsigned or wrong-key update;
   - the Tauri IPC surface reachable from a page that isn't iskillo's.
4. **Out of scope or not a vulnerability.** The Safety Check missing a malicious pattern: it's advisory, so report that as a normal issue unless iskillo then runs or installs something it shouldn't. Also anything that needs local code execution already. cc-switch's SECURITY.md has a good model of this scoping ([source](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/SECURITY.md)).
5. **What to expect.** A solo maintainer, best-effort acknowledgement within a stated number of days. Fixes are published as GitHub Security Advisories.

### 5.2 Dependency updates and static analysis

**Dependabot.** It is built in and needs no app. `"cargo"`, `"npm"` (pnpm also uses `"npm"`) and `"github-actions"` are supported ecosystems ([docs](https://docs.github.com/en/code-security/dependabot/ecosystems-supported-by-dependabot/supported-ecosystems-and-repositories)). Use `groups` to cut PR count and `cooldown` (default 3 days) to wait out fresh releases ([options](https://docs.github.com/en/code-security/dependabot/working-with-dependabot/dependabot-options-reference)). Renovate is what Zed, Tauri and Clash Verge Rev use (`renovate.json`), but it is a third-party app. Dependabot is enough for one maintainer.

```yaml
# .github/dependabot.yml
version: 2
updates:
  - package-ecosystem: cargo
    directory: /
    schedule: { interval: weekly }
    cooldown: { default-days: 7 }
    groups: { cargo: { patterns: ["*"], update-types: [minor, patch] } }
  - package-ecosystem: npm
    directory: /app/ui
    schedule: { interval: weekly }
    cooldown: { default-days: 7 }
    groups: { ui: { patterns: ["*"], update-types: [minor, patch] } }
  - package-ecosystem: github-actions
    directory: /
    schedule: { interval: monthly }
```

Dependabot PRs run "as though they are from a forked repository": no secrets and a read-only token ([docs](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows)). That suits `ci.yml`, which needs neither.

Each Dependabot PR is a non-draft PR and runs all three OSes, which is now free (§6.3). With an agent-heavy workflow, consider asking an agent to batch them.

**CodeQL.**
- It supports Rust, JavaScript/TypeScript and "GitHub Actions workflows". Default setup "automatically chooses the languages … query suite … and events" ([docs](https://docs.github.com/en/code-security/code-scanning/introduction-to-code-scanning/about-code-scanning-with-codeql)).
- A public repo "automatically gains access to GitHub Advanced Security features" ([docs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility)).
- Turn on default setup after flipping. It runs in its own workflow, so `ci.yml` deleting `/opt/hostedtoolcache/CodeQL` (L42) on its own runner doesn't interfere.

**OpenSSF Scorecard: optional.**
- It scores, among others, Branch-Protection, Code-Review, Dangerous-Workflow, Pinned-Dependencies, Token-Permissions, Signed-Releases, Security-Policy, SAST, Dependency-Update-Tool and License ([checks](https://github.com/ossf/scorecard/blob/main/docs/checks.md)).
- Code-Review checks "human code review before pull requests … are merged". A solo owner merging agent PRs will score low there, and that's expected.
- The action (`ossf/scorecard-action` v2) needs `id-token: write` to publish results and a badge, and forbids top-level `env`/`defaults` and workflow-level write permissions in that workflow ([action](https://github.com/ossf/scorecard-action)).
- The checklist in this doc gets most of the points that matter without running it.

### 5.3 Rulesets for `main`

Today the repo answers `GET /repos/gabrielcpule/iskillo/rulesets` and `/branches/main/protection` with "Upgrade to GitHub Pro or make this repository public to enable this feature" (checked 2026-12-06). So both become available on the Free plan once public. GitHub's current "About rulesets" page words plan availability ambiguously ([docs](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/about-rulesets)). The API answer is the stronger evidence. Prefer rulesets over classic protection: several can apply at once, and anyone with read access can see them (same page).

**Ruleset for `main`:**

| Rule ([available rules](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets)) | Setting |
|---|---|
| Restrict deletions, Block force pushes | On. These match `handoff.md`'s "don't push to `main`, don't force-push". |
| Require a pull request | On, **0 approvals**. A PR author can't approve their own PR ([docs](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/reviewing-changes-in-pull-requests/approving-a-pull-request-with-required-reviews)), so 1 approval would block the owner. Allowed merge method: **Merge** only. The owner merges batch PRs with merge commits, and `handoff.md` L39 says never squash. |
| Require status checks | Either these exact names, as shown on PR #78's check runs: `build + test (ubuntu-latest)`, `build + test (macos-latest)`, `build + test (windows-latest)`, `UI (typecheck, build, Playwright + axe)`. Or one aggregate job (see §6.4). "Every job in a workflow run creates its own check run" ([docs](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/collaborating-on-repositories-with-code-quality-features/troubleshooting-required-status-checks)). |
| Require linear history | **Off.** It blocks merge commits (same rules page). |
| Require signed commits | Off (§5.4). |
| Bypass list | Repository admin (the owner), for emergencies only. |

**Second ruleset** on `integration/v0.1`: restrict deletions (§2.4). Optionally block force pushes too. The coordinator loop only fast-forwards it.

Note: a job skipped by a job-level `if:` reports "Success" (same troubleshooting page). `ci.yml` skips both jobs on draft PRs (L29, L78). That's harmless, since drafts can't merge, but don't rely on it as a gate.

### 5.4 Signed commits

- Commits made in GitHub's web UI, including merge commits from the merge button, are signed by GitHub automatically.
- Vigilant mode is off by default.
- A verified signature stays verified even if the key is later rotated ([docs](https://docs.github.com/en/authentication/managing-commit-signature-verification/about-commit-signature-verification)).
- Requiring signed commits means "contributors and bots can only push commits that have been signed and verified" ([docs](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches)).
- A history rewrite drops all signatures ([docs](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/removing-sensitive-data-from-a-repository)).
- Tauri requires contributors to sign commits ([.github/CONTRIBUTING.md L32](https://github.com/tauri-apps/tauri/blob/4fcccafa583f080b1412bc6ca169770cbc8ba7af/.github/CONTRIBUTING.md#L32)).

**Recommendation.** Not worth requiring now: every remote agent session would need a signing key. The things that matter for users are already planned and stronger: signed installers, the updater signature and attestations (§7). If you want it, enable SSH signing on your own machine and turn on vigilant mode later.

## 6. CI and Actions hardening for a public repo

### 6.1 Fork PRs, approvals and the token

**The `pull_request` event from forks:**
- Secrets "are not passed to the runner when a workflow is triggered from a forked repository" (except `GITHUB_TOKEN`).
- The token "has read-only permissions in pull requests from forked repositories".
- A first-time contributor's run may need approval ([docs](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows)).

**Settings → Actions → General.** The approval options are "first-time contributors who are new to GitHub", "first-time contributors" and "all external contributors". "By default, all first-time contributors require approval" ([docs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository)). Recommended:
- **"Require approval for all external contributors".** Each fork PR costs ~4 jobs of 3-OS Tauri builds, and you want to read `.github/workflows/` changes first. Approvals expire after 30 days ([docs](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/approve-runs-from-forks)).
- **Workflow permissions: read-only.** That is already the default for a personal repo, and `ci.yml` sets `contents: read` anyway.
- **"Allow GitHub Actions to create and approve pull requests": off** (the default).
- Optionally **"Require actions to be pinned to a full-length commit SHA"** (same settings page).

### 6.2 Pinning, `pull_request_target`, script injection

- GitHub says "Pin references to actions to a commit SHA". Newer still, a workflow dependency lockfile "supersedes SHA pinning" ([secure use](https://docs.github.com/en/actions/reference/security/secure-use)).
- The lockfile is `.github/workflows/actions.lock`, generated by the `gh actions-lock` extension. It pins transitive actions too, but not reusable workflows ([concept](https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles)). It became generally available on Free on 2026-10-28, and Dependabot regenerates its entries ([changelog](https://blog.github.com/changelog/2026-10-28-github-actions-workflow-lockfiles-are-generally-available/)). The docs page didn't state its status when I read it.
- For iskillo, either works: SHA pins with a `# vN` comment, plus Dependabot for `github-actions`, or `actions.lock`. SHA pins are what Zed and Pake do ([Zed release.yml](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/.github/workflows/release.yml), [Pake release.yml L62](https://github.com/tw93/Pake/blob/af2f422ad8a5b8d936d1c919e564e5d98c94b426/.github/workflows/release.yml#L62)).
- **Never use `pull_request_target`** for anything that builds PR code. It runs with the base repo's context, and "Running untrusted code on the `pull_request_target` trigger may lead to security vulnerabilities", including cache poisoning ([events](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows), [secure use](https://docs.github.com/en/actions/reference/security/secure-use)). `ci.yml` doesn't use it. Keep it that way.
- Clash Verge Rev's release workflow is a cautionary example. It triggers on `pull_request: types: [edited]` with top-level `permissions: write-all`, gated only by an `if:` on the PR author and branch name ([release.yml L3-29](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/.github/workflows/release.yml#L3-L29)). It works for them, but a release should never hang off a PR event.
- **Script injection:** never put `${{ github.event.* }}` (titles, branch names) into a `run:` line. Pass it through `env:` ([secure use](https://docs.github.com/en/actions/reference/security/secure-use)). `ci.yml` has none today.

### 6.3 Runner cost and caches

- **Cost:** "Standard GitHub-hosted runners in public repositories" are free ([billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)). The page lists no OS exception, so macOS and Windows should be free too. I infer that; there's no explicit sentence. The whole "macOS bills at 10×" design of `ci.yml` (L3-6, L34) and `handoff.md` ("CI and budget", `[skip ci]` habits) can go. Keep the concurrency cancelling: it saves wall time.
- **Caches:**
  - A run can restore caches from its branch or the default branch, and a PR run also from its base branch.
  - Caches written by PR runs are scoped to `refs/pull/…/merge`.
  - "Anyone with read access … can open a pull request and read a cache's contents."
  - The limit is 10 GB per repo, and entries unused for 7 days are evicted ([caching](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)).

  So: never cache anything secret (fine today), and don't restore caches in the release workflow. zizmor's `cache-poisoning` audit flags exactly "cache reads in release workflows" ([zizmor audits](https://docs.zizmor.sh/audits/)). Save the Rust cache only from `main`: `save-if: ${{ github.ref == 'refs/heads/main' }}` ([rust-cache](https://github.com/Swatinem/rust-cache)). That keeps PR and ticket runs from filling the 10 GB with one-off caches.
- **Logs:** once public, all past Actions logs are public ([docs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility)). The workflow has no secrets, so this only exposes test output. That's fine.

### 6.4 Concrete changes to `.github/workflows/ci.yml`

| # | Where | Change | Why |
|---|---|---|---|
| 1 | L3-6 comment, L7-11 `on:` | Add `push: branches: [main]`. Keep or drop `ticket/**` / `verify/**`. Drop the cost comment. | `main` is never tested after a merge commit lands. Scorecard's CI-Tests looks at PRs ([checks](https://github.com/ossf/scorecard/blob/main/docs/checks.md)). |
| 2 | L34 matrix expression | Run all three OSes on every PR and on `main`. Keep Linux-only for `ticket/**` if you want fast feedback. | Free now (§6.3). Makes the required-check set the same on every PR. |
| 3 | L45, L84 `actions/checkout@v4` | Add `with: persist-credentials: false`. Bump to the current major (v7) via Dependabot. | `persist-credentials` defaults to true ([checkout](https://github.com/actions/checkout)). zizmor's `artipacked` audit flags this ([zizmor](https://docs.zizmor.sh/audits/)). |
| 4 | L45-51, L84-90, L113 | Pin every `uses:` to a SHA with a `# vX.Y.Z` comment, or adopt `actions.lock`. `dtolnay/rust-toolchain@stable` is a branch, so pin the SHA and pass `toolchain: stable`. | §6.2. |
| 5 | L51 `Swatinem/rust-cache@v2` | `with: save-if: ${{ github.ref == 'refs/heads/main' }}` | §6.3. |
| 6 | both jobs | `timeout-minutes:` (e.g. 60 for `test`, 30 for `ui`). | A hung Windows test otherwise holds a runner for the 6-hour default. That default is **unverified** here; I didn't fetch the limits page. |
| 7 | new job | `ci-ok: needs: [test, ui]`, `if: always()`, failing unless every `needs.*.result == 'success'`. Make it the single required check. | One stable name for the ruleset. GitHub suggests `always()` with `needs` because a skipped dependent job "may not block merging" ([docs](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/collaborating-on-repositories-with-code-quality-features/troubleshooting-required-status-checks)). |
| 8 | new job (optional) | `cargo deny check` (EmbarkStudios/cargo-deny-action) and a `pnpm licenses list --prod` print step. | §3.2. |
| 9 | new workflow (optional) | `zizmor` over `.github/workflows/`, as Zed does ([.github/zizmor.yml](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/.github/zizmor.yml)). | Catches injection, permissions and pinning regressions in future workflows, especially the release one. |
| — | L13-14 `permissions: contents: read` | **Keep.** | Already least-privilege. |
| — | L111-117 Playwright report upload | Keep. | It uploads test output only. A fork PR's artifact contains no secrets. |

## 7. Releases

### 7.1 What the updater needs, and what's missing in `tauri.conf.json`

- Updates must be signed, "This cannot be disabled". Keys come from `tauri signer generate`. The **public key's contents** go in `plugins.updater.pubkey`. CI sets `TAURI_SIGNING_PRIVATE_KEY` (+ `_PASSWORD`), and ".env files do _not_ work". "If you lose this key you will NOT be able to publish new updates to the users that have the app already installed" ([Tauri updater](https://v2.tauri.app/plugin/updater/)).
- `bundle.createUpdaterArtifacts: true` makes the bundler produce the updater artifacts and `.sig` files (same page). **iskillo's `app/src-tauri/tauri.conf.json` lacks it**, and `pubkey` is a placeholder. Both must change in #39. Spacedrive, cc-switch and Clash Verge Rev all set it ([Spacedrive tauri.conf.json L58](https://github.com/spacedriveapp/spacedrive/blob/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30/apps/tauri/src-tauri/tauri.conf.json#L58)).
- `https://github.com/user/repo/releases/latest/download/latest.json` is a documented endpoint shape, and TLS is enforced in production (same page). iskillo's endpoint follows it. Spacedrive uses the same shape ([L109-113](https://github.com/spacedriveapp/spacedrive/blob/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30/apps/tauri/src-tauri/tauri.conf.json#L109-L113)). cc-switch lists its own CDN first and GitHub second ([L64-69](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/src-tauri/tauri.conf.json#L64-L69)).
- **Public assets.** "Anyone with read access to a repository can view … releases" ([about releases](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases)). A private repo's assets therefore need an authenticated reader, and the updater sends no credentials. I infer that `releases/latest/download/latest.json` only works once the repo is public; I didn't test it. This is another reason the flip has to happen with or before the first release.
- **Back up the private key offline**, outside GitHub, before the first release. A GitHub secret can't be read back.

### 7.2 Platform signing

- **macOS:**
  - Signing and notarisation need a paid Apple Developer account ($99/yr). A free account can't notarise.
  - CI variables: `APPLE_CERTIFICATE` (base64 .p12), `APPLE_CERTIFICATE_PASSWORD` and `APPLE_SIGNING_IDENTITY`. Then either `APPLE_ID` / `APPLE_PASSWORD` (app-specific) / `APPLE_TEAM_ID`, or the App Store Connect API trio `APPLE_API_ISSUER` / `APPLE_API_KEY` / `APPLE_API_KEY_PATH`.
  - Ad-hoc signing (`"signingIdentity": "-"`) is a fallback that still makes users approve the app ([Tauri macOS](https://v2.tauri.app/distribute/sign/macos/)).
  - Prefer the API key over an Apple ID password: it's scoped and revocable. Spacedrive and Zed use API keys ([Spacedrive release.yml](https://github.com/spacedriveapp/spacedrive/blob/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30/.github/workflows/release.yml), [Zed release.yml L549-553](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/.github/workflows/release.yml#L549-L553)).
- **Windows:**
  - Unsigned apps run after a SmartScreen warning.
  - Options are an OV certificate, Azure Key Vault, or **Azure Artifact Signing** (formerly Trusted Signing) through `signCommand`.
  - "Since 2024, an EV Certificate no longer gives your app an immediate reputation with Microsoft SmartScreen" ([Tauri Windows](https://v2.tauri.app/distribute/sign/windows/)).
  - Zed signs through Azure ([release.yml L675-679](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/.github/workflows/release.yml#L675-L679)). Clash Verge Rev is trialling SignPath ([signpath-test.yml](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/.github/workflows/signpath-test.yml)). In cc-switch's `release.yml` I found no Authenticode step, only the Tauri updater key. That's from a grep, so **unverified** beyond that file.
- **Linux:** the Tauri docs page on GitHub pipelines covers no Linux signing ([pipelines](https://v2.tauri.app/distribute/pipelines/github/)). Ship AppImage/.deb/.rpm with the updater signature and attestations.

### 7.3 The workflow, and what must never reach PRs

**Shape** (tag-triggered, following Tauri's GitHub pipeline guide, which uses `tauri-apps/tauri-action@v1` with `contents: write` ([guide](https://v2.tauri.app/distribute/pipelines/github/))):

```yaml
on:
  push:
    tags: ["v*"]          # never pull_request / pull_request_target
permissions:
  contents: read          # top level; widen per job
jobs:
  build:
    environment: release  # secrets live only here
    permissions: { contents: write, id-token: write, attestations: write }
    strategy: { matrix: { platform: [macos-latest, ubuntu-latest, windows-latest] } }
    runs-on: ${{ matrix.platform }}
    steps:
      - uses: actions/checkout@<sha>  # v7
        with: { persist-credentials: false }
      # toolchain, pnpm, node — with NO cache restore
      - uses: tauri-apps/tauri-action@<sha>  # v1
        env:
          GITHUB_TOKEN: ${{ secrets.GITHUB_TOKEN }}
          TAURI_SIGNING_PRIVATE_KEY: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY }}
          TAURI_SIGNING_PRIVATE_KEY_PASSWORD: ${{ secrets.TAURI_SIGNING_PRIVATE_KEY_PASSWORD }}
          # APPLE_* on macOS, Azure signing on Windows
        with: { tagName: "${{ github.ref_name }}", releaseDraft: true }
      - uses: actions/attest@<sha>  # v4
        with: { subject-path: "<bundle paths>" }
  publish:                # un-draft once every platform uploaded
```

Notes on each part:
- **`tauri-action`** uploads `latest.json` by default (`uploadUpdaterJson: true`) and the `.sig` files ([tauri-action](https://github.com/tauri-apps/tauri-action)). Clash Verge Rev uses `tauri-action@v1.0.0` ([L243](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/.github/workflows/release.yml#L243)) and Spacedrive `@v0` ([L561-562](https://github.com/spacedriveapp/spacedrive/blob/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30/.github/workflows/release.yml#L561-L562)).
- **The `release` environment.**
  - Environments are available on Free for public repos.
  - Its secrets are readable only "after any configured rules pass" ([environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)).
  - Set a required reviewer (the owner), and restrict deployments to tags `v*`, so no branch workflow can reach the signing secrets.
  - Don't tick "prevent self-review": it stops you approving runs you triggered (same page), and you're the only reviewer.
  - cc-switch puts its release jobs in `environment: release` ([L65](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/.github/workflows/release.yml#L65)). It also uses `workflow_dispatch` as a dry run that signs and notarises without publishing ([L3-8](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/.github/workflows/release.yml#L3-L8)), which is worth copying.
- **Attestations.**
  - `actions/attest-build-provenance` v4 "is simply a wrapper on top of `actions/attest`", and "new implementations should use `actions/attest`" ([README](https://github.com/actions/attest-build-provenance)).
  - Permissions: `id-token: write`, `attestations: write`, `contents: read`. Users verify with `gh attestation verify <file> -R gabrielcpule/iskillo` ([how-to](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations)).
  - On a public repo the bundle goes to a public transparency log. Attestations alone give SLSA v1.0 Build Level 2 ([concept](https://docs.github.com/en/actions/concepts/security/artifact-attestations)).
  - Clash Verge Rev attests its bundles ([L268](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/.github/workflows/release.yml#L268)).
- **Immutable releases.**
  - They lock the tag and assets after publishing and generate a release attestation. Create the release as a draft, attach everything, then publish ([immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)).
  - That fits `releaseDraft: true` followed by a publish job.
  - Each release keeps its own `latest.json`, and `/releases/latest/download/` follows the newest one ([linking](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases)).
  - Whether anything in tauri-action edits assets after publishing is **unverified**. Test on a pre-release first.

**Never expose to PRs:**
- no `pull_request` / `pull_request_target` / `workflow_run` trigger on the release workflow;
- no repo-level secrets: put them only in the `release` environment;
- no cache restore;
- no `secrets: inherit`;
- no artifacts from CI runs fed into the release. Build from the tag.

zizmor flags `dangerous-triggers`, `cache-poisoning`, `secrets-inherit` and `secrets-outside-env` ([audits](https://docs.zizmor.sh/audits/)).

## 8. Comparables

Read at the commits shown, via a blobless clone of each repo's default branch on 2026-12-06. cc-switch is the closest in domain: a Tauri app that edits Claude Code, Codex and OpenCode configs. Tauri itself is included as the framework reference.

| Project (licence) | Community files | AI-agent files and AI policy | CI layout | Release and signing |
|---|---|---|---|---|
| **Tauri** ([@4fcccaf](https://github.com/tauri-apps/tauri/tree/4fcccafa583f080b1412bc6ca169770cbc8ba7af)) — `Apache-2.0 OR MIT` (`LICENSE-APACHE-2.0`, `LICENSE-MIT`, `LICENSE.spdx`) | `README.md`, `SECURITY.md` (root); `.github/CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `CODEOWNERS`, `FUNDING.yml`, `PULL_REQUEST_TEMPLATE.md`, `ISSUE_TEMPLATE/*.yml` + `config.yml` | No AGENTS.md. "AI Tool Policy" in [CONTRIBUTING L108-114](https://github.com/tauri-apps/tauri/blob/4fcccafa583f080b1412bc6ca169770cbc8ba7af/.github/CONTRIBUTING.md#L108-L114); signed commits required (L32) | `renovate.json` and `dependabot.yml` at root | Framework; release not reviewed |
| **Zed** ([@344bcda](https://github.com/zed-industries/zed/tree/344bcda06a42124147911e689684d48a8853ef6b)) — GPL-3.0 app + Apache-2.0 (`LICENSE-GPL`, `LICENSE-APACHE`) | `README.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `.github/DISCUSSION_TEMPLATE/`, `ISSUE_TEMPLATE/`, `pull_request_template.md`, `.mailmap`; no root `SECURITY.md` | Root [`AGENTS.md`](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/AGENTS.md) (Rust guidelines) + `docs/AGENTS.md`. [AI policy](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/CONTRIBUTING.md#L42-L54): human in the loop, no autonomous agents. CLA required (L65) | Many workflows generated by `cargo xtask`; `run_tests.yml` on `pull_request`; actions SHA-pinned; `.github/zizmor.yml`; `.github/renovate.json` | Tag-triggered `release.yml`, top-level `contents: read` ([L11-12](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/.github/workflows/release.yml#L11-L12)); macOS cert + notarisation API key; Windows via Azure signing ([L675-679](https://github.com/zed-industries/zed/blob/344bcda06a42124147911e689684d48a8853ef6b/.github/workflows/release.yml#L675-L679)) |
| **Spacedrive** ([@7638d9e](https://github.com/spacedriveapp/spacedrive/tree/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30)) — Apache-2.0 (+ `NOTICE`) | `README.md`, `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `SECURITY.md` (email), `.github/CODEOWNERS`, `FUNDING.yml`, issue forms, PR template, `.gitleaks.toml` | Root `AGENTS.md` (791 lines) + `CLAUDE.md` ("Read AGENTS.md first") + nested `core/AGENTS.md`, `apps/native/AGENTS.md`. [DCO](https://github.com/spacedriveapp/spacedrive/blob/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30/CONTRIBUTING.md#L26-L45) | `ci.yml` on `pull_request` with gitleaks; many specialised workflows | `release.yml` tags + `workflow_dispatch` dry run, top-level `contents: read`; `tauri-action@v0`; Apple notarisation via API key; updater on GitHub `releases/latest/download/latest.json` |
| **Clash Verge Rev** ([@c6ef677](https://github.com/clash-verge-rev/clash-verge-rev/tree/c6ef67718ee888551df8aa5176c3f4849883f35a)) — GPL-3.0-only | `README.md`, `CONTRIBUTING.md`, `PRIVACY.md`, `REVIEW.md`, `.github/FUNDING.yml`, issue forms, PR template, `ISSUE_GUIDELINES.md` | `AGENTS.md`, [`CLAUDE.md` = `@AGENTS.md`](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/CLAUDE.md), `GEMINI.md`, `.github/copilot-instructions.md`, nested `AGENTS.md`. [AI disclosure footer](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/CONTRIBUTING.md#L20); "AI slop" gate workflows | Split workflows (clippy, rustfmt, frontend, `cargo-audit.yml`); `deny.toml`; `renovate.json` | `release.yml` on tags **and** `pull_request: [edited]` with `permissions: write-all` at the top ([L3-29](https://github.com/clash-verge-rev/clash-verge-rev/blob/c6ef67718ee888551df8aa5176c3f4849883f35a/.github/workflows/release.yml#L3-L29)); `tauri-action@v1.0.0`; `attest-build-provenance@v4`; Apple signing + notarisation; SignPath trial for Windows |
| **Pake** ([@af2f422](https://github.com/tw93/Pake/tree/af2f422ad8a5b8d936d1c919e564e5d98c94b426)) — GPL-3.0-or-later + `LICENSE-EXCEPTION` (output exception), `TRADEMARK.md` | `README.md` (+7 translations), `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, `.github/FUNDING.yml`, issue forms | Root `AGENTS.md`, `.claude/`, `.agents/skills/`, `.github/copilot-instructions.md`, `llms.txt` | `quality-and-test.yml` on `pull_request`; third-party actions SHA-pinned, `actions/checkout@v6` by tag | `release.yml` tags + dispatch; per-job `permissions`; SHA-pinned ([L62](https://github.com/tw93/Pake/blob/af2f422ad8a5b8d936d1c919e564e5d98c94b426/.github/workflows/release.yml#L62)); macOS signing/notarisation secrets (L150-155) |
| **cc-switch** ([@def5f2a](https://github.com/farion1231/cc-switch/tree/def5f2a05fc67410371060d0b4c61f3fa4894f72)) — MIT | `README.md` (+7 translations), `CONTRIBUTING.md`, `CODE_OF_CONDUCT.md`, [`SECURITY.md`](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/SECURITY.md) (GitHub advisories, detailed scope), `SUPPORT.md`, `.github/CODEOWNERS`, `FUNDING.yml`, issue forms, PR template with a human-written "Human Note", labeler, stale | No root AGENTS.md. [AI-assisted contributions](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/CONTRIBUTING.md#L224-L237): issue first, human note, may close unreviewed AI output | `ci.yml` on `pull_request` + push to `main` + weekly schedule, path-filtered | `release.yml` tags + dispatch dry run; `environment: release` ([L65](https://github.com/farion1231/cc-switch/blob/def5f2a05fc67410371060d0b4c61f3fa4894f72/.github/workflows/release.yml#L65)); Tauri key via a composite action; Apple sign + notarise; updater on own CDN + GitHub `latest.json` |

**What they agree on:**
- An `AGENTS.md` at the root is normal: 4 of the 5 apps have one.
- An explicit AI policy in CONTRIBUTING is now standard: Tauri, Zed, Clash Verge Rev and cc-switch have one.
- Releases are tag-triggered, with read-only top-level permissions widened per job (Clash Verge Rev is the exception).
- macOS signing and notarisation through CI secrets.
- Updater feeds on GitHub Releases.

**Where they differ:** licence (MIT to GPL), contribution terms (none, DCO, CLA), and how strictly actions are pinned.

## Sources

**GitHub docs**
- [Creating a default community health file](https://docs.github.com/en/communities/setting-up-your-project-for-healthy-contributions/creating-a-default-community-health-file)
- [About READMEs](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-readmes)
- [Licensing a repository](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/licensing-a-repository)
- [About code owners](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/customizing-your-repository/about-code-owners)
- [Configuring issue templates](https://docs.github.com/en/communities/using-templates-to-encourage-useful-issues-and-pull-requests/configuring-issue-templates-for-your-repository)
- [Creating a pull request template](https://docs.github.com/en/communities/using-templates-to-encourage-useful-issues-and-pull-requests/creating-a-pull-request-template-for-your-repository)
- [Configuring private vulnerability reporting](https://docs.github.com/en/code-security/how-tos/report-and-fix-vulnerabilities/configure-vulnerability-reporting/configuring-private-vulnerability-reporting-for-a-repository)
- [About secret scanning](https://docs.github.com/en/code-security/secret-scanning/introduction/about-secret-scanning)
- [About push protection](https://docs.github.com/en/code-security/secret-scanning/introduction/about-push-protection)
- [Supported secret scanning patterns](https://docs.github.com/en/code-security/secret-scanning/introduction/supported-secret-scanning-patterns)
- [Excluding folders and files from secret scanning](https://docs.github.com/en/code-security/secret-scanning/using-advanced-secret-scanning-and-push-protection-features/excluding-folders-and-files-from-secret-scanning)
- [Setting your commit email address](https://docs.github.com/en/account-and-profile/how-tos/email-preferences/setting-your-commit-email-address)
- [Email addresses reference](https://docs.github.com/en/account-and-profile/reference/email-addresses-reference)
- [Blocking command line pushes that expose your email](https://docs.github.com/en/account-and-profile/how-tos/email-preferences/blocking-command-line-pushes-that-expose-your-personal-email-address)
- [Removing sensitive data from a repository](https://docs.github.com/en/authentication/keeping-your-account-and-data-secure/removing-sensitive-data-from-a-repository)
- [Transferring an issue](https://docs.github.com/en/issues/tracking-your-work-with-issues/administering-issues/transferring-an-issue-to-another-repository)
- [Creating a commit with multiple authors](https://docs.github.com/en/pull-requests/committing-changes-to-your-project/creating-and-editing-commits/creating-a-commit-with-multiple-authors)
- [Setting repository visibility](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/setting-repository-visibility)
- [Managing the automatic deletion of branches](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/configuring-pull-request-merges/managing-the-automatic-deletion-of-branches)
- [About rulesets](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/about-rulesets)
- [Available rules for rulesets](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-rulesets/available-rules-for-rulesets)
- [About protected branches](https://docs.github.com/en/repositories/configuring-branches-and-merges-in-your-repository/managing-protected-branches/about-protected-branches)
- [Troubleshooting required status checks](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/collaborating-on-repositories-with-code-quality-features/troubleshooting-required-status-checks)
- [Approving a pull request with required reviews](https://docs.github.com/en/pull-requests/collaborating-with-pull-requests/reviewing-changes-in-pull-requests/approving-a-pull-request-with-required-reviews)
- [About commit signature verification](https://docs.github.com/en/authentication/managing-commit-signature-verification/about-commit-signature-verification)
- [Managing the commit signoff policy for your repository](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/managing-repository-settings/managing-the-commit-signoff-policy-for-your-repository)
- [Managing GitHub Actions settings for a repository](https://docs.github.com/en/repositories/managing-your-repositorys-settings-and-features/enabling-features-for-your-repository/managing-github-actions-settings-for-a-repository)
- [Approving workflow runs from forks](https://docs.github.com/en/actions/how-tos/manage-workflow-runs/approve-runs-from-forks)
- [Events that trigger workflows](https://docs.github.com/en/actions/reference/workflows-and-actions/events-that-trigger-workflows)
- [Secure use reference](https://docs.github.com/en/actions/reference/security/secure-use)
- [Workflow dependency lockfiles](https://docs.github.com/en/actions/concepts/security/workflow-dependency-lockfiles)
- [Lockfiles GA changelog, 2026-10-28](https://blog.github.com/changelog/2026-10-28-github-actions-workflow-lockfiles-are-generally-available/)
- [Dependency caching](https://docs.github.com/en/actions/reference/workflows-and-actions/dependency-caching)
- [GitHub Actions billing](https://docs.github.com/en/billing/concepts/product-billing/github-actions)
- [Managing environments](https://docs.github.com/en/actions/how-tos/deploy/configure-and-manage-deployments/manage-environments)
- [Using artifact attestations](https://docs.github.com/en/actions/how-tos/secure-your-work/use-artifact-attestations/use-artifact-attestations)
- [Artifact attestations](https://docs.github.com/en/actions/concepts/security/artifact-attestations)
- [Immutable releases](https://docs.github.com/en/code-security/concepts/supply-chain-security/immutable-releases)
- [About releases](https://docs.github.com/en/repositories/releasing-projects-on-github/about-releases)
- [Linking to releases](https://docs.github.com/en/repositories/releasing-projects-on-github/linking-to-releases)
- [Dependabot supported ecosystems](https://docs.github.com/en/code-security/dependabot/ecosystems-supported-by-dependabot/supported-ecosystems-and-repositories)
- [Dependabot options reference](https://docs.github.com/en/code-security/dependabot/working-with-dependabot/dependabot-options-reference)
- [About code scanning with CodeQL](https://docs.github.com/en/code-security/code-scanning/introduction-to-code-scanning/about-code-scanning-with-codeql)
- [GitHub Terms of Service](https://docs.github.com/en/site-policy/github-terms/github-terms-of-service)
- [Behind GitHub's new authentication token formats](https://blog.github.com/engineering/platform-security/behind-githubs-new-authentication-token-formats/)

**Actions and tools**
- [actions/checkout](https://github.com/actions/checkout)
- [actions/attest-build-provenance](https://github.com/actions/attest-build-provenance)
- [Swatinem/rust-cache](https://github.com/Swatinem/rust-cache)
- [tauri-apps/tauri-action](https://github.com/tauri-apps/tauri-action)
- [ossf/scorecard-action](https://github.com/ossf/scorecard-action)
- [Scorecard checks](https://github.com/ossf/scorecard/blob/main/docs/checks.md)
- [zizmor](https://docs.zizmor.sh/), [zizmor audits](https://docs.zizmor.sh/audits/)
- [cargo-deny](https://embarkstudios.github.io/cargo-deny/), [cargo-deny licences config](https://embarkstudios.github.io/cargo-deny/checks/licenses/cfg.html)
- [cargo-about](https://github.com/EmbarkStudios/cargo-about)
- [pnpm licenses](https://pnpm.io/cli/licenses)
- [DCO app](https://github.com/apps/dco)

**Tauri**
- [Updater plugin](https://v2.tauri.app/plugin/updater/)
- [macOS signing](https://v2.tauri.app/distribute/sign/macos/)
- [Windows signing](https://v2.tauri.app/distribute/sign/windows/)
- [GitHub pipeline](https://v2.tauri.app/distribute/pipelines/github/)
- [Security](https://v2.tauri.app/security/)

**Rust, licences and contribution terms**
- [Rust API guidelines: necessities (C-PERMISSIVE)](https://rust-lang.github.io/api-guidelines/necessities.html)
- [Cargo manifest reference](https://doc.rust-lang.org/cargo/reference/manifest.html)
- [choosealicense.com licences](https://choosealicense.com/licenses/), [MIT](https://choosealicense.com/licenses/mit/)
- [Apache License 2.0](https://www.apache.org/licenses/LICENSE-2.0)
- [MPL 2.0](https://www.mozilla.org/en-US/MPL/2.0/)
- [SIL Open Font License 1.1](https://openfontlicense.org/open-font-license-official-text/)
- [SPDX: handling licence info](https://spdx.dev/learn/handling-license-info/)
- [REUSE FAQ](https://reuse.software/faq/)
- [Developer Certificate of Origin](https://developercertificate.org/)
- [Contributor Covenant 3.0](https://www.contributor-covenant.org/version/3/0/code_of_conduct/)
- [opensource.guide: legal](https://opensource.guide/legal/), [starting a project](https://opensource.guide/starting-a-project/)
- [US Copyright Office, Copyright and AI Part 2 (Jan 2025)](https://www.copyright.gov/ai/Copyright-and-Artificial-Intelligence-Part-2-Copyrightability-Report.pdf)

**Agent instruction files and other references**
- [AGENTS.md](https://agents.md/)
- [Claude Code: memory and AGENTS.md](https://code.claude.com/docs/en/memory)
- [gitmailmap](https://git-scm.com/docs/gitmailmap)
- [RFC 2606](https://www.rfc-editor.org/rfc/rfc2606.html)

**Repositories** (see the table in §8 for commits): [tauri-apps/tauri](https://github.com/tauri-apps/tauri/tree/4fcccafa583f080b1412bc6ca169770cbc8ba7af), [zed-industries/zed](https://github.com/zed-industries/zed/tree/344bcda06a42124147911e689684d48a8853ef6b), [spacedriveapp/spacedrive](https://github.com/spacedriveapp/spacedrive/tree/7638d9e3cea1a2fb5ecc5cda426c149eb0a06f30), [clash-verge-rev/clash-verge-rev](https://github.com/clash-verge-rev/clash-verge-rev/tree/c6ef67718ee888551df8aa5176c3f4849883f35a), [tw93/Pake](https://github.com/tw93/Pake/tree/af2f422ad8a5b8d936d1c919e564e5d98c94b426), [farion1231/cc-switch](https://github.com/farion1231/cc-switch/tree/def5f2a05fc67410371060d0b4c61f3fa4894f72).
