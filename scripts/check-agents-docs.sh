#!/usr/bin/env bash
# Checks that the agent docs lost nothing when AGENTS.md's per-module reference
# moved to docs/architecture/ (#114), that the rules every agent needs stay in
# the root file, and that the docs' links lead somewhere.
#
#   scripts/check-agents-docs.sh               run every check (CI runs this)
#   scripts/check-agents-docs.sh --terms FILE  print FILE's backticked terms
#
# 1. Every term in scripts/agents-docs-terms.txt (each backticked path, file
#    name, identifier or command the old AGENTS.md cited) must still appear,
#    word for word, in AGENTS.md or a docs/architecture/*.md file.
# 2. Every phrase in scripts/agents-root-rules.txt (the rules every agent
#    needs, whatever it touches) must appear, word for word, in AGENTS.md
#    itself. Lines starting with # are comments there.
#    If you rename, reword or remove a term or rule on purpose, change its
#    line in its list in the same commit.
# 3. Every relative link in AGENTS.md, docs/agents/*.md and
#    docs/architecture/*.md must lead to a file or folder in the repository,
#    and a link to a heading (`file.md#heading`, `#heading`) to a heading
#    that file has, by GitHub's anchor rules.
#
# The terms list was made with:
#   git show 0fdb0b3:AGENTS.md > /tmp/old.md
#   scripts/check-agents-docs.sh --terms /tmp/old.md > scripts/agents-docs-terms.txt
# Terms later tickets bring (paths, commands, variables an agent must be able
# to find) are added at its end, one per line.
set -euo pipefail
export LC_ALL=C

# Backticked spans outside fenced code blocks, one per line, each once.
terms_of() {
  awk '/^```/ { fenced = !fenced; next } !fenced' "$1" |
    grep -o '`[^`]*`' |
    sed 's/^`//; s/`$//' |
    awk 'length($0) > 0 && !seen[$0]++'
}

# The anchors GitHub gives a Markdown file's headings: lower case, anything
# but letters, digits, spaces, `-` and `_` dropped, spaces as `-`, and `-1`,
# `-2`, ... after a repeated one. (Non-ASCII letters, which GitHub keeps,
# are dropped here; no heading in these docs has one.)
anchors_of() {
  awk '
    /^```/ { fenced = !fenced; next }
    fenced || !/^#+ / { next }
    {
      text = $0
      sub(/^#+ +/, "", text)
      sub(/ +#* *$/, "", text)
      slug = tolower(text)
      gsub(/[^a-z0-9 _-]/, "", slug)
      gsub(/ /, "-", slug)
      if (slug in seen) { print slug "-" seen[slug]; seen[slug]++ }
      else { print slug; seen[slug] = 1 }
    }' "$1"
}

if [ "${1:-}" = "--terms" ]; then
  terms_of "${2:?--terms needs a file}"
  exit 0
fi

cd "$(dirname "$0")/.."
failed=0

# missing_from LIST TEXT WHERE [comments]: prints each line of LIST that
# isn't in TEXT (skipping blank lines, and with "comments" lines starting
# with #), and fails if any wasn't.
missing_from() {
  local list=$1 text=$2 where=$3 comments=${4:-} missing=0 line
  while IFS= read -r line; do
    [ -n "$line" ] || continue
    if [ -n "$comments" ]; then
      case "$line" in '#'*) continue ;; esac
    fi
    case "$text" in
      *"$line"*) ;;
      *)
        echo "missing: \"$line\" is not in $where"
        missing=$((missing + 1))
        ;;
    esac
  done < "$list"
  [ "$missing" -eq 0 ]
}

# Each text is joined into one line so a phrase a paragraph wraps still
# counts.

# 1. Terms anywhere in the agent docs.
docs=$(cat AGENTS.md docs/architecture/*.md | tr '\n' ' ')
if ! missing_from scripts/agents-docs-terms.txt "$docs" "AGENTS.md or docs/architecture/*.md"; then
  echo "Put each missing term back where a pointer from AGENTS.md reaches it, or, if it was renamed or removed on purpose, change its line in scripts/agents-docs-terms.txt."
  failed=1
fi

# 2. Rules in the root file.
root=$(tr '\n' ' ' < AGENTS.md)
if ! missing_from scripts/agents-root-rules.txt "$root" "AGENTS.md" comments; then
  echo "These rules apply to every change, so they stay in AGENTS.md itself. If one was reworded on purpose, change its line in scripts/agents-root-rules.txt."
  failed=1
fi

# 3. Relative links: [text](target), skipping web and mail links.
for file in AGENTS.md docs/agents/*.md docs/architecture/*.md; do
  dir=$(dirname "$file")
  while IFS= read -r target; do
    case "$target" in
      http://* | https://* | mailto:*) continue ;;
    esac
    path=${target%%#*}
    if [ -z "$path" ]; then
      linked=$file
    else
      linked=$dir/$path
    fi
    if [ ! -e "$linked" ]; then
      echo "broken link: $file links to $target, which isn't there"
      failed=1
      continue
    fi
    case "$target" in
      *'#'*)
        anchor=${target#*#}
        if [ ! -f "$linked" ] || ! anchors_of "$linked" | grep -qxF -- "$anchor"; then
          echo "broken link: $file links to $target, but $linked has no heading #$anchor"
          failed=1
        fi
        ;;
    esac
  done < <(grep -o '\]([^)[:space:]]*)' "$file" | sed 's/^](//; s/)$//' | sort -u)
done

if [ "$failed" -eq 0 ]; then
  echo "Agent docs: every term and root rule is still there, and every relative link and heading link resolves."
fi
exit "$failed"
