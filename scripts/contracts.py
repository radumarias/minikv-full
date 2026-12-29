#!/usr/bin/env python3
"""Keeps contracts, code and tests in step.

    scripts/contracts.py check     what scripts/check.sh runs
    scripts/contracts.py write     makes the generated parts again
    scripts/contracts.py accept    records the text of new rules and new versions; the human role runs it

The contract is human/contracts/<part>.md. Its models and calls come from <part>.toml next to it, which
is the one place where they are written down. From there this script makes:

* the class diagram and the tables in <part>.md, for people;
* crates/minikv/tests/api.rs, which doesn't compile when the code has other types.
* docs/RULES.md: for each rule, the code and the tests that name it;
* human/sources/README.md: who asked for what, and where they said it.

`check` is red when
* a generated part is old, or the code has something public that no contract mentions;
* the text of a rule changed and its version didn't, or anything else on a page of the contract;
* a rule depends on another one that has a newer version now, so nobody has looked at it again;
* a rule has no code or no test that names it, or a test names no rule;
* code or a test names an old version of a rule, or one that doesn't exist;
* a link in a Markdown file leads nowhere, or a rule or decision has no source.

A name in the code looks like `// rule: S4 v1, S3 v1`, right above the function. When all tests of a file check
the same rules, `//! rule: S4 v1` at its top says it once.
"""
import hashlib, json, re, subprocess, sys, tomllib
from collections import defaultdict
from pathlib import Path

ROOT = Path(__file__).resolve().parent.parent
CONTRACTS = ROOT / "human/contracts"
RULES_JSON = ROOT / "human/rules.json"
API_TEST = ROOT / "crates/minikv/tests/api.rs"
TABLE = ROOT / "docs/RULES.md"
BEGIN, END = "<!-- made from {} by scripts/contracts.py, don't edit -->", "<!-- end of the generated part -->"
RULE = re.compile(r'^\* <a id="(?P<anchor>\w+)"></a>\*\*(?P<id>[A-Z]+\d+) v(?P<v>\d+) (?P<name>[^*]+?)\.\*\* (?P<text>.*(?:\n  .*)*)', re.M)
LINKS_LINE = re.compile(r"^\s*\*(Depends on|Replaces|Decided in|Asked for in):\*.*$", re.M)
MARKER = re.compile(r"(?://!?|\\\*|#) rule: (.+)$")
NEEDS = re.compile(r"\[([A-Z]+\d+) v(\d+)\]\([^)]*\)")
NAMED = re.compile(r"([A-Z]+\d+) v(\d+)")
errors = []


def error(where, what):
    errors.append(f"{where}: {what}")


def rel(path):
    return str(path.relative_to(ROOT))


# --- the rules in the contracts -------------------------------------------------------------

def rules():
    found = {}
    for path in sorted(CONTRACTS.glob("*.md")):
        for m in RULE.finditer(path.read_text()):
            text = " ".join(LINKS_LINE.sub("", m["text"]).split())
            if m["anchor"] != m["id"].lower():
                error(rel(path), f"the anchor of {m['id']} should be {m['id'].lower()}")
            if m["id"] in found:
                error(rel(path), f"{m['id']} is there twice")
            found[m["id"]] = dict(v=int(m["v"]), name=m["name"], file=path, text=text, hash=digest(f"{m['name']}. {text}"), needs=NEEDS.findall(m["text"]))
        for line in re.findall(r"^\W*(?:<a[^>]*></a>)?\*\*[A-Z]{1,2}\d+.*$", RULE.sub("", path.read_text()), re.M):
            error(rel(path), f"this looks like a rule, but not in the right form: {line[:70]}")
    return found


def digest(text):
    return hashlib.sha256(text.encode()).hexdigest()[:16]


def pages():
    """Everything on a page that isn't a rule: limits, layouts, answers, what is out of scope."""
    found = {}
    for path in sorted(CONTRACTS.glob("*.md")):
        text = path.read_text()
        if not (m := re.search(r"^Page version (\d+)\.", text, re.M)):
            error(rel(path), "has no page version")
            continue
        rest = " ".join(LINKS_LINE.sub("", RULE.sub("", text)).replace(m[0], "").split())
        found[path.name] = dict(v=int(m[1]), name="the page around the rules", file=path, hash=digest(rest), needs=[])
    return found


def check_versions(found):
    known = json.loads(RULES_JSON.read_text()) if RULES_JSON.exists() else {}
    for id, rule in (found | pages()).items():
        entry = known.get(id, {}).get(f"v{rule['v']}")
        if not entry:
            error(rel(rule["file"]), f"{id} v{rule['v']} was never accepted. A person accepts it: scripts/contracts.py accept")
        elif entry["hash"] != rule["hash"]:
            error(rel(rule["file"]), f"the text of {id} changed, but it still says v{rule['v']}. A new text is a new version")
        if (newest := max((int(v[1:]) for v in known.get(id, {}) if v != "dropped"), default=0)) > rule["v"]:
            error(rel(rule["file"]), f"{id} is back at v{rule['v']}, but v{newest} was accepted after it")
        for other, v in rule["needs"]:
            if other in found and found[other]["v"] != int(v):
                error(rel(rule["file"]), f"{id} builds on {other} v{v}, which is at v{found[other]['v']} now. Is {id} still right?")
    for id in known.keys() - found.keys() - pages().keys():
        if "dropped" not in known[id]:
            error("human/rules.json", f"{id} is gone from the contracts. Say in which decision it was dropped")


def accept(found, source):
    found = found | pages()
    known = json.loads(RULES_JSON.read_text()) if RULES_JSON.exists() else {}
    for id, rule in found.items():
        entry = known.setdefault(id, {}).setdefault(f"v{rule['v']}", {})
        if entry.get("hash", rule["hash"]) != rule["hash"]:
            sys.exit(f"{id} v{rule['v']} was accepted with another text. Give it a new version.")
        if "hash" not in entry:
            entry.update(hash=rule["hash"], source=source)
            print(f"accepted {id} v{rule['v']}: {rule['name']}")
    order = lambda id: (id.endswith(".md"), re.sub(r"\d", "", id), int(re.sub(r"\D", "", id) or 0))
    RULES_JSON.write_text(json.dumps({id: known[id] for id in sorted(known, key=order)}, indent=1) + "\n")


def recorded(file):
    """What `main` has recorded never changes and never goes away. A new text is a new version beside the old one.

    The same holds for what an earlier commit of this branch has recorded, merges included. One exception: when two
    branches use the same number, the one that comes second has to take the next one. Then main has that number,
    and what main has recorded is compared above.
    """
    git = lambda *args: subprocess.run(["git", *args], capture_output=True, text=True, cwd=ROOT)
    at = lambda commit: json.loads(git("show", f"{commit}:human/rules.json").stdout or "{}")
    if git("rev-parse", "-q", "--verify", "main").returncode:
        sys.exit("can't read main, so nobody knows what it has recorded. Is there a branch main?")
    now = json.loads(file.read_text())
    # Without --full-history git leaves out the side of a merge that didn't win.
    own = git("rev-list", "--full-history", "main..HEAD", "--", "human/rules.json").stdout.split()
    main = at("main")
    lost = lambda then: [f"{id} {v}" for id, versions in then.items()
                         for v, entry in versions.items() if now.get(id, {}).get(v) != entry]
    if gone := lost(main):
        sys.exit(f"{', '.join(gone)}: main has recorded this, and it says something else here or is gone")
    taken = {f"{id} {v}" for id, versions in main.items() for v in versions}
    if gone := sorted({one for commit in own for one in lost(at(commit))} - taken):
        sys.exit(f"{', '.join(gone)}: an earlier commit of this branch has recorded this, and it says something else now or is gone")
    print("ok: everything that was recorded is still there")


# --- where code and tests name rules --------------------------------------------------------

def names():
    """(rule, version, kind, file, line, function) for each name in the code, the tests and the model."""
    places = [("code", "crates/minikv/src/**/*.rs"), ("test", "crates/minikv/tests/*.rs"), ("test", "fuzz/fuzz_targets/*.rs"),
              ("simulation", "crates/testkit/src/*.rs"), ("hidden test", "human/acceptance/*.rs"), ("model", "tla/*.tla")]
    for kind, pattern in places:
        for path in sorted(ROOT.glob(pattern)):
            lines = path.read_text().splitlines()
            for i, line in enumerate(lines):
                if not (m := MARKER.search(line)):
                    continue
                below = next((l for l in lines[i + 1:] if l.strip() and not l.strip().startswith(("//", "#["))), "")
                near = lines[i + 1:i + 6]
                if kind == "test" and "//!" not in line and "fuzz" not in str(path) and not any("#[test]" in l for l in near):
                    error(f"{rel(path)}:{i + 1}", "names a rule, but there is no test under it")
                    continue
                name = re.search(r"\b(?:fn|struct|enum|const|impl|mod)\s+(\w+)", below) or re.search(r"(\w+)", below)
                shown = "proof" if path.name == "proofs.rs" else kind
                if not NAMED.findall(m[1]):
                    error(f"{rel(path)}:{i + 1}", "this names no rule. It looks like `// rule: S4 v1`")
                for id, v in NAMED.findall(m[1]):
                    yield id, int(v), shown, path, i + 1, name[1] if name else path.stem


def check_names(found, named):
    for id, v, kind, path, line, _ in named:
        if id not in found:
            error(f"{rel(path)}:{line}", f"{id} is no rule")
        elif v != found[id]["v"]:
            error(f"{rel(path)}:{line}", f"follows {id} v{v}, but the contract is at v{found[id]['v']}")
    for id, rule in found.items():
        kinds = {kind for i, _, kind, *_ in named if i == id}
        if "code" not in kinds:
            error(rel(rule["file"]), f"no code names {id}")
        if "test" not in kinds:
            error(rel(rule["file"]), f"{id} has no test")


def check_tests_name_rules():
    """Every test says which rule it checks."""
    for path in [*sorted((ROOT / "crates/minikv/tests").glob("*.rs")), *sorted((ROOT / "human/acceptance").glob("*.rs"))]:
        lines = path.read_text().splitlines()
        whole_file = any(l.startswith("//!") and MARKER.search(l) for l in lines)
        for i, line in enumerate(lines):
            if line.strip().startswith("#[ignore"):
                error(f"{rel(path)}:{i + 1}", "a test that never runs")
            if path == API_TEST or line.strip() != "#[test]" or whole_file:
                continue
            above = i - 1
            while above >= 0 and lines[above].strip().startswith(("//", "#[")):
                if MARKER.search(lines[above]):
                    break
                above -= 1
            else:
                below = next(l for l in lines[i:] if "fn " in l)
                error(f"{rel(path)}:{i + 1}", f"{re.search(r'fn (\w+)', below)[1]} names no rule")


# --- the models and the calls ---------------------------------------------------------------

def parts():
    return [(p, tomllib.loads(p.read_text())) for p in sorted(CONTRACTS.glob("*.toml"))]


def cell(text):
    return text.replace("|", "\\|").strip()


def diagram(api):
    """For people, so it says what a thing is and not how Rust writes it."""
    out = ["```mermaid", "classDiagram"]
    word = lambda s: re.sub(r"[^\w ,.-]", "", s)
    for t in api.get("type", []):
        out.append(f"  class {t['name']} {{")
        if t.get("kind") in ("enum", "trait"):
            out.append(f"    <<{'one of' if t['kind'] == 'enum' else 'given from outside'}>>")
        out += [f"    {word(f['says'])}" for f in t.get("field", [])]
        out += [f"    {v['name']}" for v in t.get("variant", [])]
        out += [f"    {c['name']}({', '.join(word(a) for a in c.get('takes', []))})" for c in api.get("call", []) if c.get("on") == t["name"]]
        out.append("  }")
        out += [f"  {t['name']} --> {u['name']} : {word(u['says'])}" for u in t.get("uses", [])]
    return "\n".join(out + ["```"]) if api.get("type") else ""


def const_value(c):
    """A number, or a list of names: `names = ["a", "b"]`."""
    return c["value"] if "names" not in c else ", ".join(f"`{n}`" for n in c["names"]) or "empty"


def const_check(c):
    """The names themselves are compared, because a count wouldn't notice one that is swapped for another."""
    if "names" not in c:
        return f"{c['name']} == {c['value'].replace(',', '_')}"
    return " && ".join([f"{c['name']}.len() == {len(c['names'])}"] + [f'matches!({c["name"]}[{i}].as_bytes(), b"{n}")' for i, n in enumerate(c["names"])])


def tables(api):
    out = []
    for t in api.get("type", []):
        rows = [(f"`{f['name']}`", f["says"]) for f in t.get("field", [])] + [(f"`{v['name']}`", v["says"]) for v in t.get("variant", [])]
        out.append(f"**{t['name']}:** {t['says']}\n")
        if rows:
            out += ["| Part | What it is |" if t.get("field") else "| One of | When |", "|---|---|"] + [f"| {a} | {cell(b)} |" for a, b in rows] + [""]
    if api.get("const"):
        out += [f"| Fixed {'list' if all('names' in c for c in api['const']) else 'number'} | Value | What for |", "|---|---:|---|"] + [f"| `{c['name']}` | {const_value(c)} | {cell(c['says'])} |" for c in api["const"]] + [""]
    if api.get("call"):
        out += ["| Call | Takes | Returns | Errors | For example |", "|---|---|---|---|---|"]
        for c in api["call"]:
            on = f"{c['on']}." if c.get("on") else ""
            out.append(f"| `{on}{c['name']}` | {cell(', '.join(c.get('takes', [])) or 'nothing')} | {cell(c['returns'])} | {cell(c.get('errors', 'none'))} | {cell(c['example'])} |")
        out.append("")
    if api.get("command"):
        out += ["| Say this | Answer | For example |", "|---|---|---|"] + [f"| `{cell(c['say'])}` | {cell(c['answer'])} | {cell(c['example'])} |" for c in api["command"]] + [""]
    return "\n".join(out)


def rust_for(api):
    """Rust that compiles only if the code has exactly these types and calls."""
    generic = {t["name"]: t["generic"] for t in api.get("type", []) if t.get("generic")}
    kinds = {t["name"]: t.get("kind", "struct") for t in api.get("type", [])}
    body = [f"mod {api['part']} {{", *(f"    use {u};" for u in api["use"]), ""]
    for c in api.get("const", []):
        body.append(f"    const _: () = assert!({const_check(c)});")
    for t in api.get("type", []):
        name, type_args = t["name"], f"<{generic[t['name']].split(':')[0]}>" if t["name"] in generic else ""
        bounds = f"<{generic[name]}>" if name in generic else ""
        if t.get("can"):
            body.append(f"    fn _{name.lower()}_can{bounds}() {{\n        fn needs<T: {' + '.join(t['can'])}>() {{}}\n        needs::<{name}{type_args}>();\n    }}")
        if t.get("field") and t.get("rust_fields", True):
            fields = [f["name"] for f in t["field"]]
            body.append(f"    fn _{name.lower()}_is(x: {name}) {{\n        let {name} {{ {', '.join(fields)} }} = x;")
            body += [f"        let _: {f['rust']} = {f['name']};" for f in t["field"]] + ["    }"]
        if t.get("variant"):
            body.append(f"    fn _{name.lower()}_is_one_of(x: {name}) {{\n        match x {{")
            for v in t["variant"]:
                inside = v.get("rust", [])
                if inside and isinstance(inside[0], list):
                    pattern = " { " + ", ".join(n for n, _ in inside) + " }"
                    lets = [f"let _: {ty} = {n};" for n, ty in inside]
                else:
                    pattern = f"({', '.join(f'x{i}' for i in range(len(inside)))})" if inside else ""
                    lets = [f"let _: {ty} = x{i};" for i, ty in enumerate(inside)]
                body.append(f"            {name}::{v['name']}{pattern} => {{ {' '.join(lets)} }}" if lets else f"            {name}::{v['name']} => {{}}")
            body.append("        }\n    }")
    by_type = defaultdict(list)
    for c in api.get("call", []):
        by_type[c.get("on")].append(c)
    for on, calls in by_type.items():
        if on is None:
            head, path = "fn _calls()", ""
        elif kinds.get(on) == "trait":
            head, path = f"fn _{on.lower()}_calls<T: {on}>()", "T::"
        elif on in generic:
            head, path = f"fn _{on.lower()}_calls<{generic[on]}>()", f"{on}::<{generic[on].split(':')[0]}>::"
        else:
            head, path = f"fn _{on.lower()}_calls()", f"{on}::"
        body.append(f"    {head} {{")
        body += [f"        let _: {c['rust']} = {path}{c['name']};" for c in calls] + ["    }"]
    body.append("}")
    return "\n".join(body)


def generated():
    """{file: text} for everything that comes from somewhere else."""
    out = {}
    code = ["//! Made from human/contracts/*.toml by scripts/contracts.py, don't edit.",
            "//!", "//! There is nothing to run here. It compiles only if the code has the types and calls of the",
            "//! contracts, so a difference stops the build.", "#![allow(dead_code, unused_imports, clippy::all)]", "#![cfg(not(loom))]"]
    for path, api in parts():
        page = path.with_suffix(".md")
        text = page.read_text()
        begin = BEGIN.format(path.name)
        if begin not in text or END not in text:
            error(rel(page), "has no place for the generated part")
            continue
        head, rest = text.split(begin, 1)
        tail = rest.split(END, 1)[1]
        out[page] = f"{head}{begin}\n\n" + "\n\n".join(filter(None, [diagram(api), tables(api)])).rstrip() + f"\n\n{END}{tail}"
        if any("rust" in c for c in api.get("call", [])) and not api.get("use"):
            error(rel(path), "has calls but no `use`, so nothing compares them with the code")
        if api.get("use"):
            code.append("\n" + rust_for(api))
    out[API_TEST] = "\n".join(code) + "\n"
    return out


def check_public(found_parts):
    """Public code that no contract mentions is code nobody asked for."""
    asked = defaultdict(set)
    for _, api in found_parts:
        for kind in ("type", "call", "const"):
            asked[api["part"]] |= {x["name"] for x in api.get(kind, [])}
        asked[api["part"]] |= set(api.get("also_public", []))
    for path in sorted((ROOT / "crates/minikv/src").glob("*.rs")):
        if path.stem in ("main", "lib", "proofs", "sync"):
            continue
        for i, line in enumerate(path.read_text().splitlines()):
            m = re.match(r"\s*pub (?:unsafe |const |async )*(?:fn|struct|enum|trait|const|type|static|mod) (\w+)", line)
            if m and m[1] not in asked[path.stem]:
                error(f"{rel(path)}:{i + 1}", f"{m[1]} is public, but no contract mentions it")


# --- sources --------------------------------------------------------------------------------

def sources():
    """Who asked for what, and where they said it. The files are the record, the page is made from them."""
    found = {}
    for path in sorted((ROOT / "human/sources").glob("*.json")):
        for s in json.loads(path.read_text()):
            missing = [k for k in ("id", "who", "tool", "where", "at", "about") if not s.get(k)]
            if missing or s["who"] not in ("person", "simulated") or not re.fullmatch(r"\d{4}-\d\d-\d\dT\d\d:\d\d(:\d\d)?Z", s["at"]):
                error(rel(path), f"{s.get('id', 'an entry')} is not complete: {', '.join(missing) or 'who or at'}")
            elif s["who"] == "person" and not s.get("quote"):
                error(rel(path), f"{s['id']} is from a person, but their words are missing")
            elif s["id"] in found:
                error(rel(path), f"{s['id']} is there twice")
            else:
                found[s["id"]] = s
    return found


def sources_page(found):
    out = ["# Sources", "", "Made by `scripts/contracts.py write` from the files next to it. Where each rule and decision comes from: who asked for it, in which tool, and in which message."]
    for who, title in (("person", "What the person said"), ("simulated", "What the simulated person decided")):
        entries = [s for s in found.values() if s["who"] == who]
        if entries:
            out += ["", f"## {title}", ""]
            if who == "person":
                out += ["Word for word.", ""]
        for s in entries:
            place = f"[{s['tool']}]({s['link']})" if s.get("link") else s["tool"]
            quote = f'<br>"{s["quote"]}"' if s.get("quote") else ""
            out.append(f'* <a id="{s["id"]}"></a>**{s["id"]}**, {s["at"][:16].replace("T", " ")} UTC, {place}, {s["where"]}: {s["about"]}{quote}')
    return "\n".join(out) + "\n"


def check_sources(found):
    known = json.loads(RULES_JSON.read_text()) if RULES_JSON.exists() else {}
    for id, versions in known.items():
        for v, entry in versions.items():
            if v != "dropped" and entry.get("source") not in found:
                error("human/rules.json", f"{id} {v} comes from {entry.get('source')}, which human/sources/ doesn't have")
    for path in [*sorted((ROOT / "human/decisions").glob("*.md")), *sorted((ROOT / "human/changes").glob("*.md"))]:
        if not re.search(r"\]\(\.\./sources/README\.md#", path.read_text()):
            error(rel(path), "doesn't say where it comes from")


# --- links ----------------------------------------------------------------------------------

def anchors(path):
    text = path.read_text()
    slug = lambda h: re.sub(r"[^\w\- ]", "", re.sub(r"\[([^]]*)\]\([^)]*\)", r"\1", h).strip().lower()).replace(" ", "-")
    return {slug(h) for h in re.findall(r"^#+ (.+)$", text, re.M)} | set(re.findall(r'<a id="([^"]+)"', text))


def check_links():
    skip = ("target", ".work", ".prev", "node_modules", "mutants.out")
    for path in sorted(ROOT.rglob("*.md")):
        if any(part in skip for part in path.relative_to(ROOT).parts):
            continue
        text = re.sub(r"```.*?```", "", path.read_text(), flags=re.S)
        for link in re.findall(r"\]\(([^)\s]+)\)", text):
            if re.match(r"[a-z]+:", link):
                continue
            file, _, anchor = link.partition("#")
            target = (path.parent / file).resolve() if file else path
            if not target.exists():
                error(rel(path), f"links to {link}, which isn't there")
            elif anchor and target.suffix == ".md" and anchor not in anchors(target):
                error(rel(path), f"links to {link}, but there is no such place in it")


# --- the table ------------------------------------------------------------------------------

def table(found, named):
    out = ["# Rules, code and tests", "", "Made by `scripts/contracts.py write`. For each rule: the code that carries it out and the tests that check it,",
           "as their own comments say. A hidden test shows up only as \"yes\", so that the agents that write code learn nothing from it.", "",
           "| Rule | Version | Code | Tests | Simulation, model or proof | Hidden test |", "|---|---:|---|---|---|---|"]
    for id, rule in found.items():
        cells = defaultdict(dict)
        for i, _, kind, path, line, name in named:
            if i == id:
                cells[kind].setdefault((name, rel(path)), line)
        show = lambda kind: "<br>".join(f"[{n}](../{p})" for n, p in cells[kind])
        heavy = "<br>".join(filter(None, [show("simulation"), show("model"), show("proof")]))
        out.append(f"| [{id}](../human/contracts/{rule['file'].name}#{id.lower()}) {rule['name']} | {rule['v']} | {show('code')} | {show('test')} | {heavy} | {'yes' if cells['hidden test'] else ''} |")
    return "\n".join(out) + "\n"


def main():
    what = sys.argv[1] if len(sys.argv) > 1 else "check"
    found = rules()
    if what == "recorded":
        return recorded(Path(sys.argv[2]))
    if what == "accept":
        if len(sys.argv) < 3:
            sys.exit("usage: scripts/contracts.py accept <source>     the ID of an entry in human/sources/")
        for path, text in generated().items():
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        return accept(rules(), sys.argv[2])
    named = list(names())
    said = sources()
    files = generated() | {TABLE: table(found, named), ROOT / "human/sources/README.md": sources_page(said)}
    for path, text in files.items():
        if what == "write":
            path.parent.mkdir(parents=True, exist_ok=True)
            path.write_text(text)
        elif not path.exists() or path.read_text() != text:
            error(rel(path), "is not what its source says. Run scripts/contracts.py write")
    check_versions(found)
    check_names(found, named)
    check_tests_name_rules()
    check_public(parts())
    check_sources(said)
    check_links()
    for e in errors:
        print(e)
    tests = sum(k == "test" for _, _, k, *_ in named)
    print(f"{len(found)} rules, named {len(named)} times, {tests} of them in tests. {len(errors)} problems")
    sys.exit(bool(errors))


main()
