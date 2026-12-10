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
# 3. Every relative link in AGENTS.md, docs/agents/*.md,
#    docs/architecture/*.md and the project skills (.claude/skills/*/SKILL.md)
#    must lead to a file or folder in the repository, and a link to a heading
#    (`file.md#heading`, `#heading`) to a heading that file has, by GitHub's
#    anchor rules.
# 4. Project skills (#109). Every `.claude/skills/<name>/SKILL.md` AGENTS.md
#    names must exist, and every skill folder must be named in AGENTS.md (the
#    root rules list keeps the names there). Each SKILL.md starts with YAML
#    frontmatter holding `name:` equal to its folder's name (lower case
#    letters, digits and single hyphens, at most 64 characters) and a
#    one-line `description:`; it and any `when_to_use:` together are at most
#    1,536 characters (counted as UTF-8 characters: the cut-off of Claude
#    Code's skill listing). Every repository path it names must exist: a
#    word whose part before the first `/` is a top-level file or folder git
#    tracks or would track (`scripts/preflight.sh`, `AGENTS.md`), with any
#    `#heading` dropped and a leading placeholder folder (`<wt>/`) read as
#    the checkout. Words starting with `/` (outside the repository) or
#    holding `<`, `>`, `*`, `$`, `{` or `}` (patterns), and paths git ignores
#    (`app/ui/node_modules`, made by a build) are skipped. Without git the
#    check fails, saying so.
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
for file in AGENTS.md docs/agents/*.md docs/architecture/*.md .claude/skills/*/SKILL.md; do
  [ -f "$file" ] || continue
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

# 4. Project skills.
# frontmatter FILE: prints "name<TAB>value", "description<TAB>value" and
# "when_to_use<TAB>value" for the frontmatter's top-level keys, or
# "bad<TAB>why" when the file doesn't start with a closed `---` block.
frontmatter() {
  awk '
    function value(line) {
      sub(/^[a-z_-]+:[ \t]*/, "", line)
      sub(/[ \t]+$/, "", line)
      first = substr(line, 1, 1)
      if (length(line) > 1 && (first == "\"" || first == "\047") && substr(line, length(line)) == first)
        line = substr(line, 2, length(line) - 2)
      return line
    }
    NR == 1 { if ($0 != "---") { print "bad\tit does not start with a --- line"; exit } next }
    $0 == "---" { closed = 1; exit }
    /^name:/ { print "name\t" value($0) }
    /^description:/ { print "description\t" value($0) }
    /^when_to_use:/ { print "when_to_use\t" value($0) }
    END { if (NR > 0 && !closed) print "bad\tits frontmatter has no closing --- line" }' "$1"
}

skills_failed=0
skill_fail() {
  echo "skill: $1"
  skills_failed=1
}

# chars TEXT: TEXT's length in characters, for UTF-8 text (LC_ALL=C makes
# ${#TEXT} count bytes): every byte but UTF-8 continuation bytes.
chars() {
  printf '%s' "$1" | tr -d '\200-\277' | wc -c | tr -d ' '
}

named=$(grep -o '\.claude/skills/[A-Za-z0-9._-]*/SKILL\.md' AGENTS.md | sort -u || true)
for path in $named; do
  [ -f "$path" ] || skill_fail "AGENTS.md names $path, which isn't there"
done

# Top-level files and folders git tracks or would track (not target/ or
# node_modules/): a word starting with one of them is a repository path.
# Without git (or outside a checkout) the paths can't be told apart: that
# fails the check, saying why, and skips the path checks.
top=
if ! command -v git >/dev/null 2>&1; then
  skill_fail "git isn't on PATH, so the paths the skills name can't be checked; install git and run this again"
elif ! top=$(git ls-files --cached --others --exclude-standard 2>/dev/null); then
  top=
  skill_fail "git can't list this repository's files (is this a git checkout?), so the paths the skills name can't be checked"
else
  top=$(printf '%s\n' "$top" | sed 's,/.*,,' | sort -u)
fi

for folder in .claude/skills/*/; do
  [ -d "$folder" ] || continue
  folder=${folder%/}
  name=${folder##*/}
  file=$folder/SKILL.md
  if [ ! -f "$file" ]; then
    skill_fail "$folder has no SKILL.md"
    continue
  fi
  case "$root" in
    *"$file"*) ;;
    *) skill_fail "AGENTS.md doesn't name $file; list it there (and its phrase in scripts/agents-root-rules.txt)" ;;
  esac

  meta=$(frontmatter "$file")
  bad=$(printf '%s\n' "$meta" | awk -F '\t' '$1 == "bad" { print $2; exit }')
  if [ -n "$bad" ]; then
    skill_fail "$file: $bad"
    continue
  fi
  fm_name=$(printf '%s\n' "$meta" | awk -F '\t' '$1 == "name" { print $2; exit }')
  fm_description=$(printf '%s\n' "$meta" | awk -F '\t' '$1 == "description" { print $2; exit }')
  fm_when=$(printf '%s\n' "$meta" | awk -F '\t' '$1 == "when_to_use" { print $2; exit }')
  if [ "$fm_name" != "$name" ]; then
    skill_fail "$file: its frontmatter name is \"$fm_name\", not its folder's name \"$name\""
  fi
  if ! printf '%s\n' "$name" | grep -Eq '^[a-z0-9]+(-[a-z0-9]+)*$' || [ "${#name}" -gt 64 ]; then
    skill_fail "$file: the name \"$name\" isn't lower case letters, digits and single hyphens, at most 64 characters"
  fi
  case "$fm_description" in
    '' | '>' | '|' | '>-' | '|-')
      skill_fail "$file: its frontmatter needs a one-line description: what it does and when to use it"
      ;;
    *)
      listed=$(($(chars "$fm_description") + $(chars "$fm_when")))
      if [ "$listed" -gt 1536 ]; then
        skill_fail "$file: its description and when_to_use have $listed characters together; Claude Code's skill listing cuts them at 1,536"
      fi
      ;;
  esac

  # Words that can be paths: runs of path characters, trailing . and : cut.
  while IFS= read -r word; do
    word=${word%%#*}
    while :; do
      case "$word" in
        *. | *:) word=${word%?} ;;
        *) break ;;
      esac
    done
    case "$word" in
      '<'*'>/'*) word=${word#*>/} ;; # <wt>/Cargo.toml: a path in the checkout
    esac
    case "$word" in
      '' | /* | *'<'* | *'>'* | *'*'* | *'$'* | *'{'* | *'}'*) continue ;; # patterns; / starts a path outside the repository
    esac
    [ -n "$top" ] || continue
    first=${word%%/*}
    printf '%s\n' "$top" | grep -qxF -- "$first" || continue
    git check-ignore -q --no-index -- "${word%/}/" && continue
    [ -e "$word" ] || skill_fail "$file names $word, which isn't in the repository"
  done < <(tr -c 'A-Za-z0-9._/#<>*${}~+=@-' '\n' < "$file" | awk 'length($0) > 0 && !seen[$0]++')
done
if [ "$skills_failed" -ne 0 ]; then
  echo "Each project skill is .claude/skills/<name>/SKILL.md, named in AGENTS.md, with name and description in its frontmatter and only paths that exist."
  failed=1
fi

if [ "$failed" -eq 0 ]; then
  echo "Agent docs: every term and root rule is still there, every relative link and heading link resolves, and every project skill is listed, well formed and names only paths that exist."
fi
exit "$failed"
