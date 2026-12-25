#!/usr/bin/env bash
#
# public-api-snapshot.sh -- dump, and diff, the public API of the workspace's
# library crates, from rustdoc JSON.
#
# Needs a NIGHTLY toolchain (rustdoc's JSON output is unstable). It is not
# pinned to a date: tools/public-api-dump.py refuses any JSON whose
# format_version it was not written against (currently 61), so a nightly that
# changes the schema fails loudly instead of producing a wrong diff. To pin
# one anyway: PDFCER_API_TOOLCHAIN=nightly-2026-07-29.
#
# Usage:
#   tools/public-api-snapshot.sh dump OUTDIR [CRATE...]
#       One OUTDIR/<crate>.txt per crate, one sorted line per public item.
#       No CRATE arguments = every library crate under crates/ except the CLI.
#   tools/public-api-snapshot.sh diff DIR_A DIR_B
#       Compare two dumps; exit 0 when identical, 1 with a diff otherwise.
#   tools/public-api-snapshot.sh check [CRATE...]
#       Dump twice into scratch directories and compare: exit 0 when the dump
#       is deterministic for every crate, 1 (with the diff) when it is not.
#
# Every crate is documented with --all-features, so items behind a Cargo
# feature are in the snapshot. rustdoc's own diagnostics are not hidden.
#
# Typical use around a refactor:
#   tools/public-api-snapshot.sh dump /tmp/api-before
#   ... change code ...
#   tools/public-api-snapshot.sh dump /tmp/api-after
#   tools/public-api-snapshot.sh diff /tmp/api-before /tmp/api-after
#
# Set CARGO_TARGET_DIR to keep the doc build out of the default target dir.

set -euo pipefail
cd "$(dirname "$0")/.."
TC="${PDFCER_API_TOOLCHAIN:-nightly}"

cmd="${1:-}"
case "$cmd" in
dump)
  out="${2:?usage: public-api-snapshot.sh dump OUTDIR [CRATE...]}"
  shift 2
  mkdir -p "$out"
  crates=("$@")
  if [ "${#crates[@]}" -eq 0 ]; then
    for d in crates/*/; do
      n="$(basename "$d")"
      [ "$n" = "pdfcer-cli" ] && continue
      [ -f "$d/src/lib.rs" ] && crates+=("$n")
    done
  fi
  target="${CARGO_TARGET_DIR:-target}"
  for c in "${crates[@]}"; do
    cargo "+$TC" rustdoc -q -p "$c" --lib --all-features -- -Z unstable-options --output-format json \
      || { echo "public-api-snapshot: rustdoc failed for $c" >&2; exit 2; }
    python -I tools/public-api-dump.py "$target/doc/${c//-/_}.json" > "$out/$c.txt"
  done
  echo "public-api-snapshot: ${#crates[@]} crate(s) dumped to $out"
  ;;
diff)
  a="${2:?usage: public-api-snapshot.sh diff DIR_A DIR_B}"
  b="${3:?usage: public-api-snapshot.sh diff DIR_A DIR_B}"
  diff -ru "$a" "$b" && echo "public-api-snapshot: identical"
  ;;
check)
  shift
  one="$(mktemp -d)"
  two="$(mktemp -d)"
  trap 'rm -rf "$one" "$two"' EXIT
  "$0" dump "$one" "$@"
  "$0" dump "$two" "$@"
  diff -ru "$one" "$two" && echo "public-api-snapshot: dump is deterministic"
  ;;
*)
  sed -n '3,36p' "$0" >&2
  exit 2
  ;;
esac
