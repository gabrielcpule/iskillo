#!/usr/bin/env bash
# Checks that the agent docs lost nothing when AGENTS.md's per-module reference
# moved to docs/architecture/ (#114), and that their links lead somewhere.
#
#   scripts/check-agents-docs.sh               run both checks (CI runs this)
#   scripts/check-agents-docs.sh --terms FILE  print FILE's backticked terms
#
# 1. Every term in scripts/agents-docs-terms.txt (each backticked path, file
#    name, identifier or command the old AGENTS.md cited) must still appear,
#    word for word, in AGENTS.md or a docs/architecture/*.md file. If you
#    renamed or removed one on purpose, change or drop its line in that list
#    in the same commit.
# 2. Every relative link in AGENTS.md, docs/agents/*.md and
#    docs/architecture/*.md must lead to a file or folder in the repository.
#
# The list was made with:
#   git show 0fdb0b3:AGENTS.md > /tmp/old.md
#   scripts/check-agents-docs.sh --terms /tmp/old.md > scripts/agents-docs-terms.txt
set -euo pipefail

# Backticked spans outside fenced code blocks, one per line, each once.
terms_of() {
  awk '/^```/ { fenced = !fenced; next } !fenced' "$1" |
    grep -o '`[^`]*`' |
    sed 's/^`//; s/`$//' |
    awk 'length($0) > 0 && !seen[$0]++'
}

if [ "${1:-}" = "--terms" ]; then
  terms_of "${2:?--terms needs a file}"
  exit 0
fi

cd "$(dirname "$0")/.."
failed=0

# 1. Terms. The docs are joined into one line so a term a paragraph wraps
#    still counts.
docs=$(cat AGENTS.md docs/architecture/*.md | tr '\n' ' ')
missing=0
while IFS= read -r term; do
  [ -n "$term" ] || continue
  case "$docs" in
    *"$term"*) ;;
    *)
      echo "missing: \`$term\` is in neither AGENTS.md nor docs/architecture/*.md"
      missing=$((missing + 1))
      ;;
  esac
done < scripts/agents-docs-terms.txt
if [ "$missing" -gt 0 ]; then
  echo "$missing term(s) from scripts/agents-docs-terms.txt are missing."
  echo "Put each back where a pointer from AGENTS.md reaches it, or, if it was renamed or removed on purpose, change its line in that list."
  failed=1
fi

# 2. Relative links: [text](target), skipping web, mail and same-page links.
for file in AGENTS.md docs/agents/*.md docs/architecture/*.md; do
  dir=$(dirname "$file")
  while IFS= read -r target; do
    case "$target" in
      http://* | https://* | mailto:* | '#'*) continue ;;
    esac
    path=${target%%#*}
    if [ ! -e "$dir/$path" ]; then
      echo "broken link: $file links to $target, which isn't there"
      failed=1
    fi
  done < <(grep -o '\]([^)[:space:]]*)' "$file" | sed 's/^](//; s/)$//')
done

if [ "$failed" -eq 0 ]; then
  echo "Agent docs: every term is still there and every relative link resolves."
fi
exit "$failed"
