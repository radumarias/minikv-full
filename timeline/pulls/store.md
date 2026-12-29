# The store

Issue: [0001-store](../../issues/0001-store.md). Contract: [Store](../../human/contracts/store.md).

Before: there was no program, only the description of how it is used.

After: `minikv` keeps keys and values in a folder. What it answered with `ok` is there after a kill or a loss of power, and it refuses to answer from a damaged file.

It is one file to which every write is added, and two pages at its beginning that say in turn how much of it counts.

**How.** [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) has the way of a write and what may be found after a kill. The choices that the contract left open are in [CHOICES.md](../../docs/CHOICES.md).

**Failed attempts:** 0.

**Undo:** there is no flag, because it is the first version. It is undone by not using it.

**Not done here:** `scripts/check.sh compare` has nothing to compare with yet, because `main` has no program. The script `scripts/compare.py` that it calls after this change doesn't exist yet, so the next change has to bring it.
