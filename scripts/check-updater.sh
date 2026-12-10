#!/usr/bin/env bash
# Checks iskillo's updater signatures against the public key the app ships
# (app/src-tauri/tauri.conf.json -> plugins.updater.pubkey). It reads only and
# prints key ids, never a signature or a key.
#
#   scripts/check-updater.sh sigs <file.sig>...
#       Each .sig was made with the private key whose public half the app has.
#       `tauri build` only warns when they differ; this fails.
#   scripts/check-updater.sh manifest <latest.json> <version> [<asset-ids>]
#       latest.json names <version>, lists every platform iskillo ships
#       (`platforms` below), points each one at exactly a release asset of
#       this repository
#       (https://api.github.com/repos/<repo>/releases/assets/<id>, as
#       tauri-action v1 writes it, nothing after the id), and each signature
#       was made with the app's key. With <asset-ids> (a file, one id per
#       line: the release's own assets), each id must be one of them.
#
# A minisign key or signature file (base64 in tauri.conf.json, a .sig file and
# latest.json) holds, on its second line, base64 of: algorithm (2 bytes), key
# id (8 bytes), then the key or signature. Matching key ids is the check
# `tauri build` warns about (crates/tauri-cli/src/bundle.rs in tauri-apps/tauri).
#
# Needs bash, base64, jq, od, awk, sed, head and tail: on every GitHub runner, and
# in Git Bash on Windows.
set -euo pipefail

repo_root=$(cd "$(dirname "$0")/.." && pwd)
config="$repo_root/app/src-tauri/tauri.conf.json"
releases="gabrielcpule/iskillo"
# The platforms the release builds: Linux only for v0.1 (#115). Add
# darwin-aarch64 and darwin-x86_64 with macOS, windows-x86_64 with Windows
# (docs/agents/releasing.md); app/src-tauri/tests/release_config.rs checks
# this list matches release.yml's matrix.
platforms=(linux-x86_64)

fail() {
  echo "check-updater: $*" >&2
  exit 1
}

# jq on Windows ends lines with CR; drop it.
jq_raw() { jq -r "$@" | tr -d '\r'; }

# The key id of a base64-encoded minisign key or signature file, in hex as
# minisign shows it (the 8 bytes read as a little-endian number).
key_id() {
  printf '%s' "$1" | base64 -d | sed -n 2p | tr -d '\r' | base64 -d | head -c 10 | tail -c 8 \
    | od -An -tx1 | awk '{ for (i = NF; i > 0; i--) printf "%s", toupper($i) }'
}

app_key_id() {
  local pubkey id
  pubkey=$(jq_raw '.plugins.updater.pubkey' "$config")
  id=$(key_id "$pubkey" 2>/dev/null) || fail "the app's updater pubkey isn't a minisign key"
  [ "${#id}" -eq 16 ] || fail "the app's updater pubkey isn't a minisign key"
  echo "$id"
}

check_sigs() {
  [ "$#" -gt 0 ] || fail "no .sig files given"
  local want got file
  want=$(app_key_id)
  for file in "$@"; do
    [ -f "$file" ] || fail "$file: not found"
    got=$(key_id "$(tr -d '\r\n' < "$file")" 2>/dev/null) || got=""
    [ "$got" = "$want" ] \
      || fail "$(basename "$file"): signed with key ${got:-?}, but the app trusts key $want"
    echo "ok  $(basename "$file") (key $got)"
  done
}

check_manifest() {
  [ "$#" -eq 2 ] || [ "$#" -eq 3 ] || fail "usage: manifest <latest.json> <version> [<asset-ids>]"
  local manifest=$1 version=${2#v} ids=${3:-} want got url id platform found
  [ -z "$ids" ] || [ -f "$ids" ] || fail "$ids: not found"
  [ -f "$manifest" ] || fail "$manifest: not found"
  want=$(app_key_id)

  found=$(jq_raw '.version' "$manifest")
  [ "${found#v}" = "$version" ] || fail "latest.json names version $found, not $version"

  for platform in "${platforms[@]}"; do
    jq -e --arg p "$platform" '.platforms[$p]' "$manifest" > /dev/null \
      || fail "latest.json has no $platform entry"
  done

  while IFS= read -r platform; do
    url=$(jq_raw --arg p "$platform" '.platforms[$p].url' "$manifest")
    id=${url#"https://api.github.com/repos/$releases/releases/assets/"}
    case "$id" in
      "$url" | "" | *[!0-9]*) fail "$platform: its download isn't exactly a release asset of $releases" ;;
    esac
    if [ -n "$ids" ] && ! tr -d '\r' < "$ids" | grep -qx "$id"; then
      fail "$platform: asset $id isn't one of this release's assets"
    fi
    got=$(key_id "$(jq_raw --arg p "$platform" '.platforms[$p].signature' "$manifest")" 2>/dev/null) \
      || got=""
    [ "$got" = "$want" ] || fail "$platform: signed with key ${got:-?}, but the app trusts key $want"
    echo "ok  $platform (key $got)"
  done < <(jq_raw '.platforms | keys[]' "$manifest")
}

case "${1:-}" in
  sigs) shift; check_sigs "$@" ;;
  manifest) shift; check_manifest "$@" ;;
  *) fail "usage: $0 sigs <file.sig>... | manifest <latest.json> <version> [<asset-ids>]" ;;
esac
