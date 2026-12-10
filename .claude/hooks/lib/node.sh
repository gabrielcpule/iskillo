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
  dir="${TMPDIR:-/tmp}/iskillo-claude-hooks"
  marker="$dir/${session:-unknown-session}.no-node"
  if [ ! -e "$marker" ]; then
    mkdir -p "$dir" 2>/dev/null && : >"$marker" 2>/dev/null
    printf '{"systemMessage":"iskillo hooks: node was not found, so the %s hook did not run and the action went ahead. Install Node (the UI needs it too) to turn the hooks on."}\n' "$2"
  fi
  exit 0
}
