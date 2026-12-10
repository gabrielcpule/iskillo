#!/bin/sh
# PostToolUse on Edit|Write|MultiEdit: rustfmt the edited .rs file (#111). See README.md beside this file.
# shellcheck source=SCRIPTDIR/lib/node.sh
. "$(dirname "$0")/lib/node.sh"
run_node "$(dirname "$0")/format-file.mjs" format-file
