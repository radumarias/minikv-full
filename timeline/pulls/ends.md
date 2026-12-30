# Keys that end by themselves

Issue: [0002-ends](../../issues/0002-ends.md). Contract: [Store](../../human/contracts/store.md), S14 and S15, and version 2 of S1, S4, S5 and S7.

Before: what was stored stayed until somebody replaced or deleted it.

After: `put K V ttl SECONDS`, as a command or as a line of a `load`, stores a value that is gone by itself after that time. Older stores work as before, and without `ttl` the files are the same as before, byte by byte.

The moment of the end stands beside the value on the disk. Each command looks at the clock once and leaves out what has ended.

**How.** A new kind of record holds the end. The part "A key that ends" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) shows where the clock is looked at. The choices are in [CHOICES.md](../../docs/CHOICES.md).

**Failed attempts:** 0.

**Undo:** there is no flag. Who doesn't say `ttl` gets the same answers and files as before, but for lines of a `load` that end with ` ttl ` and digits. A store with keys that end can't be read by the version before, until they are gone and somebody says `compact`.
