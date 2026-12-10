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
unset ISKILLO_COORDINATOR GIT_DIR GIT_WORK_TREE GIT_INDEX_FILE \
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
# Committed as executable, so a fresh clone runs them.
if git -C "$root" rev-parse --git-dir >/dev/null 2>&1; then
	git -C "$root" ls-files -s -- .githooks >"$tmp/modes"
	while read -r mode _ _ path; do
		: >"$out"
		case $mode in
		100755) passed=$((passed + 1)) ;;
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

msg() {
	printf '%s\n' "$@" >"$tmp/msg"
	"$repo/.githooks/commit-msg" "$tmp/msg"
}

# ---------------------------------------------------------------------------
# commit-msg

check ok "a plain message" msg "Add a thing" "" "Why it's needed."
quiet "a plain message"
check ok "a Co-Authored-By trailer" msg "Add a thing" "" "Co-Authored-By: Claude <noreply@anthropic.com>"
check ok "the trailer named in prose, mid-line" msg "docs: say commits carry no \`Claude-Session:\` line"
check ok "a link in a comment line" msg "Add a thing" "# https://claude.ai/code/session_01ABC"
check ok "a link below the scissors line (git commit -v)" msg "Add a thing" \
	"# ------------------------ >8 ------------------------" \
	"+echo https://claude.ai/code/session_01ABC" "Claude-Session: x"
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

# ---------------------------------------------------------------------------

echo "githooks: $passed passed, $failed failed"
[ "$failed" = 0 ]
