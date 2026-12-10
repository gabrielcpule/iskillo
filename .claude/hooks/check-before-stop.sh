#!/bin/sh
# Stop and SubagentStop: format, typecheck and fixture checks (#110). See README.md beside this file.
# shellcheck source=SCRIPTDIR/lib/node.sh
. "$(dirname "$0")/lib/node.sh"
run_node "$(dirname "$0")/check-before-stop.mjs" check-before-stop
