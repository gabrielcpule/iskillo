#!/bin/sh
# PreToolUse on Bash: the agent guard (#106). See README.md beside this file.
# shellcheck source=SCRIPTDIR/lib/node.sh
. "$(dirname "$0")/lib/node.sh"
run_node "$(dirname "$0")/guard.mjs" guard
