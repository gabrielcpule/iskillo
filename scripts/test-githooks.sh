#!/bin/sh
# Tests for the git hooks in .githooks: feeds each hook passing and failing
# input in a scratch repository with a scratch remote, never this one.
#
#   sh scripts/test-githooks.sh
#
# Commit messages and pre-push lines go to the hooks directly; commits,
# merges and pushes also go through git itself, with the hooks turned on as
# CONTRIBUTING.md says (`git config core.hooksPath .githooks`). Every
# refusal must say what to do instead and mention --no-verify.
#
# POSIX sh, like the hooks. CI runs it on every OS the test job runs on.

set -u

root=$(cd "$(dirname -- "$0")/.." && pwd)
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT INT TERM

# Nothing from this machine's git setup or the shell may decide a result.
HOME=$tmp/home
GIT_CONFIG_NOSYSTEM=1
export HOME GIT_CONFIG_NOSYSTEM
unset ISKILLO_COORDINATOR GIT_EDITOR GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE \
	GIT_AUTHOR_NAME GIT_AUTHOR_EMAIL GIT_AUTHOR_DATE \
	GIT_COMMITTER_NAME GIT_COMMITTER_EMAIL GIT_COMMITTER_DATE
mkdir "$HOME"

passed=0
failed=0
out=$tmp/out

fail() {
	failed=$((failed + 1))
	echo "FAIL: $1"
	sed 's/^/    | /' "$out"
}

# check ok|refused <what> <command...>: runs the command and checks its
# result. A refusal must also say what to do instead and name --no-verify.
check() {
	want=$1
	what=$2
	shift 2
	if "$@" >"$out" 2>&1; then got=ok; else got=refused; fi
	if [ "$got" != "$want" ]; then
		fail "$what: wanted $want, got $got"
	elif [ "$want" = refused ] && ! { grep -q 'Instead: ' "$out" && grep -q -- '--no-verify' "$out"; }; then
		fail "$what: the refusal doesn't say what to do instead and mention --no-verify"
	else
		passed=$((passed + 1))
	fi
}

# said <text> <what>: the last check's output contains the text.
said() {
	if grep -q -- "$1" "$out"; then passed=$((passed + 1)); else fail "$2: output lacks \"$1\""; fi
}

# quiet <what>: the last check printed nothing.
quiet() {
	if [ -s "$out" ]; then fail "$1: printed something"; else passed=$((passed + 1)); fi
}

# ---------------------------------------------------------------------------
# The hooks are there and executable.

for hook in commit-msg pre-commit pre-merge-commit pre-push; do
	if [ -f "$root/.githooks/$hook" ] && [ -x "$root/.githooks/$hook" ]; then
		passed=$((passed + 1))
	else
		: >"$out"
		fail ".githooks/$hook is missing or not executable"
	fi
done
# Committed as executable, so a fresh clone runs them (rules.sh is sourced,
# not run).
if git -C "$root" rev-parse --git-dir >/dev/null 2>&1; then
	git -C "$root" ls-files -s -- .githooks >"$tmp/modes"
	while read -r mode _ _ path; do
		: >"$out"
		case $path:$mode in
		.githooks/rules.sh:*) ;;
		*:100755) passed=$((passed + 1)) ;;
		*) fail "$path is committed as $mode, not 100755" ;;
		esac
	done <"$tmp/modes"
fi

# ---------------------------------------------------------------------------
# A scratch repository with the hooks turned on, and a scratch remote.

repo=$tmp/repo
git init -q -b main "$repo"
cd "$repo" || exit 1
cp -p -R "$root/.githooks" .githooks
git config core.hooksPath .githooks
git config user.name "A Person"
git config user.email "1234+a-person@users.noreply.github.com"
git config commit.gpgsign false

# msg <line>...: commit-msg as git runs it after an editor (GIT_EDITOR is
# whatever the person's is; unset here).
msg() {
	printf '%s\n' "$@" >"$tmp/msg"
	"$repo/.githooks/commit-msg" "$tmp/msg"
}

# msg_no_editor <line>...: commit-msg as git runs it for -m, -F and
# `git merge -m`, with GIT_EDITOR=: (git keeps every line then).
msg_no_editor() {
	printf '%s\n' "$@" >"$tmp/msg"
	GIT_EDITOR=: "$repo/.githooks/commit-msg" "$tmp/msg"
}

# An editor that writes the message given in $EDITOR_MESSAGE.
cat >"$tmp/editor" <<'EOF'
#!/bin/sh
printf '%s\n' "$EDITOR_MESSAGE" >"$1"
EOF
chmod +x "$tmp/editor"

# ---------------------------------------------------------------------------
# commit-msg

check ok "a plain message" msg "Add a thing" "" "Why it's needed."
quiet "a plain message"
check ok "a Co-Authored-By trailer" msg "Add a thing" "" "Co-Authored-By: Claude <noreply@anthropic.com>"
check ok "the trailer named in prose, mid-line" msg_no_editor "docs: say commits carry no \`Claude-Session:\` line"
check ok "the link named in prose, no session id" msg_no_editor "docs: the hooks refuse a claude.ai/code/session link"
check ok "after an editor, a link in a comment line" msg "Add a thing" "# https://claude.ai/code/session_01ABC"
check ok "after an editor, a link below the scissors line (git commit -v)" msg "Add a thing" \
	"# ------------------------ >8 ------------------------" \
	"+echo https://claude.ai/code/session_01ABC" "Claude-Session: x"
check refused "no editor, a link in a # line (git keeps it)" msg_no_editor "Add a thing" "# https://claude.ai/code/session_01ABC"
check refused "no editor, a trailer below a scissors line (git keeps it)" msg_no_editor "Add a thing" \
	"# ------------------------ >8 ------------------------" "Claude-Session: x"
git config commit.cleanup whitespace
check refused "after an editor, commit.cleanup whitespace keeps # lines" msg "Add a thing" "# https://claude.ai/code/session_01ABC"
git config commit.cleanup verbatim
check refused "after an editor, commit.cleanup verbatim keeps # lines" msg "Add a thing" "# https://claude.ai/code/session_01ABC"
git config commit.cleanup scissors
check refused "after an editor, commit.cleanup scissors keeps # lines" msg "Add a thing" "# https://claude.ai/code/session_01ABC"
check ok "after an editor, commit.cleanup scissors cuts at the scissors line" msg "Add a thing" \
	"# ------------------------ >8 ------------------------" "Claude-Session: x"
git config commit.cleanup strip
check ok "after an editor, commit.cleanup strip drops # lines" msg "Add a thing" "# https://claude.ai/code/session_01ABC"
git config --unset commit.cleanup
check refused "a session trailer" msg "Add a thing" "" "Co-Authored-By: Claude <noreply@anthropic.com>" \
	"Claude-Session: https://claude.ai/code/session_01ABC"
said "line 4: Claude-Session: https://claude.ai/code/session_01ABC" "a session trailer"
check refused "a session trailer in lower case, spaced" msg "Add a thing" "" "  claude-session : abc"
check refused "a session link in the body" msg "Add a thing" "" "See https://claude.ai/code/session_01ABC for how."
said "line 3:" "a session link in the body"
check refused "a session link in upper case" msg "Add a thing" "" "HTTPS://CLAUDE.AI/CODE/SESSION_01ABC"
printf 'Add a thing\r\n\r\nClaude-Session: x\r\n' >"$tmp/msg"
check refused "a session trailer with Windows line ends" .githooks/commit-msg "$tmp/msg"
git config core.commentChar ';'
check ok "a link in a comment line, core.commentChar ;" msg "Add a thing" "; https://claude.ai/code/session_01ABC"
check refused "a # line isn't a comment with core.commentChar ;" msg "Add a thing" "# https://claude.ai/code/session_01ABC"
git config core.commentChar auto
check ok "a link in a comment line, core.commentChar auto" msg "Add a thing" "; https://claude.ai/code/session_01ABC"
git config --unset core.commentChar

check ok "git commit, a good message" git commit -q --allow-empty -m "First" -m "Co-Authored-By: Claude <noreply@anthropic.com>"
quiet "git commit, a good message"
check refused "git commit, a session trailer" git commit -q --allow-empty -m "Second" -m "Claude-Session: https://claude.ai/code/session_01ABC"
check refused "git commit -m, a link in a # line" git commit -q --allow-empty -m "Second" -m "# Session: https://claude.ai/code/session_01ABC"
check refused "git commit -m, a trailer below a scissors line" git commit -q --allow-empty -m "Second" \
	-m "# ------------------------ >8 ------------------------" -m "Claude-Session: x"
printf 'Second\n\n# https://claude.ai/code/session_01ABC\n' >"$tmp/msg"
# shellcheck disable=SC2016 # $1 is for the inner sh
check refused "git commit -F -, a link in a # line" sh -c 'git commit -q --allow-empty -F - <"$1"' sh "$tmp/msg"
check ok "git commit with an editor, a link only in a comment line" \
	env GIT_EDITOR="$tmp/editor" EDITOR_MESSAGE="Edited
# https://claude.ai/code/session_01ABC" git commit -q --allow-empty
git log -1 --format=%B >"$out"
if grep -q claude.ai "$out"; then fail "the editor commit kept its comment line"; else passed=$((passed + 1)); fi
git reset -q --hard HEAD~1
check ok "git commit --no-verify, a session trailer" git commit -q --allow-empty --no-verify -m "Second" -m "Claude-Session: x"
git reset -q --hard HEAD~1

# ---------------------------------------------------------------------------
# pre-commit (and pre-merge-commit): the author and committer

check ok "the GitHub noreply address" git commit -q --allow-empty -m "Noreply"
quiet "the GitHub noreply address"
check ok "a person's own address only warns" git commit -q --allow-empty -m "Own" --author "A Person <a.person@mail.invalid>"
said "warning: the author address a.person@mail.invalid is not a GitHub noreply address" "a person's own address"
said "AGENTS.md" "a person's own address"
git config user.email "a.person@mail.invalid"
check ok "the same own address as author and committer warns once" git commit -q --allow-empty -m "Own again"
if [ "$(grep -c warning "$out")" = 1 ]; then passed=$((passed + 1)); else fail "warned more than once for one address"; fi
git config user.email "1234+a-person@users.noreply.github.com"

check refused "Claude Code's address as author" git commit -q --allow-empty -m "Agent" --author "Claude <noreply@anthropic.com>"
said "the author is noreply@anthropic.com" "Claude Code's address as author"
check refused "Claude Code's address in another letter case" \
	env GIT_AUTHOR_NAME=Claude GIT_AUTHOR_EMAIL=NoReply@Anthropic.COM git commit -q --allow-empty -m "Agent"
check refused "Codex's address as author" git commit -q --allow-empty -m "Agent" --author "Codex <noreply@openai.com>"
check refused "Cursor's agent as author" git commit -q --allow-empty -m "Agent" --author "Cursor Agent <cursoragent@cursor.com>"
check refused "GitHub Copilot's coding agent as author" git commit -q --allow-empty -m "Agent" \
	--author "copilot-swe-agent[bot] <198982749+Copilot@users.noreply.github.com>"
check refused "a GitHub App bot as author" git commit -q --allow-empty -m "Agent" \
	--author "claude[bot] <1+claude[bot]@users.noreply.github.com>"
check refused "Claude Code's address as committer" \
	env GIT_COMMITTER_NAME=Claude GIT_COMMITTER_EMAIL=noreply@anthropic.com git commit -q --allow-empty -m "Agent"
said "the committer is noreply@anthropic.com" "Claude Code's address as committer"
check refused "Claude Code's address from git config" \
	git -c user.email=noreply@anthropic.com commit -q --allow-empty -m "Agent"
check ok "a person's noreply address with a [bot] look-alike name" git commit -q --allow-empty -m "Look-alike" \
	--author "bot fan <99+botfan@users.noreply.github.com>"
check ok "git commit --no-verify, an agent as author" git commit -q --allow-empty --no-verify -m "Agent" \
	--author "Claude <noreply@anthropic.com>"
check refused "git commit --amend keeps an agent author" git commit -q --amend --allow-empty -m "Amended"
git reset -q --hard HEAD~1

# A merge commit runs pre-merge-commit (the author check) and commit-msg.
git checkout -q -b side
git commit -q --allow-empty -m "On side"
git checkout -q main
git commit -q --allow-empty -m "On main"
check refused "git merge, an agent as committer" \
	env GIT_COMMITTER_EMAIL=noreply@anthropic.com git merge -q --no-ff -m "Merge side" side
said "iskillo pre-merge-commit: refused" "git merge, an agent as committer"
git merge --abort 2>/dev/null
check refused "git merge, a session link in the message" git merge -q --no-ff -m "Merge side" -m "https://claude.ai/code/session_01ABC" side
git merge --abort 2>/dev/null
check refused "git merge -m, a link in a # line" git merge -q --no-ff -m "Merge side" -m "# https://claude.ai/code/session_01ABC" side
git merge --abort 2>/dev/null
check ok "git merge, a good merge" git merge -q --no-ff -m "Merge side" side
git log -1 --format=%s >"$out"
said "Merge side" "git merge made the merge commit"

# ---------------------------------------------------------------------------
# pre-push, given lines directly, with real commits:
#   base <- ahead (a fast-forward from base), base <- other (not one from ahead)

zero=0000000000000000000000000000000000000000
base=$(git rev-parse HEAD)
git commit -q --allow-empty -m "Ahead"
ahead=$(git rev-parse HEAD)
git checkout -q -b other "$base"
git commit -q --allow-empty -m "Other"
other=$(git rev-parse HEAD)
git checkout -q main
missing=1111111111111111111111111111111111111111

# push <stdin text>: pre-push as git runs it for a push to origin.
push() {
	printf '%s\n' "$@" | .githooks/pre-push origin "https://github.invalid/a/b.git"
}

check ok "nothing to push" push
check ok "a fast-forward of a ticket branch" push "refs/heads/t $ahead refs/heads/ticket/1-x $base"
quiet "a fast-forward of a ticket branch"
check ok "a new ticket branch" push "refs/heads/t $ahead refs/heads/ticket/1-x $zero"
check ok "deleting a ticket branch" push "(delete) $zero refs/heads/ticket/1-x $ahead"
check ok "a new tag" push "refs/tags/v1 $ahead refs/tags/v1 $zero"
check refused "a force push to a ticket branch" push "refs/heads/t $other refs/heads/ticket/1-x $ahead"
said "force push" "a force push to a ticket branch"
check refused "a remote commit that isn't here" push "refs/heads/t $ahead refs/heads/ticket/1-x $missing"
said "git fetch origin" "a remote commit that isn't here"
check refused "moving a tag" push "refs/tags/v1 $other refs/tags/v1 $ahead"

check refused "a fast-forward of main" push "refs/heads/main $ahead refs/heads/main $base"
check refused "a new main" push "refs/heads/main $ahead refs/heads/main $zero"
check refused "deleting main" push "(delete) $zero refs/heads/main $ahead"
check refused "main, as the coordinator" env ISKILLO_COORDINATOR=1 sh -c "printf '%s\n' 'refs/heads/main $ahead refs/heads/main $base' | .githooks/pre-push origin x"
check refused "deleting main, as the coordinator" env ISKILLO_COORDINATOR=1 sh -c "printf '%s\n' '(delete) $zero refs/heads/main $ahead' | .githooks/pre-push origin x"

for branch in integration/v0.1 batch/7 verify/batch-7; do
	check refused "a fast-forward of $branch" push "refs/heads/t $ahead refs/heads/$branch $base"
	said "ISKILLO_COORDINATOR=1" "a fast-forward of $branch"
	check refused "deleting $branch" push "(delete) $zero refs/heads/$branch $ahead"
	check refused "$branch, with ISKILLO_COORDINATOR=yes" \
		env ISKILLO_COORDINATOR=yes sh -c "printf '%s\n' 'refs/heads/t $ahead refs/heads/$branch $base' | .githooks/pre-push origin x"
	check ok "a fast-forward of $branch, as the coordinator" \
		env ISKILLO_COORDINATOR=1 sh -c "printf '%s\n' 'refs/heads/t $ahead refs/heads/$branch $base' | .githooks/pre-push origin x"
	check ok "a new $branch, as the coordinator" \
		env ISKILLO_COORDINATOR=1 sh -c "printf '%s\n' 'refs/heads/t $ahead refs/heads/$branch $zero' | .githooks/pre-push origin x"
	check ok "deleting $branch, as the coordinator" \
		env ISKILLO_COORDINATOR=1 sh -c "printf '%s\n' '(delete) $zero refs/heads/$branch $ahead' | .githooks/pre-push origin x"
	check refused "a force push to $branch, as the coordinator" \
		env ISKILLO_COORDINATOR=1 sh -c "printf '%s\n' 'refs/heads/t $other refs/heads/$branch $ahead' | .githooks/pre-push origin x"
done
check ok "a branch merely named like one, mainline" push "refs/heads/t $ahead refs/heads/mainline $base"
check ok "a branch merely ending in main, ticket/9-main" push "refs/heads/t $ahead refs/heads/ticket/9-main $base"
check refused "one bad line among good ones" push \
	"refs/heads/t $ahead refs/heads/ticket/1-x $base" \
	"refs/heads/main $ahead refs/heads/main $base"

# ---------------------------------------------------------------------------
# pre-push through git push, to a scratch remote

git init -q --bare -b main "$tmp/remote.git"
git remote add origin "$tmp/remote.git"
git checkout -q -b ticket/1-x main
check ok "git push of a new ticket branch" git push -q origin ticket/1-x
git commit -q --allow-empty -m "More"
check ok "git push of a fast-forward" git push -q origin ticket/1-x
check refused "git push to main" git push -q origin ticket/1-x:main
check refused "git push to verify/batch-1" git push -q origin ticket/1-x:verify/batch-1
check ok "git push to verify/batch-1, as the coordinator" env ISKILLO_COORDINATOR=1 git push -q origin ticket/1-x:verify/batch-1
git reset -q --hard HEAD~1
git commit -q --allow-empty -m "Rewritten"
check refused "git push --force over the remote's commits" git push -q --force origin ticket/1-x
check refused "git push --force-with-lease over the remote's commits" git push -q --force-with-lease origin ticket/1-x
check ok "git push --no-verify to main" git push -q --no-verify origin ticket/1-x:main
check ok "git push --delete of a ticket branch" git push -q origin --delete ticket/1-x
check refused "git push --delete of main" git push -q origin --delete main

# Someone else pushed a commit this clone never fetched.
git clone -q "$tmp/remote.git" "$tmp/other"
(
	cd "$tmp/other" || exit 1
	git config user.email "5678+someone@users.noreply.github.com"
	git config user.name "Someone"
	git checkout -q -b ticket/2-y
	git commit -q --allow-empty -m "Theirs"
	git push -q --no-verify origin ticket/2-y
)
git checkout -q -b ticket/2-y main
git commit -q --allow-empty -m "Ours"
check refused "git push --force over a commit never fetched" git push -q --force origin ticket/2-y
said "git fetch origin" "git push --force over a commit never fetched"
git fetch -q origin
check refused "git push --force after fetching: a force push" git push -q --force origin ticket/2-y
said "force push" "git push --force after fetching"
git merge -q --no-edit origin/ticket/2-y
check ok "git push after merging the remote's commits" git push -q origin ticket/2-y

# The commits a push carries, whichever way they were made.
git checkout -q -b ticket/3-z ticket/2-y
git commit -q --allow-empty --no-verify -m "By an agent" --author "Claude <noreply@anthropic.com>"
check refused "git push of a commit an agent authored" git push -q origin ticket/3-z
said "the author is noreply@anthropic.com" "git push of a commit an agent authored"
check refused "git push of that commit as the coordinator" env ISKILLO_COORDINATOR=1 git push -q origin ticket/3-z:verify/batch-3
check ok "git push --no-verify of that commit" git push -q --no-verify origin ticket/3-z:ticket/3-public
git reset -q --hard HEAD~1
git commit -q --allow-empty --no-verify -m "Agent committer"
git commit -q --allow-empty --amend --no-verify -m "Agent committer" --reset-author
env GIT_COMMITTER_EMAIL=noreply@openai.com git commit -q --allow-empty --amend --no-verify -m "Agent committer"
check refused "git push of a commit an agent committed" git push -q origin ticket/3-z
said "the committer is noreply@openai.com" "git push of a commit an agent committed"
git reset -q --hard HEAD~1
git commit -q --allow-empty --no-verify -m "Linked" -m "See https://claude.ai/code/session_01ABC"
check refused "git push of a commit with a session link" git push -q origin ticket/3-z
said "links to an agent session" "git push of a commit with a session link"
git reset -q --hard HEAD~1
git commit -q --allow-empty --no-verify -m "Linked in a comment" -m "# https://claude.ai/code/session_01ABC"
check refused "git push of a commit with a session link in a # line" git push -q origin ticket/3-z
git reset -q --hard HEAD~1

# Cherry-pick and rebase run no commit hook: pre-push still sees the result.
git checkout -q -b agent-work ticket/2-y
git commit -q --allow-empty --no-verify -m "Agent work" --author "Cursor Agent <cursoragent@cursor.com>"
git commit -q --allow-empty --no-verify -m "Session work" -m "Claude-Session: https://claude.ai/code/session_01ABC"
git checkout -q ticket/3-z
git commit -q --allow-empty -m "Base for picks"
check ok "git cherry-pick of an agent's commit (no hook runs)" git cherry-pick --allow-empty agent-work~1
check refused "git push of a cherry-picked agent commit" git push -q origin ticket/3-z
said "cursoragent@cursor.com" "git push of a cherry-picked agent commit"
git reset -q --hard HEAD~1
git checkout -q agent-work
git reset -q --hard HEAD~1
git commit -q --allow-empty --no-verify -m "Session work" -m "Claude-Session: https://claude.ai/code/session_01ABC" \
	--author "A Person <1234+a-person@users.noreply.github.com>"
git branch -q -f session-only HEAD
git checkout -q session-only
git rebase -q --onto ticket/3-z HEAD~1
check refused "git push of a rebased commit that kept a session trailer" git push -q origin HEAD:ticket/3-z
said "links to an agent session" "git push of a rebased commit"
git checkout -q ticket/3-z
check ok "git push of the clean branch" git push -q origin ticket/3-z

# Commits already on a remote are public already: building on them is fine.
git checkout -q -b ticket/4-w origin/ticket/3-public
git commit -q --allow-empty -m "On top of a public agent commit"
check ok "git push of a new branch on an already-public agent commit" git push -q origin ticket/4-w
git commit -q --allow-empty -m "More on top"
check ok "git push of a fast-forward over an already-public agent commit" git push -q origin ticket/4-w
check ok "the coordinator's verify push" env ISKILLO_COORDINATOR=1 git push -q origin ticket/4-w:verify/batch-4
check ok "the coordinator's integration fast-forward" env ISKILLO_COORDINATOR=1 git push -q origin ticket/4-w:integration/v0.1

# Annotated tags: their own message is checked; a tag of a tree can't be.
check ok "git push of a plain annotated tag" git push -q origin "$(git tag -a v1 -m "Release 1" HEAD && echo v1)"
git tag -a v2 -m "Release 2" -m "https://claude.ai/code/session_01ABC" HEAD
check refused "git push of a tag whose message has a session link" git push -q origin v2
said "the tag's message links to an agent session" "git push of a tag with a session link"
git -c advice.nestedTag=false tag -a v3 -m "Points at v2" v2
check refused "git push of a tag of a tag with a session link" git push -q origin v3
git tag -d v2 v3 >/dev/null
git tag -a tree-tag -m "A tree" "HEAD^{tree}"
check refused "git push of a tag of a tree (can't be checked)" git push -q origin tree-tag
said "can't be checked" "git push of a tag of a tree"
git tag -d tree-tag >/dev/null

# A Dependabot commit whose branch is gone from the remote, kept only on its
# pull request ref (the coordinator's case, handoff.md).
git checkout -q -b bump main
git commit -q --allow-empty --no-verify -m "Bump a dependency" \
	--author "dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>"
git push -q --no-verify origin bump:refs/pull/7/head
git checkout -q main
git branch -q -D bump
git fetch -q origin refs/pull/7/head
git checkout -q -b batch/9 main
git merge -q --no-ff -m "Merge the bump" FETCH_HEAD
check refused "a batch push of a Dependabot commit fetched only into FETCH_HEAD" \
	env ISKILLO_COORDINATOR=1 git push -q origin batch/9:verify/batch-9
said "a GitHub App's identity" "a batch push of a Dependabot commit"
git fetch -q origin refs/pull/7/head:refs/remotes/origin/pr/7
check ok "the same push once the pull request ref is fetched to a remote-tracking ref" \
	env ISKILLO_COORDINATOR=1 git push -q origin batch/9:verify/batch-9

# ---------------------------------------------------------------------------

echo "githooks: $passed passed, $failed failed"
[ "$failed" = 0 ]
