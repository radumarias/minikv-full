#!/usr/bin/env bash
# Runs the hidden tests of a change. Only the session that wrote them has the file and runs this.
#
#   scripts/hidden.sh <file with the hidden tests>
#
# It prints the IDs of the rules that failed and nothing else, and only that goes to the session that writes the code.
# The names, the cases and the code of the tests stay hidden.
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
file=$1
work=$(mktemp -d)
# A name of its own each time, so that no test target can stand in for it.
name=hidden_$RANDOM$RANDOM
cp "$file" "crates/minikv/tests/$name.rs"
trap 'rm -f "crates/minikv/tests/$name.rs"' EXIT
if ! grep -q "$(sha256sum "$file" | cut -d' ' -f1)" human/acceptance/COMMITMENT.md; then
  echo "the hidden tests are not the ones that were promised in human/acceptance/COMMITMENT.md"; exit 1
fi
count=$(grep -c '#\[test\]' "$file")
if PROPTEST_FAILURE_PERSISTENCE=off cargo test -p minikv --test "$name" >"$work/log" 2>&1 && grep -q "^test result: ok. $count passed" "$work/log"; then
  echo "all $count hidden tests passed"; exit 0
fi
if ! grep -q '^test result' "$work/log"; then
  echo "the hidden tests don't build against this change. Its calls are not the ones in the contract"; exit 1
fi
echo "hidden tests failed for these rules:"
# A test's name starts with its rule, like s3_after_a_restart.
grep -oE '^    [a-z]+[0-9]+_' "$work/log" | tr -d ' _' | tr a-z A-Z | sort -u | sed 's/^/  /'
exit 1
