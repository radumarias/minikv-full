# All or nothing

Issue: [0003-batch](../../issues/0003-batch.md). Contract: [Store](../../human/contracts/store.md), S16 and S17, and version 2 of S15.

Before: `load` carries out its lines one by one, so a kill can leave the first ones without the rest.

After: `batch` reads all its lines first and then makes all changes at once. Whatever goes wrong, all of them are there or none, and nobody else sees a part of them. One wrong line, and nothing happens.

The records of a batch are tied together in the file, so what a kill leaves of a batch doesn't count.

**How.** The part "A batch" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) shows it. The choices are in [CHOICES.md](../../docs/CHOICES.md).

**Failed attempts:** 0.

**Undo:** there is no flag, because the command is the switch. Who doesn't use it gets the same answers and files as before. The earlier versions can't read a store after a batch with more than one line, until this version has made a `compact`.
