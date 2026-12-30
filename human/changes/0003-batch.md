> **HUMAN PART, AI-SIMULATED.** An AI plays the person here. The agent that proposed the contract put this page together from the person's written answers.

# 3. All or nothing

The contract: [Store](../contracts/store.md), S16 and S17, and version 2 of S15. The issue: [0003-batch](../../issues/0003-batch.md). What a page like this has to hold comes from [the start](../sources/README.md#start).

## The brief

> Sometimes several changes belong together, for example when I move a customer from one list to another. `minikv <dir> batch` reads them from stdin, one on each line, written like the lines for `load` (but not `compact`), and makes all of them at once. Whatever goes wrong, a crash too, afterwards either all of them are there or none. When they are safe it prints one line, `ok N`. If something is wrong with one of the lines, nothing is changed. For example, `printf 'del old:7\nput new:7 anna\n' | minikv mydir batch` moves customer 7, and nobody ever finds them in both lists or in none.

## The guesses and the answers

| Guess of the agent | What the person said |
|---|---|
| 1. If the program that writes the lines stops too early, the `batch` carries out what came | "Yes, the end of the input is the end. If the program that writes the lines dies in between, I can't expect you to notice." |
| 2. Only a single command is sure to see all or nothing. Two `get` can stand on both sides of a `batch` | "Fine, I need no new command for it." |
| 3. Each line counts as one write | "One number for the whole batch or one for each line, I don't care. Do it as you say." |
| 4. After exit code 3 or a kill, somebody has to look whether the changes are there | "Yes, all of it may be there, or nothing. Then I look, or run it again." |
| 5. More than 100,000 lines or 100,000,000 bytes are refused with exit code 2 | "Fine. More than what is promised is nice but not needed; too big is a clear error and 2, never a part of it." |
| 6. Earlier versions can't read a store after a `batch` with more than one line, until this version has made a `compact` | "Fine. My old stores simply have to work, without a step by hand; the old program needn't be able to read them afterwards." |
| 7. It stops at the first wrong line with exit code 2, and names it on stderr | "Yes, exit code 2, and say on stderr which line it is. The first wrong one is enough." |
| 8. Lines with the same key are fine, and the last one counts | "As in `load`, the later one counts." |
| 9. A `batch` without any line prints `ok N` with the number as it was, and makes the folder | "Yes, `ok` with the last number, and nothing changes. The folder may be made or not, I have nothing special in mind there." |
| 10. The time of a `ttl` begins when the whole `batch` is carried out | "Yes, times in a batch all count from the same moment." |

## The clashes and the answers

Another agent checked the proposal. The agent that proposed it got only the answers, so the left column says which place it took them to be about.

| Where | What the person said | What it became |
|---|---|---|
| 1. A last line without a line break | "(a). A last line without a line break counts. If the program that writes the lines dies in between, I can't expect you to notice." | S17, as it was proposed |
| 2. Two commands that look while a `batch` comes between them | "(a). I need no new command for it." | Out of scope, as it was proposed |
| 3. Not clear from the answer. Taken for what the proposal decided and nobody asked for: the folder of a `batch` without lines, and a wrong line together with trouble in the store | "(c), leave it open, either is fine." | Two constraints say that it is left open |
| 4. The number of the wrong line | "(a). That it says on stderr which line is wrong is what I want; the rest is fine as you say." | S17 |

To the criteria: "They say what I mean. Put the number of the wrong line on stderr into 3, because of clash 4."

To the comments in the hidden tests of issue 2: "Yes, a version of the hidden tests of issue 2 in which only the comments say S15 v2 is fine, with a promise of its own that says so."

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

## Accepted

By the simulated person, 2026-12-30 01:10 UTC. The source: [batch-yes](../sources/README.md#batch-yes).

"Yes, build it like this. My answers are in it, and the criteria say what I mean. Two things to what you took my answers for:"

1. "You took clash 3 right. It was about a wrong line when `<dir>` is a file and not a folder: 2 or 3, either is fine."
2. "That it stops at a wrong line before stdin has ended, and how the bytes are counted, is fine as you proposed it in your guesses 5 and 7. It needn't stand in the rules."
