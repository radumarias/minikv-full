# 3. All or nothing

**Done.** It is merged: [the text of the change](../timeline/pulls/batch.md).

What the user wrote:

> Sometimes several changes belong together, for example when I move a customer from one list to another. `minikv <dir> batch` reads them from stdin, one on each line, written like the lines for `load` (but not `compact`), and makes all of them at once. Whatever goes wrong, a crash too, afterwards either all of them are there or none. When they are safe it prints one line, `ok N`. If something is wrong with one of the lines, nothing is changed. For example, `printf 'del old:7\nput new:7 anna\n' | minikv mydir batch` moves customer 7, and nobody ever finds them in both lists or in none.

`INTERFACE.md` has a new version with this in it.

The contract: [Store](../human/contracts/store.md), once it is accepted. Until then it is the patch in [docs/proposals/0003-batch](../docs/proposals/0003-batch/README.md). New are S16 and S17, and S15 gets a version 2.

## Acceptance criteria

1. **S16, S3** *Given* a store with `old:7` = `anna` and the number 1, *when* a `batch` gets the lines `del old:7` and `put new:7 anna`, *then* it prints `ok 3` and nothing else, `scan` prints only `new:7`, and the next `put` prints `ok 4`.
2. **S16** *Given* a store, *when* a `batch` of 1000 lines is killed with `kill -9` at any moment, or the power goes at any moment, *then* all 1000 changes are there or none, also after the next commands, and the next `put` prints the number that fits.
3. **S17** *Given* no folder `shop`, *when* `minikv shop batch` gets the lines `put a 1`, `putt b 2` and `put c 3`, or `put a 1` and `compact`, or `put a 1` and an empty line, *then* the exit code is 2, stdout stays empty, stderr names line 2, and there is still no folder `shop`. And *given* a store, *then* it is the same as before, byte by byte.
4. **S17** *Given* 1000 lines with 1,000,000 bytes in all, *when* a `batch` gets them, *then* it prints one `ok` and all are there. *Given* 100,001 lines, *then* the exit code is 2 and nothing changed.
5. **S17, S9** *Given* a `batch` that got the lines `put a 1` and `put b 2` and whose stdin stays open, *when* somebody says `put c 3` and `scan`, *then* they answer at once, with `ok 1` and only `c`. Once stdin ends, the `batch` prints `ok 3`.
6. **S16, S9** *Given* a `batch` again and again that moves a value from `a` to `b` or back, *when* others `scan` at the same time, *then* each `scan` shows exactly one of the two.
7. **S16, S12** *Given* a disk with no room for the whole `batch`, *when* it is carried out, *then* the exit code is 3, there is no `ok`, and nothing of it is there. Once there is room, the same `batch` works.
8. **S15** *Given* a store that an earlier version has written, also one that was killed in the middle of a `load`, *when* this version looks at it, *then* `get` and `scan` print what they printed there, and a `batch` works on it.

And *given* the lines `put a 1`, `put a 2` and `put b x ttl 1000` without a line feed at the end, *then* `a` is `2` and `b` has a time (S16, S17). And *given* a `batch` without any line, *then* it prints `ok N` with the number as it was. Whether the power can go at any moment is simulated with a **Disk** that loses what wasn't synced.

## Guesses

What the user didn't say and the proposal fills in. The most expensive one comes first.

1. **If the program that writes the lines stops too early, the `batch` carries out what came.** It can't tell the end of the lines from a program that crashed after half of them. If that can happen in a script, the lines have to go into a file first, and then into `batch`.
2. **Only a single command is sure to see all or nothing.** Whoever says `get old:7` and then `get new:7` asks at two moments. If the `batch` comes just between them, the customer seems to be in both lists or in none. One `scan` shows both at the same moment.
3. **Each line counts as one write.** A `batch` with two lines raises N by two, and `ok N` has the number of the last line, as with `load`.
4. **After exit code 3 or a kill, somebody has to look whether the changes are there.** All are there or none, but the program can't always say which. If only the `ok` could not be written, because stdout is full, all are there, and the exit code is 3 as for every command.
5. **More than 100,000 lines or 100,000,000 bytes are refused** with exit code 2, so that a mistake in a script can't fill the memory. The bytes count with the line breaks. `INTERFACE.md` promises 1,000 lines and 1,000,000 bytes.
6. **Earlier versions can't read a store after a `batch` with more than one line,** and say that it is damaged, until this version has made a `compact`. Older stores work here without a step by hand.
7. **It stops at the first wrong line** with exit code 2 and the number of that line on stderr, also if stdin hasn't ended yet.
8. **Lines with the same key are fine.** They are carried out in their order, and the last one counts.
9. **A `batch` without any line is no mistake.** It prints `ok N` with the number as it was, and makes the folder if it is missing, as `load` does. *The person left the folder open.*
10. **The time of a `ttl` begins when the whole `batch` is carried out,** and not when its line comes.
