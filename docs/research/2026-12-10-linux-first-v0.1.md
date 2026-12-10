# Should v0.1 ship for Linux only?

Written 2026-12-10 for the maintainer, who is still unsure what iskillo will become or whether it has value to users. The question: drop macOS and Windows for the first release, focus on Linux, and bring the other two back once we're satisfied with what we deliver.

## Short answer

**Ship v0.1's installers for Linux only, but keep macOS and Windows in the code and in CI.** Treat it as a Linux-first release of a cross-platform app, not a Linux-only app.

- Removing macOS and Windows support from the code would cost work now and more work later. The code already runs and is tested on all three every time a batch is verified. CI is free for a public repo.
- What makes macOS and Windows expensive is **releasing and supporting** them, not building them:
  - the Apple Developer account and notarisation;
  - Windows signing (#99);
  - bugs that only show up on a real Mac or PC, such as #100;
  - answering users on systems the maintainer doesn't use.

  Those are exactly the costs worth deferring while the product question is open.
- The main risk is **reach**: most developers use Windows or macOS, so a Linux-only release reaches fewer people and gives a narrower signal about whether iskillo is valuable. That trade-off is the real decision, and it's covered below.

**One exception:** if the Apple Developer account is already paid for and its secrets are already in the `release` environment, macOS is nearly free to ship. The workflow (#39) already signs, notarises and checks it. In that case, consider Linux + macOS and defer only Windows.

## What each OS costs this project today

The figures come from this repository's own history and CI runs.

| | Linux | macOS | Windows |
|---|---|---|---|
| CI time per run (build + test) | 5–9 min | 4–8 min | 10–19 min |
| CI reliability | fine | macOS runners got no machine twice on 2026-12-08 ("capacity constraints", runs 48157647935, 48164681286) | fine |
| Platform-specific code | baseline | 3 `target_os = "macos"` points | 31 `cfg(windows)` / `cfg(not(windows))` points in 8 files: junctions, file renames other programs hold, read-only files |
| Bugs found only there | — | the timing allowance (#87) | every batch's first all-OS run so far: a real rename bug (batch 3), junction link text (batch 4), the data-folder snapshot (batch 5) |
| Signing for a release | none needed | Apple Developer account (99 USD a year) plus certificate, notarisation and six secrets | unsigned for v0.1; free or cheap options later (#99) |
| Known open issues that need that OS | #103 (runner image) | #100 (Dock-launched app may not find `claude`), #104 (DMG notarisation) | #99 (signing) |
| Can the maintainer check it by hand? | yes (daily driver) | needs a Mac | needs a PC |

What this shows:
- **Keeping the code cross-platform is cheap.** CI catches the platform bugs, which have all been test or edge-case problems found before any user saw them.
- **Shipping is not cheap.** Signing, notarisation and support need a person and a machine.

## Who we'd reach

| OS (developers, 2025) | Share |
|---|---|
| Windows | ~50% professional use |
| macOS | ~33% |
| Ubuntu | ~28% |

These figures come from the Stack Overflow Developer Survey 2025, reported by secondary sources; the official table wasn't checked here. Respondents can pick several, and WSL users count under Windows as well. No public data was found on which OS the users of Claude Code, Codex or OpenCode run. Assuming they lean towards macOS, as AI-tool users seem to, is a guess.

What this means for v0.1:
- A Linux-only release reaches roughly a quarter to a third of developers. Among people who use AI coding agents, it may be fewer.
- The usability study (#102) needs about three outside participants who use AI coding tools. With Linux-only, they must be Linux users. That's doable, but it narrows the pool and biases the feedback towards Linux power users.
- People on Windows who run their AI tools inside WSL can't use a Linux build to manage those tools from Windows. Whether they could run iskillo's Linux build inside WSL (through WSLg) is untested.

## The options

1. **Keep all three, as planned.** Most reach. Costs the Apple account and setup, macOS and Windows support from day one, and bugs the maintainer can't reproduce.
2. **Linux-first release, all-OS code and CI (recommended).**
   - Installers for Linux only (AppImage, .deb, .rpm).
   - CI keeps testing macOS and Windows on pull requests, `main` and `verify/**`, so nothing rots.
   - The release workflow keeps its macOS and Windows jobs, switched off.
   - Bringing them back later is a config change plus the signing setup.
3. **Linux plus unsigned "preview" builds for macOS and Windows.** More reach, but an unsigned Mac app is blocked by default and users must override it in System Settings. That's a poor first impression, and it brings support questions back. Not recommended.
4. **Drop macOS and Windows from the code and CI.** Saves some CI minutes, but deletes working, tested code. Re-adding it later means finding again the bugs CI already found. Not recommended.

## What changes if you pick option 2

- **`.github/workflows/release.yml`:** build Linux only. Keep the macOS and Windows matrix entries, switched off and commented with how to turn them back on. Drop the Apple secrets from the required list for now.
- **README:** "Linux for now; macOS and Windows are built and tested, and will ship once v0.1 has settled." Keep the Windows SmartScreen note for later.
- **`docs/agents/releasing.md` and #39:** update the acceptance criteria to say Linux installers for v0.1, with macOS signing deferred.
- **Updater:** `latest.json` lists only `linux-x86_64` for now. Adding platforms later needs no app change.
- **Issues:** label #99, #100 and #104 for after v0.1. #101 (realistic test runs) and #102 (usability study) run on Linux first.
- **CI:** keep it as it is.
  - Optional saving: run only Linux on pull requests and all three on `main` and `verify/**`. That makes the PR wait about 6 minutes instead of up to 19.
  - The cost is finding Windows problems one step later, at the batch's verify run, which is where they've been found so far anyway.
- **Keep:** the cross-platform code, its tests, and the existing Windows and macOS handling.

## When to bring macOS and Windows back

Suggested signals, any of which is enough:
- the usability round (#102) and the first users show iskillo is worth continuing;
- people ask for macOS or Windows in issues;
- someone who uses a Mac or a PC offers to test and report regularly.

Order: macOS first, since its signing path is already written and many AI-tool users are on Macs. Then Windows, signed through SignPath Foundation or another option in #99.

## What this report doesn't know

- The OS mix of iskillo's likely users. No data was found.
- Whether the Apple Developer account is already paid for and set up. If it is, the macOS cost drops to the support side.
- Whether iskillo's Linux build works under WSLg for Windows users who run their AI tools in WSL.

## Sources

- This repository: CI runs 48148171493, 48136543340 and 48164681286 (job durations); the git history (Windows and macOS fixes); `git grep` for platform `cfg` points on `batch/6`; open issues #99, #100, #103 and #104.
- [Stack Overflow Developer Survey 2025, technology section](https://survey.stackoverflow.co/2025/technology/). Figures as reported by [fosspost.org](https://fosspost.org/developer-os-preference-stack-overflow-survey/) and a [DEV Community summary](https://dev.to/nishilbhave/claude-code-installation-guide-every-platform-every-gotcha-3m6i); not checked against the official table.
- [Claude Code setup: supported systems](https://code.claude.com/docs/en/setup): macOS 13+, Windows 10 1809+ (native or WSL), Ubuntu 20.04+, Debian 10+.
