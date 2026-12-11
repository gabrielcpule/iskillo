#!/usr/bin/env bash
# Fails when a Linux build needs a newer glibc than it promises (#103).
#
#   scripts/check-glibc.sh <floor> <file or folder>...
#
# <floor> is the newest glibc the build may need, such as 2.35 (Ubuntu 22.04,
# Debian 12 has 2.36). Each argument is checked:
#   - an .AppImage: its own runtime, then every ELF file in its payload,
#     unpacked with the AppImage's `--appimage-extract` into a temporary
#     folder (the runtime unpacks; the app itself doesn't start);
#   - a .deb: every ELF file in it, unpacked with `dpkg-deb -x`;
#   - a folder: every ELF file in it;
#   - any other file: that file, which must be ELF.
# An ELF file's need is the newest GLIBC_x.y symbol version `objdump -T`
# lists for it. The script prints the newest need per argument and the files
# over the floor, and fails if none of the files needs glibc at all (a sign
# the check read nothing).
#
# Run in the release workflow's Linux build container, after the build
# (.github/workflows/release.yml). Needs bash, objdump (binutils), dpkg-deb
# for a .deb, find, od, sort -V, mktemp.
set -euo pipefail

fail() {
  echo "check-glibc: $*" >&2
  exit 1
}

[ "$#" -ge 2 ] || fail "usage: check-glibc.sh <floor> <file or folder>..."
floor=$1
shift
[[ "$floor" =~ ^[0-9]+\.[0-9]+$ ]] || fail "the floor must look like 2.35, not $floor"

work=$(mktemp -d)
trap 'rm -rf "$work"' EXIT

is_elf() {
  [ -f "$1" ] && [ ! -L "$1" ] && [ "$(head -c 4 "$1" | od -An -tx1 | tr -d ' \n')" = 7f454c46 ]
}

# The newest glibc an ELF file needs, or nothing (a static or non-glibc file).
glibc_need() {
  { objdump -T "$1" 2>/dev/null || true; } \
    | { grep -o 'GLIBC_[0-9][0-9.]*' || true; } | sed 's/^GLIBC_//' | sort -V | tail -n 1
}

# newer A B: A is a newer version than B.
newer() {
  [ "$1" != "$2" ] && [ "$(printf '%s\n%s\n' "$1" "$2" | sort -V | tail -n 1)" = "$1" ]
}

over=0
any=0

# check_files <label> <file>...: each ELF file's need against the floor.
check_files() {
  local label=$1 newest="" file need
  shift
  for file in "$@"; do
    is_elf "$file" || continue
    need=$(glibc_need "$file")
    [ -n "$need" ] || continue
    any=1
    if [ -z "$newest" ] || newer "$need" "$newest"; then newest=$need; fi
    if newer "$need" "$floor"; then
      echo "::error::$label: ${file#"$work"/} needs glibc $need, newer than $floor"
      over=1
    fi
  done
  echo "$label: needs glibc ${newest:-(none)} at most"
}

# check_tree <label> <folder>: every regular file in a folder.
check_tree() {
  local files=()
  mapfile -d '' files < <(find "$2" -type f -print0)
  check_files "$1" "${files[@]}"
}

for arg in "$@"; do
  case "$arg" in
    *.AppImage)
      [ -f "$arg" ] || fail "$arg isn't a file"
      check_files "$(basename "$arg") (runtime)" "$arg"
      dir="$work/appimage-$(basename "$arg")"
      mkdir -p "$dir"
      app=$(cd "$(dirname "$arg")" && pwd)/$(basename "$arg")
      (cd "$dir" && "$app" --appimage-extract >/dev/null) || fail "couldn't unpack $arg"
      [ -d "$dir/squashfs-root" ] || fail "$arg unpacked to nothing"
      check_tree "$(basename "$arg") (payload)" "$dir/squashfs-root"
      ;;
    *.deb)
      [ -f "$arg" ] || fail "$arg isn't a file"
      dir="$work/deb-$(basename "$arg")"
      dpkg-deb -x "$arg" "$dir" || fail "couldn't unpack $arg"
      check_tree "$(basename "$arg")" "$dir"
      ;;
    *)
      if [ -d "$arg" ]; then
        check_tree "$arg" "$arg"
      else
        is_elf "$arg" || fail "$arg isn't an ELF file"
        check_files "$arg" "$arg"
      fi
      ;;
  esac
done

[ "$any" = 1 ] || fail "no file given needs glibc; nothing was checked"
[ "$over" = 0 ] || fail "the build needs a newer glibc than $floor"
echo "check-glibc: every file needs glibc $floor or older"
