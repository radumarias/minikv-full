# Repair

Issue: [0008-repair](../../issues/0008-repair.md). Contract: [Store](../../human/contracts/store.md), S21 and S22, version 3 of S1, version 2 of S3, S11, S13 and S18, version 4 of S15, and [Nodes](../../human/contracts/nodes.md), version 3 of N9.

Before: once a store was damaged, every command ended with exit code 3, and there was no way on.

After: `minikv <dir> repair` makes it what it was right after the last write before the damage, prints the number of that write, and says on stderr what is lost. The damaged file stays in the folder as `minikv.damaged-1`, or with the next free number. If no moment is sure, it ends with 3 and changes nothing.

**How.** The records say what the store held, and the first record of a file says now which number it had. Files of earlier versions don't have that record. There the number comes from the pages, or from counting the records behind the damage. "A repair" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) has more, and the choices are in [CHOICES.md](../../docs/CHOICES.md).

**How it was tried out.** Random stores are damaged in random ways and repaired, half of the time with a kill, an error or a loss of power in the middle (`dst repairs`). What is right comes from the file before the damage, which a simple reader of its own reads. The same check runs for every byte behind the two pages and every length, and for whatever the fuzzer finds.

**An older test that changed.** `without_a_time_the_files_are_the_same_as_before` in `crates/minikv/tests/ends.rs` compared the bytes of the files with those of the first version. The person allowed it to ask whether an earlier version can go on. It still compares the bytes, but for the new first record, and reads both files the way the first version did. The comments in all tests name the new versions of the rules.

**What it costs.** 43 bytes in each file. A `repair` needs as much free room as the damaged file has.

**What the first review found.** A file that was put aside and then protected against writing stopped the next `repair`, because it was opened for writing. It is only read now, and a name that belongs to anything else is left alone. The second name of the damaged file came before the new file was written, so a `repair` that was killed could leave one file under two names for a while. It comes last now. And a copy that the user had made already is made safe before it counts.

**Failed attempts:** 1. The second build was handed over with a red `quick`: the lint didn't like how a new test writes the rights of a file. The note with it said that `quick` was green, because it had been written before the check had ended, and nobody had looked at the result. That was wrong. Only the way the number is written changed.

**Undo:** the command is the switch. Every earlier version goes on with the files, and a `compact` by one of them takes the new record out again.
