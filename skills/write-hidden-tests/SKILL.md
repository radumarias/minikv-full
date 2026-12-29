---
name: write-hidden-tests
description: Turn a change's acceptance criteria into tests that the coding agent never sees. Use after a contract was accepted, always in a session of its own that will not write the code.
---

# Write the hidden tests

**You need:** the accepted contract and `human/changes/<issue>-<name>.md`. You work from these alone. If code for the change exists already, don't read it: your tests have to come from what was asked and not from what was built.

1. Work in a clone of your own. Put the tests into `human/acceptance/<change>.rs` there, using only calls and commands that the contract names.
2. One test for each criterion, named after its rule, with `// rule: X1 v1` above it. Add a few cases of your own that the contract implies and that somebody in a hurry would get wrong: the edge, the restart, the second time.
3. The tests must build against the contract's calls. Where those don't exist yet, stub them locally and don't commit the stubs. Every test
   has to fail on a stub that does nothing. Then check them against a throwaway version that works, and plant a few mistakes in it: each should be caught. For that you may read the code as it is before the change. Never commit a stub.
4. Don't test how something is done, only what the contract promises. If the contract leaves something open, don't test it. Report it.
5. Write the SHA-256 of the file into `human/acceptance/COMMITMENT.md` on the branch of the change, so that nobody can change the tests later without it showing.
6. A person checks one thing: does each test say the same as its criterion? List them side by side, in plain words, **for the person only**. Not in the issue, because the coding agent reads it. Commit the promise with `Role: hidden tester (AI)`.

You run them with `scripts/hidden.sh` on the finished change and pass on only the IDs of the rules that failed. After the last review the file joins the change.

**Done when** the tests are ready, the hash is recorded and the person has the list. Say which promises no test can see from outside, so that the reviewer reads the code for them. Tell the coding agent nothing about the cases.
