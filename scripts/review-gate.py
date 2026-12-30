#!/usr/bin/env python3
"""Red until the right people have looked at this change. The rules are in human/REVIEW-RULES.md.

    scripts/review-gate.py [base] [branch]       default: main and the present branch

It reads timeline/reviews/<branch>.json, which the reviewing agent writes, and
human/reviews/<branch>.md, which only the human role can write. A person has to look when
* the agent rates risk or criticality as medium or high, or says so;
* a file from human/always-risky.json changed, moved or went away;
* three attempts failed;
* a decision or a limit changed, or a test got weaker.

A contract that was accepted with this change needs no second yes: the page in human/changes/ is the yes.
What was built from it still goes through all of the above.

Take this script and the list from main, so that a change can't loosen its own gate: `git show main:scripts/review-gate.py`.
"""
import fnmatch, json, re, subprocess, sys
from pathlib import Path

ROOT = Path(subprocess.run(["git", "rev-parse", "--show-toplevel"], capture_output=True, text=True, check=True).stdout.strip())
NOT_PRODUCT = ("timeline/", "human/reviews/")
# A test loses something when one of these goes away, or when one of those comes in.
CHECKING = re.compile(r"assert|ensure!|#\[test\]|panic!|prop_assert|\.expect\(|matches!")
SKIPPING = re.compile(r"#!?\[(ignore|cfg|should_panic)|\bif false\b")


# Part of an accepted contract, if the change brings a page in human/changes/ that says so.
ACCEPTED_WITH = ("human/contracts/", "human/changes/", "human/sources/", "human/acceptance/", "human/rules.json")


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, errors="replace", check=True).stdout


def names(*args):
    """The files that a diff names. Without -z git puts a name with an accent in quotes, and then no pattern fits it."""
    return [name for name in git("diff", "--no-renames", "--name-only", "-z", *args).split("\0") if name]


def from_base(base, file):
    found = subprocess.run(["git", "show", f"{base}:{file}"], cwd=ROOT, capture_output=True, text=True)
    return found.stdout if found.returncode == 0 else (ROOT / file).read_text()


def failed_attempts(base):
    """Every failed attempt that any commit of this change recorded, also when a later one removed it."""
    added = git("log", "--format=", "-p", f"{base}..HEAD", "--", "timeline/attempts")
    return len({l for l in added.splitlines() if l.startswith("+{") and '"ok": false' in l})


def weaker_tests(base):
    paths = ["crates/minikv/tests", "crates/testkit", "human/acceptance", "fuzz/fuzz_targets"]
    lost, name = [], ""
    for line in git("-c", "core.quotePath=false", "diff", "--text", "--no-renames", "-U0", f"{base}...HEAD", "--", *paths).splitlines():
        if line.startswith("--- "):
            name = line[6:]
        elif line.startswith("-") and CHECKING.search(line) or line.startswith("+") and SKIPPING.search(line):
            lost.append(f"{name}: {line.strip()[:90]}")
    return lost


def reasons(base, record):
    changed = names(f"{base}...HEAD")
    new = names("--diff-filter=A", f"{base}...HEAD")
    accepted = any(re.match(r"human/changes/\d{4}-", f) and "\n## Accepted" in (ROOT / f).read_text() for f in new)
    if record.get("person_needed"):
        yield f"the reviewing agent asks for one: {record.get('why_person', '')}"
    for what in ("risk", "criticality"):
        if record[what] != "low":
            yield f"the {what} is {record[what]}: {record['why_' + what]}"
    for rule in json.loads(from_base(base, "human/always-risky.json"))["paths"]:
        for file in fnmatch.filter(changed, rule["glob"]):
            yield f"{file} changed: {rule['why']}"
    for file in changed:
        if file.startswith("human/") and not file.startswith("human/reviews/") and not (accepted and file.startswith(ACCEPTED_WITH)):
            yield f"{file} changed, and that is a person's"
    if (n := failed_attempts(base)) >= 3:
        yield f"{n} attempts failed"
    for loss in weaker_tests(base):
        yield f"a test may have got weaker in {loss}"


def main():
    base = sys.argv[1] if len(sys.argv) > 1 else "main"
    branch = sys.argv[2] if len(sys.argv) > 2 else git("branch", "--show-current").strip()
    name = branch.replace("/", "-")
    path = ROOT / f"timeline/reviews/{name}.json"
    if not path.exists():
        sys.exit(f"Not reviewed yet: there is no timeline/reviews/{name}.json")
    record = json.loads(path.read_text())
    for what in ("risk", "criticality"):
        if record.get(what) not in ("low", "medium", "high") or not record.get(f"why_{what}"):
            sys.exit(f"The review gives no {what} with a reason")
    if not re.fullmatch(r"[0-9a-f]{40}", record.get("commit", "")) or record["commit"] not in git("rev-list", "HEAD").split():
        sys.exit("The review has to name the full ID of the commit that was read, and it has to be part of this branch")
    role = git("log", "-1", "--format=%(trailers:key=Role,valueonly)", "--", str(path)).strip()
    if not role.startswith("reviewer"):
        sys.exit(f"The review was written by the role '{role or 'none'}', and not by a reviewer")
    later = [f for f in names(record["commit"], "HEAD") if not f.startswith(NOT_PRODUCT)]
    if later:
        sys.exit(f"Changed after the review of {record['commit'][:7]}: {', '.join(later[:6])}. It has to be looked at again.")
    print(f"Risk {record['risk']}, criticality {record['criticality']}, reviewed at {record['commit'][:7]}")
    why = list(reasons(base, record))
    if not why:
        return print("No person has to look. Merge it when the other checks are green.")
    print("A person has to look, because")
    for w in why[:12]:
        print(f"  * {w}")
    answer = ROOT / f"human/reviews/{name}.md"
    if not answer.exists():
        sys.exit(f"No person has looked yet: there is no human/reviews/{name}.md")
    yes = re.search(r"^\*\*Approved\*\* at `?([0-9a-f]{7,40})", answer.read_text(), re.M)
    if not yes:
        sys.exit(f"A person looked and didn't approve it. A yes is a line that starts with **Approved** at <commit> in human/reviews/{name}.md")
    if not record["commit"].startswith(yes[1]):
        sys.exit(f"The person approved {yes[1]}, but the review is about {record['commit'][:7]} now. Ask again")
    print(f"and one approved it: human/reviews/{name}.md")


main()
