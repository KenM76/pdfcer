#!/usr/bin/env bash
# Mutation-test only the Rust lines changed since <base> (default origin/main),
# in the crates those lines belong to. Advisory, not a gate (X163).
#
#   tools/mutants-on-diff.sh [base]
#
# A "MISSED" mutant on a line a new test claims to cover means that test
# passes with the code broken: its fixture does not reach the path. Fix the
# test, not the mutant. "CAUGHT" and "unviable" are fine.
#
# Needs `cargo mutants` on PATH (cargo-mutants, MIT). One mutant builds at a
# time (-j 1) to keep the machine usable; expect minutes per crate.
set -euo pipefail
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "$ROOT"
base="${1:-origin/main}"
diff_file="$(mktemp)"
trap 'rm -f "$diff_file"' EXIT
git diff "$base" -- '*.rs' >"$diff_file"
mapfile -t crates < <(git diff --name-only "$base" -- '*.rs' |
    sed -n 's#^crates/\([^/]*\)/.*#\1#p' | sort -u)
if [ "${#crates[@]}" -eq 0 ]; then
    echo "mutants-on-diff: no Rust change under crates/ since $base"
    exit 0
fi
status=0
for c in "${crates[@]}"; do
    printf '\n=== %s\n' "$c"
    cargo mutants --in-diff "$diff_file" -p "$c" -j 1 || status=$?
done
exit "$status"
