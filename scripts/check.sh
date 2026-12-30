#!/usr/bin/env bash
# Everything that has to be green, in steps.
#
#   scripts/check.sh quick    role boundary, complexity, rules and links, lint, every ordinary test
#   scripts/check.sh deep     what takes longer: fuzzing, Miri, long simulations
#   scripts/check.sh compare  this version against the one on main: answers, each other's files, cost
#
# Each run adds a line to timeline/check-times.tsv: which, start, end, seconds, green or red.
set -euo pipefail
cd "$(dirname "$0")/.."
say() { printf '\n== %s\n' "$*"; }
quick() {
  say "role boundary"; scripts/check-boundary.sh main
  say "complexity"; scripts/complexity.py
  say "rules, links and sources"; scripts/contracts.py check; scripts/contracts.py recorded human/rules.json
  say "lint"; cargo clippy --workspace --all-targets -q -- -D warnings
  say "unit, integration, property, differential and end-to-end tests"; cargo test --workspace -q
}
deep() {
  # A program for long simulations of crashes, if there is one: `dst <what> <first seed> <how many>` in crates/testkit.
  if [[ -f crates/testkit/src/bin/dst.rs ]]; then say "simulated crashes"; cargo run --release -q -p testkit --bin dst -- store 0 20000; fi
  say "simulated groups of nodes"; cargo run --release -q -p testkit --bin dst -- nodes 0 1500
  say "simulated repairs"; cargo run --release -q -p testkit --bin dst -- repairs 0 40000
  say "simulated groups that begin twice"; cargo run --release -q -p testkit --bin dst -- histories 0 300
  # The tests that touch no real files, by name, one on each line.
  if [[ -s scripts/miri-tests.txt ]]; then
    say "undefined behavior (Miri)"
    for t in $(cat scripts/miri-tests.txt); do MIRIFLAGS="-Zmiri-disable-isolation" cargo +nightly miri test -q -p minikv --test "$t"; done
  fi
  # Models of what several computers agree on: each tla/<Name>.tla with its tla/<Name>.cfg.
  if compgen -G "tla/*.cfg" >/dev/null; then
    say "models (TLA+)"
    for c in tla/*.cfg; do (cd tla && java -XX:+UseParallelGC -jar "${TLA_JAR:-$HOME/tla2tools.jar}" -workers 2 -metadir "$(mktemp -d)" -config "${c#tla/}" "$(basename "${c%.cfg}").tla"); done
  fi
  if [[ -d fuzz ]]; then
    say "fuzzing, ${FUZZ_SECONDS:-20} seconds for each target"
    for t in $(cargo +nightly fuzz list); do cargo +nightly fuzz run "$t" -- -max_total_time="${FUZZ_SECONDS:-20}" -verbosity=0; done
  fi
}
compare() {
  if [[ -z $(git ls-tree main crates/minikv/src) ]]; then echo "main has no program yet, so there is nothing to compare with"; return; fi
  scripts/compare.py
}
what=${1:-}
case $what in quick|deep|compare) ;; *) echo "usage: scripts/check.sh quick|deep|compare"; exit 2 ;; esac
start=$(date +%s) result=red
mkdir -p timeline
trap 'end=$(date +%s); printf "%s\t%s\t%s\t%s\t%s\n" "$what" "$(date -u -d @$start +%FT%TZ)" "$(date -u -d @$end +%FT%TZ)" $((end - start)) "$result" >>timeline/check-times.tsv' EXIT
$what
result=green
