> **HUMAN PART, AI-SIMULATED.**
> Everything in this folder would normally be written and decided by a person. Here an AI plays the person. Every page says so in its first line.

# The human parts

The method has one rule that everything else leans on: **the agent that writes the
code never owns the definition of "correct"**. This folder is that definition.

| Folder | What it holds | When the person writes it |
|---|---|---|
| `contracts/` | What each part takes in, gives back and must never break | Before any code |
| `acceptance/` | Tests the author agent never sees | Before any code |
| `decisions/` | What was decided when a check failed: is the code wrong, or the rule? | Each time a check fails |
| `changes/` | One page for each accepted change: the brief, the guesses with the answers, the clashes, the examples and the yes | Before the code of that change |
| `reviews/` | The answer for a change that a person has to look at | Before it is merged |
| `sources/` | Where each word was said, so that it can be traced back | When something is accepted |

## How the line is kept

* Every file here opens with the banner above.
* Every commit carries a `Role:` trailer. `Role: human (AI-simulated)` is the only
  role that may touch this folder.
* `scripts/check-boundary.sh` fails when a commit with any other role changes a file
  in `human/`. An agent that wants a rule changed has to ask.
