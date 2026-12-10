#!/bin/sh
# SessionStart: turn on the git hooks and warn about an agent identity (#121). See README.md beside this file.
# shellcheck source=SCRIPTDIR/lib/node.sh
. "$(dirname "$0")/lib/node.sh"
run_node "$(dirname "$0")/session-start.mjs" session-start
