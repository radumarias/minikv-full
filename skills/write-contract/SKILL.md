---
name: write-contract
description: Turn a wish into a contract a person can accept. Use when someone describes something new or different they want, in writing or by talking, before any code.
---

# Write the contract

**You need:** a brief from a person. A few sentences are enough: what they want, for whom, one or two examples. A person may also bring a full contract; then only check it for gaps.

1. **Listen.** If something is missing that you can't guess safely, ask one question at a time, the most important first. Stop asking as soon as a sensible guess would do.
2. **Look at what exists:** `human/contracts/`, `human/decisions/`, `docs/RULES.md`. Use the names that are already there.
3. **Use the issue** in `issues/`, or write one. It holds the brief in the person's words, and gets the acceptance criteria and the link to the contract.
4. **Write the contract** in the form of [example.md](example.md): goal, models and calls, rules, constraints, when things fail, out of scope. A new part gets a new page and a `.toml`; copy the fields from
   [example.toml](example.toml). A small change edits the page it belongs to. If the change also touches another part, edit that page too: it is all one proposal until it is accepted.
   * Every rule has an ID, a version and a name, and could be shown wrong by one example. "Fast" is not a rule. "Within 1 second" is.
   * A changed rule gets the next version. Never reuse an ID.
   * Write the calls so that somebody who can't read code understands them, each with an everyday example.
   * Only what a test can show gets an ID. A promise about later changes goes into the constraints.
   * Say why, if the change isn't behind a flag. Say what happens when things fail, and what the change does to files that already exist.
5. **Write the acceptance criteria** as *given, when, then*, with real values. Three to eight, each with the ID of its rule. They become the hidden tests. If a rule
   can't be tested yet, say so there.
6. **List your guesses:** everything the brief didn't say and you filled in. This list is what the person really has to read. The most expensive guess comes first. The list goes into the issue.
7. Run `scripts/contracts.py write`, so that the diagram and the tables are there to read. The generated test won't build until the code exists.
8. **Run `check-contract`** in another session and add what it found.
9. **Read it back:** a few sentences, then the guesses, then the clashes. Ask for a yes or for corrections. Silence, "hm" or "looks interesting" is no yes.
10. **When they accept:** write `human/changes/<issue>-<name>.md` with the brief, their key words as quotes, the guesses, the corrections, who accepted it and when, and the criteria. Add a source to `human/sources/`. Run
   `scripts/contracts.py accept <source>` and `scripts/contracts.py write`. Commit all of it with `Role: human`.
   This is still the session that talked with the person. If you go on to write the code yourself, you no longer change these files: a later answer needs the person's own commit or another session.
11. **A rule that has to change later** gets a new version next to the recorded one, and a note in the same page of `human/changes/`: what was open, what the person said. Code and tests that name the old version turn red until they follow.

**Done when** the contract is on a branch, `scripts/contracts.py check` complains only about code and tests that don't exist yet, and the person said yes.
