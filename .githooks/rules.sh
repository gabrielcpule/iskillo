# shellcheck shell=sh disable=SC2034 # its variables are for the hooks that source it
# What the iskillo git hooks look for, shared by pre-commit, commit-msg and
# pre-push (they source this file). Not a hook itself: git runs only files
# named after a hook. POSIX sh only, so it runs in Git for Windows' sh too.
#
# The Claude Code guard (.claude/hooks/guard.mjs) refuses the same session
# links and agent addresses at the command line; .claude/hooks/rules.test.mjs
# fails when one side changes alone, so change both together.

tab=$(printf '\t')

# A session link, as a pattern for one lower-cased line, in a form both awk
# and git's own --grep (with -i -E) read the same way:
#   - a Claude-Session trailer: a line starting `Claude-Session:` (spaces
#     allowed around the name);
#   - a link to a Claude Code session, claude.ai/code/session_<id>, anywhere.
# Prose about the rule ("no Claude-Session: lines mid-sentence", "the
# claude.ai/code/session link") matches neither.
SESSION_TRAILER="^[ $tab]*claude-session[ $tab]*:"
SESSION_LINK="claude[.]ai/code/session_"

# agent <address in lower case>: sets AGENT to which AI agent an address
# belongs to, and fails for any other address (no subshell, so pre-push can
# ask once per commit cheaply). These belong in a Co-Authored-By trailer,
# never in a commit's author or committer:
#   noreply@anthropic.com      Claude Code's trailer, "Co-Authored-By: <model>
#                              <noreply@anthropic.com>" (the attribution
#                              setting, code.claude.com/docs/en/settings-reference.md)
#   noreply@openai.com         Codex's trailer, "Co-authored-by: Codex
#                              <noreply@openai.com>" (openai/codex bd88bcf,
#                              codex-rs/ext/git-attribution/src/world_state.rs)
#   cursoragent@cursor.com     Cursor's Cloud Agents "author and commit as
#                              `Cursor Agent <cursoragent@cursor.com>`" on
#                              GitHub, and fall back to it on GitLab (Cloud
#                              Agent docs, "Commit author":
#                              docs.grok.com/build/agents-window/cloud-agent/security-network.md
#                              and .../integrations/gitlab.md)
#   198982749+copilot@users.noreply.github.com
#                              GitHub Copilot's coding agent, which commits as
#                              copilot-swe-agent[bot] with this address (no
#                              "[bot]" in it; GitHub's commit search shows
#                              it on that agent's commits)
#   <name>[bot]@users.noreply.github.com
#                              a GitHub App's identity (claude[bot],
#                              dependabot[bot], ...); a commit made on this
#                              computer is a person's.
agent() {
	case $1 in
	noreply@anthropic.com) AGENT="Claude Code's Co-Authored-By address" ;;
	noreply@openai.com) AGENT="Codex's Co-Authored-By address" ;;
	cursoragent@cursor.com) AGENT="Cursor's agent identity" ;;
	198982749+copilot@users.noreply.github.com) AGENT="GitHub Copilot's coding agent" ;;
	*'[bot]@users.noreply.github.com') AGENT="a GitHub App's identity" ;;
	*) return 1 ;;
	esac
}

NO_VERIFY="  A person who knows why can skip this hook with --no-verify."
