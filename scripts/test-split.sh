#!/usr/bin/env bash
# Run Rust tests in several processes at the same time.
#
# `cargo test` runs all tests of a crate as threads of one process. Many of
# ours start other programs, and then those threads hold each other up: the
# core crate took four minutes, most of it waiting. Split, it takes about one.
#
# Usage: scripts/test-split.sh <what you would give to `cargo test`>
#   scripts/test-split.sh -p owlroom --all-features
set -euo pipefail

THREADS=2
PER_PART=120

cores="$(getconf _NPROCESSORS_ONLN)"
# Two thirds of the cores: some tests have time limits.
jobs=$(((cores + 2) / 3))

work="$(mktemp -d)"
trap 'rm -rf "$work"' EXIT

cargo test "$@" --no-run --message-format=json-render-diagnostics >"$work/built"

# One line for each test program: its package's folder, and the program. Cargo
# also names the ordinary programs that the tests start.
sed -nE '/"test":true\},"features"/s/.*"manifest_path":"([^"]*)\/Cargo\.toml".*"executable":"([^"]+)".*/\1\t\2/p' \
  "$work/built" >"$work/programs"
[ -s "$work/programs" ] || { echo "no test programs were built" >&2; exit 1; }

n=0
while IFS=$'\t' read -r folder program; do
  n=$((n + 1))
  (cd "$folder" && "$program" --list --format terse) |
    sed -n 's/: test$//p' >"$work/$n.names"
  # Neighbours are often slow together, so deal them out like cards.
  parts=$((($(wc -l <"$work/$n.names") + PER_PART - 1) / PER_PART))
  for ((part = 0; part < parts; part++)); do
    awk -v parts="$parts" -v part="$part" 'NR % parts == part' \
      "$work/$n.names" >"$work/$n-$part.part"
    printf '%s\n%s\n' "$folder" "$program" >"$work/$n-$part.program"
  done
done <"$work/programs"

# shellcheck disable=SC2317 # xargs calls it
run_part() {
  local part="${1%.part}" folder program
  { read -r folder; read -r program; } <"$part.program"
  # Test names have no spaces.
  # shellcheck disable=SC2046
  (cd "$folder" && "$program" --exact --test-threads "$THREADS" $(cat "$part.part")) \
    >"$part.log" 2>&1 || touch "$part.failed"
}
export -f run_part
export THREADS

# shellcheck disable=SC2016 # the inner shell expands it
find "$work" -name '*.part' -print0 | xargs -0 -P "$jobs" -I{} bash -c 'run_part "$1"' _ {}

awk '/^test result:/ { passed += $4; failed += $6; ignored += $8 }
  END { printf "%d passed, %d failed, %d ignored\n", passed, failed, ignored }' "$work"/*.log
status=0
for failed in "$work"/*.failed; do
  [ -e "$failed" ] || continue
  status=1
  log="${failed%.failed}.log"
  if grep -q '^test result:' "$log"; then
    sed -n '/^failures:$/,$p' "$log"
  else # the program broke off
    cat "$log"
  fi
done
exit "$status"
