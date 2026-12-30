---
name: build-change
description: Build an accepted contract, tests first, until every check passes. Use for "build this", "implement the contract" or any code change in this project.
---

# Build it

**You need:** an accepted contract. No accepted contract, no code: go to `write-contract`. Bugs and tooling need only an issue. Read the brief in `human/changes/` as well as the contract. If they disagree, stop and ask.

1. Go on from the branch with the accepted contract. For a bug, branch from `main`. Write the tests first, from the contract: examples, properties for the rules, and an end-to-end test if a person would notice the change. Each names its rule. Run them against stubs that do nothing: they must build and fail. Commit them (`Role: tester (AI)`).
   **Several computers that have to agree** need two things more, because tests of the real program see too few orders of events. First a small model in TLA+ (`tla/`) of who decides what and what is safe when, checked before the code; change the model to have a known mistake once, and see that the checker finds it. Then a simulation in `dst`: the real code of all of them in one process, with a clock and a network from a seed, lost, late and repeated messages, stops, crashes and power cuts, and a check after each run that the answers fit one order. For that the code that decides must not touch the network, the clock or the disk by itself.
2. Write the code. Plain and small, names from the contract, `// rule: X1 v1` above what carries a rule out. Behind a flag unless the contract says otherwise.
3. **When you believe it is finished**, run `scripts/attempt.sh <name of the change>`. That counts as an attempt; what you run before doesn't. The order of the gates: complexity, then the tests. When it is green, run
   `scripts/check.sh compare`, the comparison with `main`. Red there is a failed attempt too.
4. Red? Fix the code and try again. **After three failed attempts stop** and tell the person what fails, what you tried and what you think is wrong. Many attempts on one rule usually mean that the rule is unclear.
5. A test that seems wrong stays as it is, unless you wrote it for this very change and it measures the wrong thing. Then correct it and say so in the text of the change. For any other one, make everything else pass and report the rule, the case and your reason.
6. Run `scripts/contracts.py write`, `scripts/check.sh quick` and `scripts/check.sh deep`. Write `timeline/pulls/<branch>.md`: what was, what is now, how, the number of failed attempts, and the issue.
7. A hidden test failed? You get only the rule's ID. Read the rule again, not the test. That is an attempt too.
8. Hand over to `review-change` in another session. Its findings are yours to fix.

**Never:** change `human/`, also not to write down an answer of the person (the session that talked with them does it), weaken a test, look for the hidden tests, raise a limit, or add an exception to a check.

**Done when** every check is green, the review is done and, if the review allows it, the change is merged and its issue marked as done.
