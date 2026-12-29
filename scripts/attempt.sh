#!/usr/bin/env bash
# Runs the first gate and all tests, and records the result as one attempt.
#
#   scripts/attempt.sh <name of the change>
#
# The agent that writes the code runs this each time it believes the change is done. Every run is
# added to timeline/attempts/<name>.jsonl, so the number of failed attempts is a count and not a memory.
set -uo pipefail
cd "$(dirname "$0")/.."
part=${1:?usage: scripts/attempt.sh <name of the change>}
run() { cargo test --workspace --no-fail-fast 2>&1; }
log=$(mktemp)
start=$(date +%s)
# The first gate. The tests run all the same, so that one attempt shows everything that is wrong.
{ scripts/complexity.py && echo "test complexity ... ok" || echo "test complexity ... FAILED"; } | tee "$log"
run | tee -a "$log"
python3 - "$log" "$part" "$start" <<'PY'
import json, re, sys, time, os
log, part, start = open(sys.argv[1]).read(), sys.argv[2], int(sys.argv[3])
failed = sorted(set(re.findall(r"^test (\S+) \.\.\. FAILED", log, re.M)))
passed = len(re.findall(r"^test \S+ .*\.\.\. ok", log, re.M))
built = not re.search(r"^error(\[E\d+\])?: (?!test failed|\d+ target)", log, re.M)
highest = re.search(r"the highest has (\d+)", log)
os.makedirs("timeline/attempts", exist_ok=True)
path = f"timeline/attempts/{part}.jsonl"
n = sum(1 for _ in open(path)) + 1 if os.path.exists(path) else 1
entry = dict(part=part, attempt=n, at=time.strftime("%Y-%m-%dT%H:%M:%SZ", time.gmtime()),
             seconds=int(time.time()) - start, built=built, passed=passed, failed=failed,
             highest_complexity=int(highest[1]) if highest else None,
             ok=built and not failed and passed > 0)
open(path, "a").write(json.dumps(entry) + "\n")
print(f"\nattempt {n} on {part}: {'ok' if entry['ok'] else 'FAILED'}, {passed} passed, failed: {failed or 'none'}")
sys.exit(0 if entry["ok"] else 1)
PY
