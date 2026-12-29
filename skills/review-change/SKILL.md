---
name: review-change
description: Review a finished change, rate its risk and decide whether a person has to look. Use when a change is ready to merge, always in a session that didn't write it.
---

# Review it

You owe the author nothing. The rules are in `human/REVIEW-RULES.md`. Read them first, then the brief, then the contract, then the diff.

1. **Compare the contract with the brief:** does it promise less than the person asked for? A bug fix has no brief of its own, then compare with the issue. If so, the code, the tests and the hidden tests all agree on the same mistake, and nobody else will notice.
   **Look for what the checks can't say:** a rule that is met by luck, code that names a rule and doesn't follow it, a design that will hurt later, a comment that is wrong, something nobody asked for. Look for bugs too, also the kind from
   `human/decisions/` in other places. Show the case that breaks and say how sure you are. "I found nothing" is a fine result.
2. **Rate** risk and criticality as low, medium or high, each with its reason. Risk: how likely it breaks something. Criticality: how bad that is, going by what the changed
   file protects and not by the file itself. Medium counts as risky. For the files in `human/always-risky.json` criticality is at least medium.
3. **Write it down** in `timeline/reviews/<branch>.json`, with slashes in the branch's name as dashes, and commit it with `Role: reviewer (AI)`. The findings name every accepted text that changed in this branch under the role `human`, so that the person can spot one they never agreed to. The checks believe that role:

   ```json
   {"commit": "<the commit you read>", "risk": "low", "why_risk": "...", "criticality": "low", "why_criticality": "...", "findings": ["..."], "person_needed": false, "why_person": "..."}
   ```

4. **Bugs go back to the author.** Write the record anyway. After the fix you look again, and the record names the new commit.
5. **Low and no person needed:** when every check is green, merge it and mark the issue as done.
6. **A person is needed:** put what they have to decide on top, in two or three sentences that need no code: what changes for users, what could go wrong, what you would do. Their answer goes into `human/reviews/<branch>.md` with `Role: human`. A yes is a line
   that starts with `**Approved** at <the commit you read>`. It counts for that commit only.

`scripts/review-gate.py` checks all of this, and stays red until the right people have looked.

**Done when** the record is on the branch and the change is merged, or waits for a person who knows exactly what for.
