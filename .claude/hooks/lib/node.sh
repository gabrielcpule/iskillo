# shellcheck shell=sh
# Sourced by the hook scripts: runs a hook's Node script, or, when Node is
# missing, lets the action through and warns once per session.
#
# usage: run_node <script.mjs> <hook name>

run_node() {
  if command -v node >/dev/null 2>&1; then
    exec node "$1"
  fi
  input=$(cat)
  session=$(printf '%s' "$input" | sed -n 's/.*"session_id"[[:space:]]*:[[:space:]]*"\([A-Za-z0-9_.-]*\)".*/\1/p' | head -n 1)
  # The per-user, owner-only state folder the Node hooks use (lib/hook.mjs).
  # Without a usable one, warn every time rather than never.
  dir="${XDG_RUNTIME_DIR:-${TMPDIR:-/tmp}}/iskillo-claude-hooks-$(id -u)"
  marker="$dir/${session:-unknown-session}.no-node"
  warn=1
  mkdir -m 700 "$dir" 2>/dev/null
  # A real folder (find doesn't follow a link at "$dir") owned by us.
  if [ -n "$(find "$dir" -prune -type d -user "$(id -u)" 2>/dev/null)" ]; then
    chmod 700 "$dir" 2>/dev/null
    # noclobber: the marker is created exclusively, never through a link.
    if (set -C; : >"$marker") 2>/dev/null; then
      : # first time this session: warn
    elif [ -e "$marker" ] || [ -L "$marker" ]; then
      warn=0
    fi
  fi
  if [ "$warn" = 1 ]; then
    printf '{"systemMessage":"iskillo hooks: node was not found, so the %s hook did not run and the action went ahead. Install Node (the UI needs it too) to turn the hooks on."}\n' "$2"
  fi
  exit 0
}
