#!/usr/bin/env bash
# Preflight: checks that this machine has what iskillo's build and tests need,
# and says what's missing, with a command to fix each miss; then runs the
# quick checks CI runs that need no build. It changes nothing in the
# repository or your home: it installs nothing (not even the toolchain rustup
# would fetch when rustc runs, nor pnpm or packages before a pnpm script),
# starts no server, and writes only the checks' own scratch folders under the
# temp folder, which they remove. For a credential it says only whether it's
# there, never its value.
#
# Linux and macOS, in bash (3.2 or newer, as macOS ships). Windows isn't
# covered yet; CI still builds and tests there.
#
#   scripts/preflight.sh               every check
#   scripts/preflight.sh --only rust   required checks for the Rust build only
#   scripts/preflight.sh --only ui     required checks for the UI (app/ui) only,
#                                      and pnpm lint
#   scripts/preflight.sh --only repo   the repository's own checks only (a
#                                      check that can't run fails it)
#
# Required (✗, exit 1 if any fails):
#   rust: a stable Rust toolchain with clippy and rustfmt; a C compiler and
#         linker; on Linux, the Tauri system packages CI installs, checked with
#         pkg-config (libxdo-dev has no pkg-config file: its header is checked).
#   ui:   Node 24 (as CI); pnpm at app/ui/package.json's packageManager;
#         app/ui/node_modules installed from pnpm-lock.yaml; Playwright's
#         Chromium (asked of `pnpm exec playwright`, so PLAYWRIGHT_BROWSERS_PATH
#         counts).
# Checks (✗, exit 1 if any fails; ⚠ and skipped when its tool is missing,
# or ✗ "couldn't run" with --only repo),
# the same commands as ci.yml's steps of the same names:
#   ui:   Lint: pnpm lint (eslint.config.js), without pnpm installing first.
#   repo: Agent docs: scripts/check-agents-docs.sh; Git hooks:
#         sh scripts/test-githooks.sh (in a scratch repository); Agent hook
#         tests: node --test .claude/hooks/*.test.mjs (needs rustfmt).
# Recommended (⚠, exit 0), always run: gh signed in; cargo-deny and
# cargo-about; free memory; free disk; port 5173 free; git user.email a GitHub
# noreply address; core.hooksPath set to .githooks once that folder exists.
#
# Install commands are in docs/agents/handoff.md ("Setting up a fresh
# machine"). No colour when the output isn't a terminal or NO_COLOR is set.

set -u
# rustup 1.28.1 and newer install a missing toolchain when rustc or cargo runs;
# this stops that. Older rustup ignores it: see rust_installed.
export RUSTUP_AUTO_INSTALL=0

root=$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)
ui="$root/app/ui"

# What CI uses (.github/workflows/ci.yml). Keep these in step with it.
node_major=24
# pkg-config module and the Debian/Ubuntu package that ships it.
tauri_modules="webkit2gtk-4.1:libwebkit2gtk-4.1-dev openssl:libssl-dev ayatana-appindicator3-0.1:libayatana-appindicator3-dev librsvg-2.0:librsvg2-dev"
# Edition 2024 (Cargo.toml) needs Rust 1.85 or newer.
rust_minor_min=85
# Below these, warn. A worktree's target/ takes about 3-4 GB.
disk_gb_min=10
memory_gb_min=8

usage() {
  cat <<'EOF'
Usage: scripts/preflight.sh [--only rust|ui|repo]
  (no option)   every check
  --only rust   required checks for the Rust build only
  --only ui     required checks for the UI (app/ui) only, and pnpm lint
  --only repo   the repository's own checks only (agent docs, git hooks'
                and Claude Code hooks' tests)
Recommended checks always run. Exit 1 if a required check or a CI check fails.
EOF
}

only=""
while [ $# -gt 0 ]; do
  case "$1" in
    --only)
      [ $# -ge 2 ] || { usage >&2; exit 2; }
      case "$2" in rust | ui | repo) only="$2" ;; *) usage >&2; exit 2 ;; esac
      shift 2
      ;;
    -h | --help) usage; exit 0 ;;
    *) usage >&2; exit 2 ;;
  esac
done

if [ -t 1 ] && [ -z "${NO_COLOR:-}" ] && [ "${TERM:-}" != dumb ]; then
  green=$(printf '\033[32m') yellow=$(printf '\033[33m') red=$(printf '\033[31m')
  dim=$(printf '\033[2m') reset=$(printf '\033[0m')
else
  green="" yellow="" red="" dim="" reset=""
fi

failures=0
warnings=0
skipped=0

# Each takes a line, then any fix lines.
ok() { printf '%s✓%s %s\n' "$green" "$reset" "$1"; }
fixes() {
  while [ $# -gt 0 ]; do printf '    %s%s%s\n' "$dim" "$1" "$reset"; shift; done
}
fail() {
  failures=$((failures + 1))
  printf '%s✗%s %s\n' "$red" "$reset" "$1"
  shift
  fixes ${1+"$@"}
}
warn() {
  warnings=$((warnings + 1))
  printf '%s⚠%s %s\n' "$yellow" "$reset" "$1"
  shift
  fixes ${1+"$@"}
}

has() { command -v "$1" >/dev/null 2>&1; }
os=$(uname -s)

# Whether the toolchain rustup would run here is installed, asked without
# running it: rustup before 1.28 installs a missing one when rustc or cargo
# runs, whatever RUSTUP_AUTO_INSTALL says. No rustup: nothing to ask.
rust_installed() {
  has rustup || return 0
  local list
  list=$(cd "$root" && rustup toolchain list 2>/dev/null) || return 1
  case "${RUSTUP_TOOLCHAIN:-}" in
    */*) return 0 ;; # a toolchain folder: never installed by rustup
    ?*) printf '%s\n' "$list" | awk -v t="$RUSTUP_TOOLCHAIN" 'index($0, t) == 1 { found = 1 } END { exit !found }' ;;
    *) printf '%s\n' "$list" | grep -Eq '\((.*, )?(active|default|override)' ;;
  esac
}
if rust_installed; then rust_ready=1; else rust_ready=0; fi

# --- Required: Rust -------------------------------------------------------

check_rust() {
  local install="rustup toolchain install stable --component clippy,rustfmt && rustup default stable"
  if ! has rustc || ! has cargo; then
    fail "Rust: no rustc or cargo on PATH" \
      "install rustup (https://rustup.rs), then: $install"
    return
  fi
  if [ "$rust_ready" = 0 ]; then
    fail "Rust: the toolchain rustup would use here isn't installed" "$install"
    return
  fi
  local line version
  if ! line=$(cd "$root" && rustc --version 2>/dev/null) || [ -z "$line" ]; then
    fail "Rust: rustc doesn't run here (no toolchain installed?)" "$install"
    return
  fi
  version=$(printf '%s\n' "$line" | awk '{ print $2 }')
  case "$version" in
    *-*)
      fail "Rust $version isn't a stable release" "$install"
      return
      ;;
  esac
  local minor
  minor=$(printf '%s\n' "$version" | awk -F. '{ print $2 + 0 }')
  if [ "${version%%.*}" = 1 ] && [ "$minor" -lt "$rust_minor_min" ]; then
    fail "Rust $version is older than 1.$rust_minor_min (edition 2024)" "rustup update stable"
    return
  fi
  local missing=""
  (cd "$root" && cargo clippy --version) >/dev/null 2>&1 || missing="$missing clippy"
  (cd "$root" && cargo fmt --version) >/dev/null 2>&1 || missing="$missing rustfmt"
  if [ -n "$missing" ]; then
    fail "Rust $version: missing$missing" "rustup component add$missing"
  else
    ok "Rust $version (stable) with clippy and rustfmt"
  fi
}

check_c_toolchain() {
  if [ "$os" = Darwin ]; then
    if xcode-select -p >/dev/null 2>&1; then
      ok "Xcode Command Line Tools"
    else
      fail "Xcode Command Line Tools aren't installed (Rust needs the linker)" "xcode-select --install"
    fi
  elif has cc; then
    ok "C compiler and linker (cc)"
  else
    fail "No C compiler or linker (cc): Rust needs one to link" \
      "sudo apt-get install -y build-essential   # Debian/Ubuntu"
  fi
}

check_tauri_packages() {
  [ "$os" = Linux ] || return 0
  if ! has pkg-config; then
    fail "Tauri system packages: can't check them without pkg-config" \
      "sudo apt-get install -y pkg-config   # Debian/Ubuntu"
    return
  fi
  local missing="" pair module package
  for pair in $tauri_modules; do
    module=${pair%%:*}
    package=${pair#*:}
    pkg-config --exists "$module" || missing="$missing $package"
  done
  # libxdo-dev ships no pkg-config file; look for its header.
  if has cc; then
    printf '#include <xdo.h>\n' | cc -E -x c - >/dev/null 2>&1 || missing="$missing libxdo-dev"
  elif [ ! -f /usr/include/xdo.h ] && [ ! -f /usr/local/include/xdo.h ]; then
    missing="$missing libxdo-dev"
  fi
  if [ -n "$missing" ]; then
    fail "Tauri system packages: missing$missing" \
      "sudo apt-get update && sudo apt-get install -y$missing" \
      "(Debian/Ubuntu names, as CI installs them; other systems: https://v2.tauri.app/start/prerequisites/)"
  else
    ok "Tauri system packages (WebKitGTK 4.1, OpenSSL, Ayatana AppIndicator, librsvg, libxdo)"
  fi
}

# --- Required: UI ---------------------------------------------------------

# pnpm without fetching or switching to another pnpm version, and without
# installing anything before it runs a command.
quiet_pnpm() {
  (cd "$ui" &&
    COREPACK_ENABLE_NETWORK=0 COREPACK_ENABLE_DOWNLOAD_PROMPT=0 \
      pnpm_config_pm_on_fail=ignore pnpm_config_verify_deps_before_run=false \
      npm_config_manage_package_manager_versions=false npm_config_verify_deps_before_run=false \
      pnpm "$@")
}

check_node() {
  if ! has node; then
    fail "Node: not on PATH (need Node $node_major, as CI)" \
      "nvm install $node_major   # or Node $node_major from https://nodejs.org"
    return
  fi
  local version
  version=$(node --version 2>/dev/null)
  case "$version" in
    "v$node_major".*) ok "Node $version" ;;
    *)
      fail "Node ${version:-?}: need Node $node_major, as CI" \
        "nvm install $node_major && nvm use $node_major   # or Node $node_major from https://nodejs.org"
      ;;
  esac
}

check_pnpm() {
  local want
  want=$(sed -n 's/.*"packageManager": *"pnpm@\([^"+]*\).*/\1/p' "$ui/package.json")
  if [ -z "$want" ]; then
    fail "pnpm: app/ui/package.json names no pnpm version in packageManager"
    return
  fi
  local install="npm install -g pnpm@$want   # or: corepack enable && corepack prepare pnpm@$want --activate"
  if ! has pnpm; then
    fail "pnpm: not on PATH (need $want)" "$install"
    return
  fi
  local version
  version=$(quiet_pnpm --version 2>/dev/null)
  if [ "$version" = "$want" ]; then
    ok "pnpm $version"
  else
    fail "pnpm ${version:-?}: need $want (app/ui/package.json packageManager)" "$install" \
      "(a global pnpm 10 or 11 may switch to $want by itself in app/ui; this check is strict on purpose and asks the pnpm on PATH as it is)"
  fi
}

# The lockfile pnpm last installed from is node_modules/.pnpm/lock.yaml: a
# copy of pnpm-lock.yaml's last document (the first one, when there are two,
# pins pnpm itself).
check_node_modules() {
  local fix="cd app/ui && pnpm install --frozen-lockfile"
  local installed="$ui/node_modules/.pnpm/lock.yaml"
  if [ ! -f "$installed" ]; then
    fail "app/ui/node_modules isn't installed" "$fix"
    return
  fi
  if awk '$0 == "---" { text = ""; next } { text = text $0 "\n" } END { printf "%s", text }' \
    "$ui/pnpm-lock.yaml" | cmp -s - "$installed"; then
    ok "app/ui/node_modules matches pnpm-lock.yaml"
  else
    fail "app/ui/node_modules doesn't match pnpm-lock.yaml" "$fix"
  fi
}

check_playwright() {
  local fix="cd app/ui && pnpm exec playwright install --with-deps chromium"
  if ! has pnpm || ! has node; then
    fail "Playwright's Chromium: can't check it without Node and pnpm" \
      "install them (above), then: $fix"
    return
  fi
  if [ ! -e "$ui/node_modules/.bin/playwright" ]; then
    fail "Playwright's Chromium: can't check it before app/ui/node_modules is installed" \
      "cd app/ui && pnpm install --frozen-lockfile && pnpm exec playwright install --with-deps chromium"
    return
  fi
  local out
  if ! out=$(quiet_pnpm exec playwright install --dry-run chromium 2>/dev/null); then
    fail "Playwright's Chromium: \`pnpm exec playwright\` didn't run" "$fix"
    return
  fi
  local dirs missing="" dir first=""
  dirs=$(printf '%s\n' "$out" | sed -n 's/^ *Install location: *//p')
  if [ -z "$dirs" ]; then
    fail "Playwright's Chromium: \`pnpm exec playwright\` named no install folder" "$fix"
    return
  fi
  while IFS= read -r dir; do
    [ -n "$first" ] || first=$dir
    [ -f "$dir/INSTALLATION_COMPLETE" ] || missing="$missing ${dir##*/}"
  done <<EOF
$dirs
EOF
  if [ -n "$missing" ]; then
    fail "Playwright's Chromium: not installed:$missing" "$fix"
  else
    ok "Playwright's Chromium, in ${first%/*}"
  fi
}

# --- Checks ---------------------------------------------------------------

# run_check <name> <fix> <command...>: runs the command from the repository
# root; on failure prints the last lines of its output.
run_check() {
  local name=$1 fix=$2 out status
  shift 2
  out=$(cd "$root" && "$@" 2>&1)
  status=$?
  if [ "$status" = 0 ]; then
    ok "$name"
    return
  fi
  fail "$name failed (exit $status); its last lines:" "$fix"
  printf '%s\n' "$out" | tail -n 15 | sed "s/^/    $dim|$reset /"
}

# A CI check whose tool is missing. With --only repo, which runs no required
# check that would already have failed for that tool, it fails the run.
skip() {
  skipped=$((skipped + 1))
  if [ "$only" = repo ]; then
    fail "$1: couldn't run, $2"
  else
    warn "$1: skipped, $2"
  fi
}

check_agents_docs() {
  run_check "Agent docs (scripts/check-agents-docs.sh)" "scripts/check-agents-docs.sh   # says what's missing" \
    bash scripts/check-agents-docs.sh
}

check_githooks() {
  if ! has git; then skip "Git hooks' tests" "git isn't on PATH"; return; fi
  run_check "Git hooks' tests (sh scripts/test-githooks.sh)" "sh scripts/test-githooks.sh   # names each failing case" \
    sh scripts/test-githooks.sh
}

check_claude_hooks() {
  if ! has node; then skip "Claude Code hooks' tests" "node isn't on PATH"; return; fi
  if ! has git; then skip "Claude Code hooks' tests" "git isn't on PATH"; return; fi
  # The format and Stop hooks' tests run rustfmt.
  if [ "$rust_ready" = 0 ] || ! (cd "$root" && rustfmt --version) >/dev/null 2>&1; then
    skip "Claude Code hooks' tests" "they need rustfmt (the Rust checks above say how to install it)"
    return
  fi
  run_check "Claude Code hooks' tests (node --test .claude/hooks/*.test.mjs)" "node --test .claude/hooks/*.test.mjs   # names each failing case" \
    node --test "$root"/.claude/hooks/*.test.mjs
}

check_lint() {
  if ! has node || ! has pnpm; then skip "pnpm lint" "it needs Node and pnpm (above)"; return; fi
  if [ ! -f "$ui/node_modules/.pnpm/lock.yaml" ] || [ ! -e "$ui/node_modules/.bin/eslint" ]; then
    skip "pnpm lint" "app/ui/node_modules isn't installed (cd app/ui && pnpm install --frozen-lockfile)"
    return
  fi
  run_check "pnpm lint (app/ui/eslint.config.js)" "cd app/ui && pnpm lint   # names each file and rule" \
    quiet_pnpm lint
}

# --- Recommended ----------------------------------------------------------

check_gh() {
  if ! has gh; then
    warn "gh isn't installed: issues, pull requests and CI logs go through it" \
      "install it (https://cli.github.com), then: gh auth login"
  elif GH_PROMPT_DISABLED=1 GH_NO_UPDATE_NOTIFIER=1 gh auth status >/dev/null 2>&1; then
    ok "gh is signed in"
  # Where a proxy fills the token in on the way (remote sessions), gh auth
  # status calls it invalid while requests work: /user answers only when
  # signed in.
  elif GH_PROMPT_DISABLED=1 GH_NO_UPDATE_NOTIFIER=1 gh api user --silent >/dev/null 2>&1; then
    ok "gh is signed in (its requests work, though gh auth status doesn't accept the token)"
  else
    warn "gh isn't signed in: issues, pull requests and CI logs go through it" "gh auth login"
  fi
}

check_cargo_tool() {
  local tool=$1 why=$2
  if [ "$rust_ready" = 0 ]; then
    warn "cargo-$tool: can't check it without an installed Rust toolchain" "cargo install --locked cargo-$tool"
  elif has cargo && cargo "$tool" --version >/dev/null 2>&1; then
    ok "cargo-$tool"
  else
    warn "cargo-$tool isn't installed ($why)" "cargo install --locked cargo-$tool"
  fi
}

# Prints "available total" in whole GB, or nothing.
memory_gb() {
  if [ "$os" = Linux ] && [ -r /proc/meminfo ]; then
    local avail total limit used
    avail=$(awk '/^MemAvailable:/ { print $2 * 1024 }' /proc/meminfo)
    total=$(awk '/^MemTotal:/ { print $2 * 1024 }' /proc/meminfo)
    [ -n "$avail" ] && [ -n "$total" ] || return 0
    # A container can be held to less than the machine has.
    if [ -r /sys/fs/cgroup/memory.max ] && [ -r /sys/fs/cgroup/memory.current ]; then
      limit=$(cat /sys/fs/cgroup/memory.max)
      used=$(cat /sys/fs/cgroup/memory.current)
      case "$limit$used" in
        *[!0-9]*) ;;
        *)
          [ "$limit" -lt "$total" ] && total=$limit
          [ $((limit - used)) -lt "$avail" ] && avail=$((limit - used))
          ;;
      esac
    fi
    echo "$((avail / 1073741824)) $((total / 1073741824))"
  elif [ "$os" = Darwin ]; then
    local total page free
    total=$(sysctl -n hw.memsize 2>/dev/null) || return
    page=$(sysctl -n hw.pagesize 2>/dev/null) || return
    free=$(vm_stat 2>/dev/null | awk '/^Pages (free|inactive|speculative):/ { gsub(/\./, "", $NF); n += $NF } END { print n + 0 }')
    echo "$((free * page / 1073741824)) $((total / 1073741824))"
  fi
}

check_memory() {
  local mem avail total jobs
  mem=$(memory_gb)
  jobs=${CARGO_BUILD_JOBS:-not set}
  if [ -z "$mem" ]; then
    warn "Memory: couldn't tell how much is free" \
      "with several builds at once, set CARGO_BUILD_JOBS (about 2 per build on a 31 GB machine)"
    return
  fi
  avail=${mem% *}
  total=${mem#* }
  local others=0
  if has pgrep; then others=$(pgrep -x rustc 2>/dev/null | wc -l | tr -d ' '); fi
  if [ "$avail" -lt "$memory_gb_min" ]; then
    warn "Memory: $avail GB free of $total GB (CARGO_BUILD_JOBS $jobs); a workspace build can run out" \
      "export CARGO_BUILD_JOBS=2   # about 2 per build on a 31 GB machine (docs/agents/handoff.md)"
  elif [ "$others" -gt 0 ] && [ -z "${CARGO_BUILD_JOBS:-}" ]; then
    warn "Memory: $avail GB free of $total GB, and other Rust builds are running with CARGO_BUILD_JOBS not set" \
      "export CARGO_BUILD_JOBS=2   # about 2 per build on a 31 GB machine (docs/agents/handoff.md)"
  else
    ok "Memory: $avail GB free of $total GB (CARGO_BUILD_JOBS $jobs)"
  fi
}

check_disk() {
  local target=${CARGO_TARGET_DIR:-$root/target} place
  place=$target
  while [ ! -d "$place" ] && [ "$place" != / ]; do place=$(dirname "$place"); done
  local kb
  kb=$(df -Pk "$place" 2>/dev/null | awk 'NR == 2 { print $4 }')
  case "$kb" in
    '' | *[!0-9]*)
      warn "Disk: couldn't tell how much is free where target/ goes"
      return
      ;;
  esac
  local gb=$((kb / 1048576))
  # Target dirs here: each worktree's target/, and CARGO_TARGET_DIR, each
  # counted once by its real path.
  local candidates path real seen="|" built=0
  candidates=$(git -C "$root" worktree list --porcelain 2>/dev/null | sed -n 's/^worktree //p')
  [ -n "$candidates" ] || candidates=$root
  candidates=$(printf '%s\n' "$candidates" | sed 's|$|/target|')
  [ -n "${CARGO_TARGET_DIR:-}" ] && candidates="$candidates
$CARGO_TARGET_DIR"
  while IFS= read -r path; do
    [ -n "$path" ] && [ -d "$path" ] || continue
    real=$(cd "$path" && pwd -P) || continue
    case "$seen" in *"|$real|"*) continue ;; esac
    seen="$seen$real|"
    built=$((built + 1))
  done <<EOF
$candidates
EOF
  local summary="Disk: $gb GB free where target/ goes, $built target dir(s) here at about 3-4 GB each (on some remote machines df overstates what's free: each session's allowance is fixed)"
  if [ "$gb" -lt "$disk_gb_min" ] || [ "$built" -ge 2 ]; then
    warn "$summary" \
      "export CARGO_TARGET_DIR=<this worktree>/target   # one target dir per worktree, on a disk with room" \
      "export CARGO_PROFILE_DEV_DEBUG=0 CARGO_INCREMENTAL=0   # smaller target dirs when space is tight" \
      "rm -rf <finished worktree>/target   # delete the target dirs of finished worktrees"
  else
    ok "$summary"
  fi
}

# Bash connects to the port; nothing is sent. Vite's port is strict
# (app/ui/vite.config.ts), so a taken port stops `pnpm dev` and `pnpm tauri dev`.
check_port() {
  if (exec 3<>/dev/tcp/127.0.0.1/5173) 2>/dev/null || (exec 3<>/dev/tcp/::1/5173) 2>/dev/null; then
    warn "Port 5173 is in use: pnpm dev and pnpm tauri dev need it" \
      "ss -ltnp 'sport = :5173'   # or: lsof -nP -iTCP:5173 -sTCP:LISTEN; see what holds it, stop it only if you started it"
  else
    ok "Port 5173 is free"
  fi
}

check_git_identity() {
  local email
  email=$(git -C "$root" config user.email 2>/dev/null)
  local fix="git config user.email <id>+<username>@users.noreply.github.com   # from https://github.com/settings/emails"
  case "$email" in
    '') warn "git user.email isn't set (commits use a GitHub noreply address)" "$fix" ;;
    *@users.noreply.github.com) ok "git user.email is a GitHub noreply address" ;;
    *) warn "git user.email isn't a GitHub noreply address (never commit a personal address)" "$fix" ;;
  esac
}

check_hooks_path() {
  [ -d "$root/.githooks" ] || return 0
  if [ "$(git -C "$root" config core.hooksPath 2>/dev/null)" = .githooks ]; then
    ok "git core.hooksPath is .githooks"
  else
    warn "git core.hooksPath isn't .githooks, so the repository's hooks don't run (a Claude Code session's SessionStart hook sets it, #121)" \
      "git config core.hooksPath .githooks"
  fi
}

# --- Run ------------------------------------------------------------------

if [ "$only" != repo ]; then
  echo "Required"
fi
if [ -z "$only" ] || [ "$only" = rust ]; then
  check_rust
  check_c_toolchain
  check_tauri_packages
fi
if [ -z "$only" ] || [ "$only" = ui ]; then
  check_node
  check_pnpm
  check_node_modules
  check_playwright
fi

if [ "$only" != rust ]; then
  [ "$only" = repo ] || echo
  echo "Checks (the commands CI runs)"
fi
if [ -z "$only" ] || [ "$only" = ui ]; then
  check_lint
fi
if [ -z "$only" ] || [ "$only" = repo ]; then
  check_agents_docs
  check_githooks
  check_claude_hooks
fi

echo
echo "Recommended"
check_gh
check_cargo_tool deny "CI runs cargo deny check"
check_cargo_tool about "scripts/third-party-notices.sh needs it"
check_memory
check_disk
check_port
check_git_identity
check_hooks_path

echo
if [ "$failures" -gt 0 ]; then
  echo "$failures check(s) failed or couldn't run, $warnings warning(s). Install commands: docs/agents/handoff.md."
  exit 1
fi
if [ "$skipped" -gt 0 ]; then
  echo "Every required check passed, but $skipped CI check(s) couldn't run, $warnings warning(s)."
  exit 0
fi
echo "Every required check and CI check passed, $warnings warning(s)."
