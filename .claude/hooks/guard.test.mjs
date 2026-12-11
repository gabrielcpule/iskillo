// The agent guard's case table (#106): every rule, with commands it must
// refuse and look-alikes it must let through. Run: node --test .claude/hooks/
// (or name the test files; see README.md).

import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import { test } from 'node:test';
import { fileURLToPath } from 'node:url';
import { check } from './guard.mjs';

const here = path.dirname(fileURLToPath(import.meta.url));

/** A stand-in for git: the current branch and config, per test. */
function fakeGit({ branch = 'ticket/106-claude-hooks', config = {}, byDir = {} } = {}) {
  return (dir, args) => {
    if (args[0] === 'symbolic-ref') return byDir[dir] ?? branch;
    if (args[0] === 'config') return config[args[2]] ?? null;
    return null;
  };
}

const ALLOW = 'allow';
const DENY = 'deny';

// [command, expected, what it shows, optional context]
const CASES = [
  // --- Claude Code, Codex and OpenCode run as programs
  ['claude --version', DENY, 'Claude Code, even --version'],
  ['codex exec "hi"', DENY, 'Codex'],
  ['opencode run', DENY, 'OpenCode'],
  ['/usr/local/bin/claude -p hi', DENY, 'by path'],
  ['npx @openai/codex --version', DENY, 'through npx'],
  ['npx -y @anthropic-ai/claude-code@latest', DENY, 'npx with a version'],
  ['pnpm dlx opencode-ai', DENY, 'pnpm dlx'],
  ['env FOO=1 codex', DENY, 'through env'],
  ['timeout 10 claude --version', DENY, 'through timeout'],
  ['sudo opencode', DENY, 'through sudo'],
  ['CI=1 claude', DENY, 'after an assignment'],
  ['cd /tmp && codex --help', DENY, 'after &&'],
  ['ls; claude', DENY, 'after ;'],
  ['(claude)', DENY, 'in a subshell'],
  ['echo "$(claude --version)"', DENY, 'inside $( )'],
  ['echo `codex --version`', DENY, 'inside backticks'],
  ['command claude', DENY, 'through command'],
  ['echo ${x:-$(claude)}', DENY, 'inside $( ) inside ${ }'],
  ['arr=( $(codex --version) )', DENY, 'inside $( ) in an array'],
  ['tools=(claude) && codex', DENY, 'after an array assignment'],
  ["'case' x in; claude", DENY, 'a quoted case is a command, not the keyword'],
  ['\\case x in; claude', DENY, 'an escaped case'],
  ['"case" x in; claude', DENY, 'a double-quoted case'],
  ['function f { claude; }; f', DENY, 'in a function body'],
  ['function f() { codex; }', DENY, 'in a function() body'],
  ['f() { opencode; }', DENY, 'in a name() body'],
  ['coproc claude', DENY, 'coproc'],
  ['coproc worker { codex exec x; }', DENY, 'a named coproc'],
  ['time { claude; }', DENY, 'time over a group'],
  ['! claude', DENY, 'negated'],
  ['tools=(claude codex opencode)', ALLOW, 'an array of names'],
  ['case "$t" in claude) echo c;; codex) echo x;; esac', ALLOW, 'case patterns'],
  ['case $t in\n  (opencode) echo o ;;\n  *) echo other ;;\nesac', ALLOW, 'case patterns over lines, with ('],
  ['git commit -m "Teach the codex adapter about skills"', ALLOW, '"codex" inside a commit message'],
  ['grep -rn codex crates/', ALLOW, 'a search argument'],
  ['cat ~/.codex/config.toml', ALLOW, 'a path argument'],
  ['ls ~/.claude/skills', ALLOW, 'a folder argument'],
  ['gh api repos/openai/codex/contents/README.md', ALLOW, 'reading the repo through gh api'],
  ['echo claude', ALLOW, 'an echo argument'],
  ["echo 'codex --version'", ALLOW, 'single-quoted text'],
  ['command -v claude', ALLOW, 'a lookup, not a run'],
  ['which codex', ALLOW, 'which'],
  ["cat <<'EOF'\nclaude --version\nEOF", ALLOW, 'here-document text'],
  ['# claude --version', ALLOW, 'a comment'],
  ['cargo test -p iskillo-core codex', ALLOW, 'a test filter'],
  ["bash -c 'claude --version'", ALLOW, 'documented gap: bash -c text is not read'],

  // --- writing iskillo commands against the real home
  ['iskillo off my-skill', DENY, 'off'],
  ['target/debug/iskillo on my-skill --tool codex', DENY, 'on, by path'],
  ['./target/release/iskillo undo 3', DENY, 'undo'],
  ['iskillo uninstall pdf', DENY, 'uninstall'],
  ['iskillo pin pdf --tool claude', DENY, 'pin'],
  ['iskillo unpin pdf --tool claude', DENY, 'unpin'],
  ['iskillo make-available orchestra-skill', DENY, 'make-available'],
  ['iskillo install https://github.com/quickship--invalid/skills', DENY, 'install'],
  ['iskillo clear-history', DENY, 'clear-history'],
  ['cargo run -p iskillo-cli -- off pdf', DENY, 'through cargo run'],
  ['cargo run --locked -p iskillo-cli -- uninstall pdf', DENY, 'cargo run --locked'],
  ['cargo run --package=iskillo-cli -- pin pdf --tool codex', DENY, 'cargo run --package='],
  ['HOME=/home/user iskillo off pdf', DENY, 'HOME not under /tmp'],
  ['HOME=/tmp/../root iskillo off pdf', DENY, 'HOME leaving /tmp with ..'],
  ['HOME=$TMPDIR/x iskillo off pdf', DENY, 'HOME from a variable'],
  ['HOME=/tmpx iskillo off pdf', DENY, 'HOME=/tmpx is not under /tmp'],
  ['(export HOME=/tmp/x); iskillo off foo', DENY, 'HOME exported in ( ) does not leave it'],
  ['(HOME=/tmp/x); iskillo off foo', DENY, 'HOME set in ( ) does not leave it'],
  ['(export HOME=/tmp/x && iskillo off foo)', ALLOW, 'HOME exported in the same ( )'],
  ['iskillo list', ALLOW, 'list reads only'],
  ['iskillo list --json', ALLOW, 'list --json'],
  ['cargo run -p iskillo-cli -- list --mcp', ALLOW, 'list through cargo run'],
  ['cargo run -p iskillo-cli -- --version', ALLOW, '--version'],
  ['iskillo uninstall pdf --dry-run', ALLOW, '--dry-run'],
  ['cargo run -p iskillo-cli -- make-available a b --dry-run', ALLOW, '--dry-run through cargo run'],
  ['HOME=/tmp/x iskillo off pdf', ALLOW, 'HOME=/tmp/x'],
  ['HOME=/private/tmp/x iskillo off pdf', ALLOW, 'HOME=/private/tmp/x (macOS)'],
  ['env -i HOME=/tmp/fake target/debug/iskillo off pdf --tool codex', ALLOW, 'env -i HOME=/tmp/… (AGENTS.md)'],
  ['env -i HOME=/tmp/claude-0/s/1/home target/debug/iskillo undo 1', ALLOW, 'a scratchpad home'],
  ['export HOME=/tmp/fake && iskillo on pdf', ALLOW, 'HOME exported earlier in the line'],
  ['iskillo off --help', ALLOW, '--help'],
  ['cargo run -p iskillo-app', ALLOW, 'another package'],
  ['cargo test -p iskillo-cli off', ALLOW, 'a test filter'],
  ['echo "iskillo off pdf"', ALLOW, 'quoted text'],
  // The variables that move Codex's, OpenCode's and iskillo's folders out of
  // HOME (#84, #46): a throwaway HOME isn't enough while one names a real one.
  ['HOME=/tmp/x target/debug/iskillo off pdf --tool codex', DENY, 'an inherited CODEX_HOME', { env: { HOME: '/root', CODEX_HOME: '/root/codex-real' } }],
  ['HOME=/tmp/x target/debug/iskillo off pdf --tool opencode', DENY, 'an inherited XDG_CONFIG_HOME', { env: { HOME: '/root', XDG_CONFIG_HOME: '/root/cfg' } }],
  ['HOME=/tmp/x iskillo undo 1', DENY, 'an inherited XDG_STATE_HOME', { env: { HOME: '/root', XDG_STATE_HOME: '/root/state' } }],
  ['HOME=/tmp/x iskillo undo 1', DENY, 'an inherited XDG_DATA_HOME', { env: { HOME: '/root', XDG_DATA_HOME: '/root/data' } }],
  ['HOME=/tmp/x CODEX_HOME=/root/.codex iskillo off pdf --tool codex', DENY, 'an inline real CODEX_HOME'],
  ['env -i HOME=/tmp/x CODEX_HOME=/root/.codex iskillo off pdf', DENY, 'a real CODEX_HOME after env -i'],
  ['HOME=/tmp/x XDG_CONFIG_HOME=$HOME/cfg iskillo off pdf', DENY, 'XDG_CONFIG_HOME from a variable'],
  ['export CODEX_HOME=/root/c && HOME=/tmp/x iskillo off pdf', DENY, 'CODEX_HOME exported earlier in the line'],
  ['HOME=/tmp/x cargo run -p iskillo-cli -- off pdf --tool codex', DENY, 'an inherited CODEX_HOME through cargo run', { env: { HOME: '/root', CODEX_HOME: '/root/codex-real' } }],
  ['CODEX_HOME=/root/c env -i HOME=/tmp/x iskillo off pdf', ALLOW, 'env -i clears an inline CODEX_HOME before it'],
  ['env -i HOME=/tmp/fake target/debug/iskillo off pdf --tool codex', ALLOW, 'env -i clears an inherited CODEX_HOME', { env: { HOME: '/root', CODEX_HOME: '/root/codex-real' } }],
  ['env --ignore-environment HOME=/tmp/fake iskillo off pdf --tool opencode', ALLOW, 'env --ignore-environment clears an inherited XDG_CONFIG_HOME', { env: { HOME: '/root', XDG_CONFIG_HOME: '/root/cfg' } }],
  ['env - HOME=/tmp/fake iskillo off pdf', ALLOW, 'env - clears the environment too', { env: { HOME: '/root', XDG_STATE_HOME: '/root/state' } }],
  ['env -i iskillo off pdf', DENY, 'env -i without a HOME'],
  ['env -vi HOME=/tmp/fake iskillo off pdf', ALLOW, 'env -vi clears it too', { env: { HOME: '/root', CODEX_HOME: '/root/codex-real' } }],
  ['env -u -i HOME=/tmp/fake iskillo off pdf', DENY, '-i as the value of -u clears nothing', { env: { HOME: '/root', CODEX_HOME: '/root/codex-real' } }],
  ['env -C -i HOME=/tmp/fake iskillo off pdf', DENY, '-i as the value of -C clears nothing', { env: { HOME: '/root', CODEX_HOME: '/root/codex-real' } }],
  ['env -i HOME=/tmp/x CODEX_HOME=/tmp/x/codex XDG_CONFIG_HOME=/tmp/x/cfg iskillo off pdf', ALLOW, 'throwaway CODEX_HOME and XDG_CONFIG_HOME'],
  ['HOME=/tmp/x iskillo off pdf', ALLOW, 'empty variables count as unset', { env: { HOME: '/root', CODEX_HOME: '', XDG_CONFIG_HOME: '' } }],
  ['HOME=/tmp/x iskillo off pdf --dry-run', ALLOW, '--dry-run with a real CODEX_HOME', { env: { HOME: '/root', CODEX_HOME: '/root/codex-real' } }],
  ['HOME=/tmp/x iskillo list', ALLOW, 'a read with a real CODEX_HOME', { env: { HOME: '/root', CODEX_HOME: '/root/codex-real' } }],

  // --- git push: main, force, protected branches
  ['git push origin main', DENY, 'main'],
  ['git push origin HEAD:main', DENY, 'HEAD:main'],
  ['git push origin ticket/1-x:refs/heads/main', DENY, 'refs/heads/main'],
  ['git push origin --delete main', DENY, 'deleting main'],
  ['git -C /home/user/iskillo push origin main', DENY, 'git -C'],
  ['cd /home/user/iskillo && git push origin main', DENY, 'after cd'],
  ['git push', DENY, 'bare push while on main', { git: fakeGit({ branch: 'main' }) }],
  ['git push origin HEAD', DENY, 'HEAD while on main', { git: fakeGit({ branch: 'main' }) }],
  ['git push --force origin ticket/1-x', DENY, '--force'],
  ['git push -f origin ticket/1-x', DENY, '-f'],
  ['git push -uf origin ticket/1-x', DENY, '-f in a bundle'],
  ['git push --force-with-lease origin ticket/1-x', DENY, '--force-with-lease'],
  ['git push --force-with-lease=ticket/1-x:abc123 origin ticket/1-x', DENY, '--force-with-lease=…'],
  ['git push origin +ticket/1-x', DENY, '+refspec'],
  ['git push --all origin', DENY, '--all pushes main too'],
  ['git push --mirror origin', DENY, '--mirror'],
  ['git push origin :', DENY, 'matching branches'],
  ['git push origin verify/batch-7', DENY, 'verify/* without the opt-in'],
  ['git push origin HEAD:verify/batch-7', DENY, 'HEAD:verify/*'],
  ['git push origin batch/7', DENY, 'batch/*'],
  ['git push origin batch/7:integration/v0.1', DENY, 'integration/*'],
  ['ISKILLO_COORDINATOR=0 git push origin verify/x', DENY, 'the opt-in is 1 only'],
  ['git push origin @', DENY, '@ while on main', { git: fakeGit({ branch: 'main' }) }],
  ['git push origin HEAD:heads/main', DENY, 'heads/main (git expands it)'],
  ['git push --force-w origin ticket/1-x', DENY, 'an abbreviated --force-with-lease'],
  ['git push --forc origin ticket/1-x', DENY, 'an abbreviated --force'],
  ['git push --force-if-includes origin ticket/1-x', DENY, '--force-if-includes'],
  ['git push --branches origin', DENY, '--branches pushes main too'],
  ['git push --mir origin', DENY, 'an abbreviated --mirror'],
  ['export ISKILLO_COORDINATOR=1 && unset ISKILLO_COORDINATOR && git push origin verify/x', DENY, 'unset ISKILLO_COORDINATOR'],
  ['git push origin', DENY, 'bare push on verify/*', { git: fakeGit({ branch: 'verify/batch-7' }) }],
  ['git push', DENY, 'push.default=upstream to integration', { git: fakeGit({ config: { 'push.default': 'upstream', 'branch.ticket/106-claude-hooks.merge': 'refs/heads/integration/v0.1' } }) }],
  // Shell state stays in its subshell: cwd /home/user/wt/x is on main here.
  ['(cd /home/user/wt/106-claude-hooks); git push origin HEAD', DENY, 'a cd in ( ) does not leave it', { git: fakeGit({ branch: 'main', byDir: { '/home/user/wt/106-claude-hooks': 'ticket/106-claude-hooks' } }) }],
  ['(cd /home/user/wt/106-claude-hooks && cargo test); git push origin HEAD', DENY, 'the honest ( cd && test ) form', { git: fakeGit({ branch: 'main', byDir: { '/home/user/wt/106-claude-hooks': 'ticket/106-claude-hooks' } }) }],
  ['cd /home/user/wt/106-claude-hooks | git push origin HEAD', DENY, 'a cd in a pipeline part does not leave it', { git: fakeGit({ branch: 'main', byDir: { '/home/user/wt/106-claude-hooks': 'ticket/106-claude-hooks' } }) }],
  ['cd /home/user/wt/106-claude-hooks && git push origin HEAD', ALLOW, 'a cd in the current shell counts', { git: fakeGit({ branch: 'main', byDir: { '/home/user/wt/106-claude-hooks': 'ticket/106-claude-hooks' } }) }],
  ['{ cd /home/user/wt/106-claude-hooks; }; git push origin HEAD', ALLOW, 'a cd in { } counts (current shell)', { git: fakeGit({ branch: 'main', byDir: { '/home/user/wt/106-claude-hooks': 'ticket/106-claude-hooks' } }) }],
  ['(export ISKILLO_COORDINATOR=1); git push origin batch/6', DENY, 'an opt-in exported in ( ) does not leave it'],
  ['echo $(export ISKILLO_COORDINATOR=1); git push origin batch/6', DENY, 'an opt-in exported in $( ) does not leave it'],
  ['(export ISKILLO_COORDINATOR=1; git push origin batch/6)', ALLOW, 'the opt-in inside the same ( )'],
  ['ISKILLO_COORDINATOR=1 git push origin main', DENY, 'main even with the opt-in'],
  ['ISKILLO_COORDINATOR=1 git push --force origin verify/batch-7', DENY, 'force even with the opt-in'],
  ['git push -u origin ticket/106-claude-hooks', ALLOW, 'a ticket branch'],
  ['git push origin ticket/106-claude-hooks', ALLOW, 'a ticket branch'],
  ['git push', ALLOW, 'bare push on a ticket branch'],
  ['git push --dry-run origin ticket/1-x', ALLOW, '--dry-run is not -f'],
  ['ISKILLO_COORDINATOR=1 git push origin HEAD:verify/batch-7', ALLOW, 'coordinator: verify/*'],
  ['ISKILLO_COORDINATOR=1 git push origin batch/7:integration/v0.1', ALLOW, 'coordinator: integration/v0.1'],
  ['env ISKILLO_COORDINATOR=1 git push origin verify/batch-7', ALLOW, 'opt-in through env'],
  ['export ISKILLO_COORDINATOR=1 && git push origin verify/batch-7', ALLOW, 'opt-in exported earlier in the line'],
  ['git push origin verify/batch-7', ALLOW, 'opt-in set for the session', { env: { HOME: '/root', ISKILLO_COORDINATOR: '1' } }],
  ['git push origin v0.1.0', ALLOW, 'a tag'],
  ['git push origin --delete ticket/1-old', ALLOW, 'deleting a ticket branch'],
  ['echo "git push origin main --force"', ALLOW, 'quoted text'],
  ['git commit -m "never git push --force to main"', ALLOW, 'a commit message about pushing'],

  // --- git commit with a session link
  ['git commit -m "fix" -m "Claude-Session: https://claude.ai/code/session_01"', DENY, '-m with Claude-Session:'],
  ["git commit -m \"$(cat <<'EOF'\nfix: x\n\nCo-Authored-By: Claude <noreply@anthropic.com>\nClaude-Session: https://claude.ai/code/session_01X\nEOF\n)\"", DENY, 'a here-document message'],
  ["git commit -F - <<'EOF'\nfix\n\nhttps://claude.ai/code/session_01X\nEOF", DENY, '-F - with a link'],
  ['git commit --trailer "Claude-Session: x" -m fix', DENY, 'a --trailer'],
  ["printf 'fix\\n\\nClaude-Session: x\\n' | git commit -F -", DENY, 'a message piped into -F -'],
  ['git commit -F - <<< "fix: x\\nClaude-Session: y"', DENY, 'a here-string'],
  ['git commit -F - <<< "fix: x Claude-Session: y"', ALLOW, 'the trailer mid-line, which the git hooks let through too'],
  ['git commit -m "docs: say commits carry no `Claude-Session:` line"', ALLOW, 'the trailer named in prose (as test-githooks.sh)'],
  ['git commit -m "docs: the hooks refuse a claude.ai/code/session link"', ALLOW, 'the link named in prose, no session id (as test-githooks.sh)'],
  ['git commit -m fix -m "  claude-session : abc"', DENY, 'a lower-case, spaced trailer'],
  ['git commit -m fix --trailer Claude-Session=abc', DENY, 'a --trailer written key=value'],
  ['git commit -m fix --trailer=Claude-Session:abc', DENY, 'a --trailer=…'],
  ["echo -e 'fix\\n\\nClaude-Session: x' | git commit -F -", DENY, 'a \\n escape piped into -F -'],

  // --- an AI agent's own address as author or committer (.githooks/rules.sh)
  ['git commit --author="Claude <noreply@anthropic.com>" -m fix', DENY, '--author with Claude\'s address'],
  ['git commit --author "Codex <noreply@openai.com>" -m fix', DENY, '--author with Codex\'s address'],
  ['GIT_AUTHOR_EMAIL=cursoragent@cursor.com git commit -m fix', DENY, 'GIT_AUTHOR_EMAIL with Cursor\'s'],
  ['env GIT_COMMITTER_EMAIL=198982749+Copilot@users.noreply.github.com git merge --no-ff x', DENY, 'GIT_COMMITTER_EMAIL with Copilot\'s, any git command'],
  ['export GIT_AUTHOR_EMAIL=claude[bot]@users.noreply.github.com && git commit -m fix', DENY, 'a GitHub App identity exported earlier'],
  ['git -c user.email=NoReply@Anthropic.com commit -m fix', DENY, '-c user.email, any case'],
  ['git config user.email noreply@anthropic.com', DENY, 'git config user.email'],
  ['git config --global user.email noreply@openai.com', DENY, 'git config --global user.email'],
  ['git commit -m fix', DENY, 'GIT_AUTHOR_EMAIL set for the session', { env: { HOME: '/root', GIT_AUTHOR_EMAIL: 'noreply@anthropic.com' } }],
  ['env -i git commit -m fix', DENY, 'env -i clears the environment only for the iskillo rule (#84)', { env: { HOME: '/root', GIT_AUTHOR_EMAIL: 'noreply@anthropic.com' } }],
  ['GIT_AUTHOR_EMAIL=noreply@anthropic.com env -i git commit -m fix', DENY, 'an identity set before env -i'],
  ["git commit -m \"$(cat <<'EOF'\nfix\n\nCo-Authored-By: Claude Opus 5.5 <noreply@anthropic.com>\nEOF\n)\"", ALLOW, 'the address in a Co-Authored-By: trailer'],
  ['git commit --author="A Person <1234+a-person@users.noreply.github.com>" -m fix', ALLOW, 'a person\'s noreply address'],
  ['git config user.email 1234+a-person@users.noreply.github.com', ALLOW, 'git config with a person\'s address'],
  ['git log --author=noreply@anthropic.com', ALLOW, 'searching by an agent\'s address'],
  ['git config user.email', ALLOW, 'reading user.email'],
  ['git commit --autho="Claude <noreply@anthropic.com>" -m fix', DENY, 'a prefix of --author (git takes --au and longer)'],
  ['git commit --au "Claude <noreply@anthropic.com>" -m fix', DENY, 'the shortest prefix git 2.43 takes, value as the next word'],
  ['git commit --a "Claude <noreply@anthropic.com>" -m fix', ALLOW, '--a: git refuses it as ambiguous'],
  ['git commit --allow-empty -m fix', ALLOW, 'another --a… option'],
  ['git config set user.email noreply@anthropic.com', DENY, 'git config set (git 2.46+)'],
  ['git config set --global user.email noreply@anthropic.com', DENY, 'git config set --global'],
  ['git config -f .git/config user.email noreply@anthropic.com', DENY, 'git config -f <file>'],
  ['git config --file other.cfg author.email noreply@anthropic.com', DENY, 'git config --file <file> author.email'],
  ['git config -f .git/config user.email', ALLOW, 'reading user.email from a file'],
  ['GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=user.email GIT_CONFIG_VALUE_0=noreply@anthropic.com git commit -m fix', DENY, 'GIT_CONFIG_KEY_n / VALUE_n'],
  ['export GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=committer.email GIT_CONFIG_VALUE_0=noreply@openai.com && git merge x', DENY, 'GIT_CONFIG_KEY_n exported earlier'],
  ['GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=user.name GIT_CONFIG_VALUE_0=noreply@anthropic.com git commit -m fix', ALLOW, 'GIT_CONFIG_KEY_n for another key'],
  ['AGENT=noreply@anthropic.com git --config-env=user.email=AGENT commit -m fix', DENY, '--config-env=key=VAR'],
  ['export AGENT=noreply@anthropic.com; git --config-env user.email=AGENT commit -m fix', DENY, '--config-env key=VAR, VAR exported earlier'],
  ['(export AGENT=noreply@anthropic.com); git --config-env user.email=AGENT commit -m fix', ALLOW, '--config-env with VAR set only in a subshell'],
  ['PERSON=1234+a-person@users.noreply.github.com git --config-env=user.email=PERSON commit -m fix', ALLOW, '--config-env with a person\'s address'],
  ['(export GIT_AUTHOR_EMAIL=noreply@anthropic.com) && git commit -m fix', ALLOW, 'an identity exported in a subshell does not reach a later commit'],
  ['export GIT_AUTHOR_EMAIL=noreply@anthropic.com; git commit -m fix', DENY, 'an identity exported in the same scope'],
  ['{ export GIT_COMMITTER_EMAIL=noreply@openai.com; }; git commit -m fix', DENY, 'an identity exported in a { …; } group reaches a later commit'],
  ['(export GIT_AUTHOR_EMAIL=noreply@anthropic.com; git commit -m fix)', DENY, 'an identity exported in a subshell, commit in it'],
  ['GIT_AUTHOR_EMAIL=noreply@anthropic.com true | git commit -m fix', ALLOW, 'an assignment on another command in the pipeline'],
  ['export GIT_AUTHOR_EMAIL=noreply@anthropic.com | true; git commit -m fix', ALLOW, 'an export in one part of a pipeline does not reach later commands'],
  ['export GIT_AUTHOR_EMAIL=noreply@anthropic.com; unset GIT_AUTHOR_EMAIL; git commit -m fix', ALLOW, 'unset afterwards'],
  ['GIT_AUTHOR_EMAIL=noreply@anthropic.com; git commit -m fix', DENY, 'a bare assignment (it reaches git once the variable is exported)'],
  ["echo 'fix: x' | git commit -F -", ALLOW, 'a clean piped message'],
  ["{ echo fix; echo 'Claude-Session: x'; } | git commit -F -", DENY, 'a { …; } group piped into -F -'],
  ["(echo fix; echo 'https://claude.ai/code/session_1') | git commit -F -", DENY, 'a ( … ) group piped into -F -'],
  ["{ echo fix; echo 'Co-Authored-By: Claude <noreply@anthropic.com>'; } | git commit -F -", ALLOW, 'a clean group piped into -F -'],
  ["{ { echo fix; echo 'Claude-Session: x'; }; } | git commit -F -", DENY, 'nested groups piped into -F -'],
  ["{ echo fix; { echo 'claude.ai/code/session_1'; }; } | git commit -F -", DENY, 'an inner group piped into -F -'],
  ['git -c user.name=x commit -m "see claude.ai/code/session_abc"', DENY, 'a bare link'],
  ["git commit -m \"$(cat <<'EOF'\nfix: x (1) and 2)\n\nCo-Authored-By: Claude <noreply@anthropic.com>\nEOF\n)\"", ALLOW, 'Co-Authored-By only, with parentheses'],
  ['git commit -m "docs: never add a session link"', ALLOW, 'a message about session links'],
  ['git log --grep Claude-Session', ALLOW, 'not a commit'],
  ['grep -rn "Claude-Session:" docs', ALLOW, 'a search'],
  ['git commit -F msg.txt', ALLOW, 'documented gap: -F <file> is not read'],

  // --- the batch loop's everyday commands
  ['cargo build --target-dir /home/user/wt/x/target -j 1', ALLOW, 'cargo build'],
  ['CARGO_TARGET_DIR=/home/user/wt/x/target CARGO_BUILD_JOBS=1 cargo test --workspace --locked --no-fail-fast', ALLOW, 'cargo test with variables'],
  ['cargo clippy --workspace --all-targets --locked -- -D warnings', ALLOW, 'clippy'],
  ['cd app/ui && pnpm install --frozen-lockfile && pnpm typecheck && pnpm build && pnpm test', ALLOW, 'the UI checks'],
  ['gh api repos/gabrielcpule/iskillo/issues/106 --jq .body', ALLOW, 'gh api'],
  ['gh pr view 90', ALLOW, 'gh pr view'],
  ['git worktree add /home/user/wt/106-x -b ticket/106-x origin/integration/v0.1', ALLOW, 'a worktree'],
  ['git merge --no-ff ticket/106-x', ALLOW, 'a merge'],
  ['git fetch origin', ALLOW, 'fetch'],
  ['sh scripts/test-githooks.sh', ALLOW, 'the git hooks\' tests (their commits use agent addresses in a scratch repository)'],
  ['cd /home/user/wt/x && sh scripts/test-githooks.sh && scripts/check-agents-docs.sh && scripts/preflight.sh', ALLOW, 'the repository checks'],
  ['echo "unterminated', ALLOW, 'text a shell refuses runs nothing'],
];

for (const [command, expected, what, context = {}] of CASES) {
  test(`${expected}: ${what}: ${JSON.stringify(command)}`, () => {
    const reason = check(command, { cwd: '/home/user/wt/x', env: { HOME: '/root' }, git: fakeGit(), ...context });
    if (expected === DENY) {
      assert.ok(reason, 'expected a refusal');
      assert.match(reason, /^iskillo guard: /);
      assert.ok(!reason.includes('\n'), 'one line');
    } else {
      assert.equal(reason, null);
    }
  });
}

// --- the hook as Claude Code runs it ---------------------------------------

function runHook(input, env = process.env) {
  return spawnSync('sh', [path.join(here, 'guard.sh')], { input, encoding: 'utf8', env });
}

test('the hook exits 2 with the reason on stderr for a refused command', () => {
  const r = runHook(JSON.stringify({ session_id: 's', cwd: os.tmpdir(), tool_name: 'Bash', tool_input: { command: 'codex --version' } }));
  assert.equal(r.status, 2);
  assert.match(r.stderr, /^iskillo guard: refused to run codex/);
  assert.equal(r.stdout, '');
});

test('the hook exits 0 silently for an allowed command', () => {
  const r = runHook(JSON.stringify({ session_id: 's', cwd: os.tmpdir(), tool_name: 'Bash', tool_input: { command: 'cargo test' } }));
  assert.equal(r.status, 0);
  assert.equal(r.stdout, '');
  assert.equal(r.stderr, '');
});

test('the hook allows input it cannot read', () => {
  assert.equal(runHook('not json').status, 0);
  assert.equal(runHook(JSON.stringify({ tool_input: {} })).status, 0);
});

test('without node the hook allows and warns once per session', () => {
  // A PATH with the few tools the launcher needs, and no node.
  const bin = fs.mkdtempSync(path.join(os.tmpdir(), 'iskillo-hooks-bin-'));
  const state = fs.mkdtempSync(path.join(os.tmpdir(), 'iskillo-hooks-state-'));
  for (const tool of ['sh', 'sed', 'head', 'mkdir', 'cat', 'dirname', 'id', 'find', 'chmod']) {
    const found = spawnSync('sh', ['-c', `command -v ${tool}`], { encoding: 'utf8' }).stdout.trim();
    fs.symlinkSync(found, path.join(bin, tool));
  }
  const env = { PATH: bin, TMPDIR: state };
  const input = JSON.stringify({ session_id: 'no-node-session', tool_input: { command: 'claude --version' } });
  const first = spawnSync(path.join(bin, 'sh'), [path.join(here, 'guard.sh')], { input, encoding: 'utf8', env });
  assert.equal(first.status, 0);
  assert.match(JSON.parse(first.stdout).systemMessage, /node was not found, so the guard hook did not run/);
  const second = spawnSync(path.join(bin, 'sh'), [path.join(here, 'guard.sh')], { input, encoding: 'utf8', env });
  assert.equal(second.status, 0);
  assert.equal(second.stdout, '');
  fs.rmSync(bin, { recursive: true, force: true });
  fs.rmSync(state, { recursive: true, force: true });
});

test('without node, a state folder that is a link is not used: it warns every time and writes nothing through it', () => {
  const bin = fs.mkdtempSync(path.join(os.tmpdir(), 'iskillo-hooks-bin-'));
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'iskillo-hooks-tmp-'));
  const real = fs.mkdtempSync(path.join(os.tmpdir(), 'iskillo-hooks-real-'));
  for (const tool of ['sh', 'sed', 'head', 'mkdir', 'cat', 'dirname', 'id', 'find', 'chmod']) {
    const found = spawnSync('sh', ['-c', `command -v ${tool}`], { encoding: 'utf8' }).stdout.trim();
    fs.symlinkSync(found, path.join(bin, tool));
  }
  const uid = spawnSync('id', ['-u'], { encoding: 'utf8' }).stdout.trim();
  fs.symlinkSync(real, path.join(temp, `iskillo-claude-hooks-${uid}`));
  const env = { PATH: bin, TMPDIR: temp };
  const input = JSON.stringify({ session_id: 'linked', tool_input: { command: 'ls' } });
  for (let i = 0; i < 2; i++) {
    const r = spawnSync(path.join(bin, 'sh'), [path.join(here, 'guard.sh')], { input, encoding: 'utf8', env });
    assert.equal(r.status, 0);
    assert.match(JSON.parse(r.stdout).systemMessage, /node was not found/);
  }
  assert.deepEqual(fs.readdirSync(real), []);
  for (const d of [bin, temp, real]) fs.rmSync(d, { recursive: true, force: true });
});

test('without node, an existing state folder it owns is tightened to 0700', () => {
  const bin = fs.mkdtempSync(path.join(os.tmpdir(), 'iskillo-hooks-bin-'));
  const temp = fs.mkdtempSync(path.join(os.tmpdir(), 'iskillo-hooks-tmp-'));
  for (const tool of ['sh', 'sed', 'head', 'mkdir', 'cat', 'dirname', 'id', 'find', 'chmod']) {
    const found = spawnSync('sh', ['-c', `command -v ${tool}`], { encoding: 'utf8' }).stdout.trim();
    fs.symlinkSync(found, path.join(bin, tool));
  }
  const uid = spawnSync('id', ['-u'], { encoding: 'utf8' }).stdout.trim();
  const dir = path.join(temp, `iskillo-claude-hooks-${uid}`);
  fs.mkdirSync(dir);
  fs.chmodSync(dir, 0o777);
  const input = JSON.stringify({ session_id: 'loose', tool_input: { command: 'ls' } });
  const r = spawnSync(path.join(bin, 'sh'), [path.join(here, 'guard.sh')], { input, encoding: 'utf8', env: { PATH: bin, TMPDIR: temp } });
  assert.equal(r.status, 0);
  assert.equal(fs.statSync(dir).mode & 0o777, 0o700);
  assert.ok(fs.existsSync(path.join(dir, 'loose.no-node')));
  for (const d of [bin, temp]) fs.rmSync(d, { recursive: true, force: true });
});
