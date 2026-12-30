# The files stay small by themselves

Issue: [0004-tidy](../../issues/0004-tidy.md). Contract: [Store](../../human/contracts/store.md), S18 and S19, version 2 of S12 and version 3 of S15.

Before: the file with the data grew with every write until somebody said `compact`.

After: every command that writes keeps the files small. They have at most twice the bytes that they would have after a `compact`, and 2 MB more. The answers are the same as before.

A write that would make the file too big makes a new file with everything that is there after it, and that takes the place of the old one in one step.

**How.** The part "When the file gets too big" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) shows it. The choices are in [CHOICES.md](../../docs/CHOICES.md).

**The cost:** a `load` with a million lines that overwrites a hundred thousand keys again and again took 1.0 seconds and left 135 MB. It takes 2.1 seconds and leaves 25 MB now.

**Failed attempts:** 1. All checks and hidden tests were green, but the review found that a store that stays open let its files get far too big after its tidying had failed once: it waited for a certain length of the file, also when that file was long gone. Now that belongs to the file and is forgotten with it.

**Undo:** there is no flag, because the user wants it from now on, without settings. The files are the ones that earlier versions know, so each of them can go on with a tidied store as before.
