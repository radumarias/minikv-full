#!/usr/bin/env python3
"""The first gate: no function of the product may be more tangled than the limit.

    scripts/complexity.py [folder]          default: crates/minikv/src

Cyclomatic complexity counts the ways through a function: 1, plus 1 for each `if`, loop, `&&`,
`||`, `?` and match arm, except for `_`. The tool is lizard (pip install lizard==1.26.2).
An agent that gets a red answer here simplifies the function and runs the tests again. After
three failed tries it stops and asks a person.

A function may stay over the limit only with a reason in human/complexity-exceptions.json, like
{"function": "parse", "file": "crates/minikv/src/x.rs", "up_to": 12, "reason": "..."}.
The list is in human/, because a person decides about exceptions. Each entry covers one function.
"""
import json, sys
from pathlib import Path

import lizard

LIMIT = 10
ROOT = Path(__file__).resolve().parent.parent


def functions(folder):
    for path in sorted((ROOT / folder).rglob("*.rs")):
        for f in lizard.analyze_file(str(path)).function_list:
            yield str(path.relative_to(ROOT)), f.name, f.start_line, f.cyclomatic_complexity


def main():
    found = sorted(functions(sys.argv[1] if len(sys.argv) > 1 else "crates/minikv/src"), key=lambda f: -f[3])
    allowed = {(e["file"], e["function"]): e for e in json.loads((ROOT / "human/complexity-exceptions.json").read_text())}
    bad = 0
    for file, name, line, ways in found:
        if ways <= LIMIT:
            continue
        exception = allowed.pop((file, name), None)
        if exception and ways <= exception["up_to"] and exception.get("reason"):
            print(f"{file}:{line}: {name} has {ways}, allowed: {exception['reason']}")
            continue
        bad += 1
        print(f"{file}:{line}: {name} has {ways}, the limit is {LIMIT}")
    total = sum(f[3] for f in found)
    print(f"{len(found)} functions, the highest has {found[0][3]}, the average {total / len(found):.1f}, {bad} over the limit of {LIMIT}")
    sys.exit(bad > 0)


main()
