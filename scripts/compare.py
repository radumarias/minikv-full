#!/usr/bin/env python3
"""This version against the one on main: the same answers, each other's files, and the cost.

    scripts/compare.py [how many random stories]       default: 300

* Answers: random stories of commands that both versions know, each in a folder of its own. stdout and exit code must be the same.
* Files: what the old version left, the new one must read, and it must say the same as the old one.
* Cost: instructions, counted by valgrind, for a load of 2,000 lines, a get, a scan and a compact. More than 5 percent more is red.

Some changes are meant to differ. Then human/intended-differences.json names the check ("answers", "files" or "cost"), the command,
the rule and the change that wanted it, like {"check": "cost", "call": "load", "rule": "S9 v1", "change": "0002-name"}.
Only a person adds an entry. It counts until it is merged: the next change is compared with a version that has the difference already.
"""
import json, os, random, re, shutil, subprocess, sys, tempfile
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
LIMIT = 1.05
work = Path(tempfile.mkdtemp())


def git(*args):
    return subprocess.run(["git", *args], cwd=ROOT, capture_output=True, text=True, check=True).stdout.strip()


def build(folder, target):
    subprocess.run(["cargo", "build", "--release", "-q", "--bin", "minikv"], cwd=folder, check=True, env=os.environ | {"CARGO_TARGET_DIR": str(target)})
    return target / "release/minikv"


def both():
    base = git("merge-base", "main", "HEAD")
    if base == git("rev-parse", "HEAD") and not git("status", "--porcelain", "crates"):
        sys.exit("this is main, so there is nothing to compare")
    old = work / "old"
    old.mkdir()
    tar = subprocess.run(["git", "archive", base], cwd=ROOT, capture_output=True, check=True).stdout
    subprocess.run(["tar", "-x", "-C", str(old)], input=tar, check=True)
    print("the version on main:", git("log", "-1", "--format=%h %s", base))
    return build(old, ROOT / ".prev/target"), build(ROOT, ROOT / "target"), old


def intended(old):
    read = lambda p: json.loads(p.read_text()) if p.exists() else []
    before = read(old / "human/intended-differences.json")
    return {(d["check"], d["call"]) for d in read(ROOT / "human/intended-differences.json") if d not in before}


def run(program, folder, args, stdin=b""):
    done = subprocess.run([program, folder, *args], input=stdin, capture_output=True, timeout=60)
    return done.returncode, done.stdout


def story(rng):
    """Commands with their stdin. Few keys, so that they meet."""
    key = lambda: rng.choice(["a", "b", "ab", "milk", "x" * 1024, "ä", "k%d" % rng.randrange(6)])
    value = lambda: rng.choice(["", "1", "two words", " x ", "v" * rng.randrange(3000), "é\u2028"])
    line = lambda: rng.choice(["put %s %s", "put %s %s", "del %s", "compact"])
    for _ in range(rng.randrange(1, 25)):
        what = rng.choice(["put", "put", "del", "get", "scan", "compact", "load"])
        if what == "put":
            yield [what, key(), value()], b""
        elif what in ("del", "get"):
            yield [what, key()], b""
        elif what == "load":
            lines = [l % ((key(), value()) if l.count("%") == 2 else (key(),) if "%" in l else ()) for l in (line() for _ in range(rng.randrange(8)))]
            yield [what], "".join(l + "\n" for l in lines).encode()
        else:
            yield [what], b""


def answers(old, new, stories, ok):
    different = {}
    for seed in range(stories):
        a, b = work / f"a{seed}", work / f"b{seed}"
        for args, stdin in story(random.Random(seed)):
            left, right = run(old, a, args, stdin), run(new, b, args, stdin)
            if left != right:
                different.setdefault(("answers", args[0]), f"story {seed}: `{args[0]}` said {left[1][:60]} with {left[0]}, and says {right[1][:60]} with {right[0]} now")
                break
        else:
            if a.exists():
                said = run(old, a, ["scan"])
                shutil.copytree(a, work / f"c{seed}")
                if run(new, work / f"c{seed}", ["scan"]) != said:
                    different.setdefault(("files", "scan"), f"story {seed}: the store that the old version left reads differently now")
                if run(new, work / f"c{seed}", ["put", "next", "1"])[0]:
                    different.setdefault(("files", "put"), f"story {seed}: the store that the old version left takes no write now")
        for folder in (a, b, work / f"c{seed}"):
            if folder.exists():
                shutil.rmtree(folder)
    return report(different, ok, f"{stories} stories: the same answers, and the old files are read")


def cost(old, new, ok):
    if not shutil.which("valgrind"):
        sys.exit("valgrind is missing, so nobody knows the cost")
    lines = "".join(f"put key{i % 500} {'v' * (i % 90)}\n" for i in range(2000)).encode()
    different = {}
    folders = {old: work / "cost-old", new: work / "cost-new"}
    for args, stdin in ((["load"], lines), (["get", "key7"], b""), (["scan"], b""), (["compact"], b"")):
        count = {}
        for program, folder in folders.items():
            said = subprocess.run(
                ["valgrind", "--tool=callgrind", f"--callgrind-out-file={work}/out", str(program), str(folder), *args], input=stdin, capture_output=True)
            count[program] = int(re.search(rb"Collected : (\d+)", said.stderr)[1])
        ratio = count[new] / count[old]
        print(f"  {args[0]}: {count[old]:,} instructions before, {count[new]:,} now, {ratio:.3f}")
        if ratio > LIMIT:
            different[("cost", args[0])] = f"`{args[0]}` needs {ratio:.2f} times the instructions, the limit is {LIMIT}"
    return report(different, ok, f"no command costs over {LIMIT} times as much")


def report(different, ok, fine):
    bad = 0
    for what, text in different.items():
        print(("  meant to differ: " if what in ok else "  RED: ") + text)
        bad += what not in ok
    if not bad:
        print("  ok:", fine)
    return bad


def main():
    old, new, folder = both()
    ok = intended(folder)
    print("== the same answers and readable files")
    bad = answers(old, new, int(sys.argv[1]) if len(sys.argv) > 1 else 300, ok)
    print("== cost")
    bad += cost(old, new, ok)
    sys.exit(bad > 0)


main()
