---
name: check-contract
description: Find where a new or changed contract contradicts what the project already has. Use before a contract is accepted and before any code, in a session that didn't write the contract.
---

# Check the contract

Finding a contradiction now costs a sentence. Finding it in the code costs a day.

**You need:** the proposed contract, the brief and the criteria. You didn't write them.

Read the proposal, then everything it could touch: `human/contracts/`, `human/decisions/`, earlier `human/changes/`, `docs/RULES.md` and the code of the rules involved. Look for:

* **Against another rule:** both can't hold at the same time. Show a case in which they collide.
* **Against a decision:** something was decided before, and this quietly undoes it.
* **Against itself:** the brief, the contract and the criteria say different things.
* **Against the code:** files, messages or limits that exist already and wouldn't fit. Can the version before this one read what the new one writes?
* **Holes:** a case that the rules leave open and that will come up.

You may run the code to see what it does today. Two things go into lists of their own: faults that the code has already, and guesses that are
in the proposal's own list, unless one of them collides with something.

For each finding: the two places, linked, the case that shows it, how sure you are, and the choice the person has. **You don't choose.** Don't pad the list: "no contradiction found, I read these files" is a
good answer. Put the result into the issue, or hand it over in writing.

**Done when** a person could decide each point without reading any code.
