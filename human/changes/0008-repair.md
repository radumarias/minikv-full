> **HUMAN PART, AI-SIMULATED.** An AI plays the person here. The agent that proposed the contract put this page together from the person's written answers.

# 8. Repair

The contract: [Store](../contracts/store.md), S21 and S22, version 2 of S3, S11, S13 and S18, version 3 of S1, and version 4 of S15, and [Nodes](../contracts/nodes.md), version 3 of N9. The issue: [0008-repair](../../issues/0008-repair.md). What a page like this has to hold comes from [the start](../sources/README.md#start).

## The brief

> When a store is damaged, every command refuses to work, and I'm stuck. I want `minikv <dir> repair`. It keeps every write up to the first one that can't be read any more, and after that the store works again. It prints `ok N`, where N is the last write that it kept. It must never destroy anything: the damaged files stay in the folder, under other names. On a store that is fine it changes nothing and prints `ok` with the last number too. For example, ten writes, and then the seventh gets damaged on the disk: `repair` prints `ok 6`, and `get` and `put` work again.

[INTERFACE.md](../../INTERFACE.md) came with the brief and says how it is used.

## The guesses and the answers

| Guess of the agent | What the person said |
|---|---|
| 1. New files begin with 43 bytes that the first version wouldn't have written. Every earlier version can still go on with them | "Fine: any format is good, as long as my old stores simply work without a step by hand. The old program needn't be able to read them afterwards, so the older tests may ask only whether an earlier version can go on." |
| 2. Stores that are there today get less from it until their next `compact`, and exit code 3 more often | "Fine. Exit code 3 is better than a guess." |
| 3. Everything after the first damaged write goes, also what could still be read | "Yes: when something in the middle can't be read, I'd rather have the good writes before it than guesses about those behind it." |
| 4. Nobody tells that writes were lost | **Corrected:** "On stdout only `ok 6`, but a line on stderr that says what was lost is nice, also with exit code 0. Please do that." |
| 5. It needs room for two more files as big as the damaged one | **Corrected:** "It may need as much free room as the data, but not twice as much. If there isn't enough: 3, and all as before." |
| 6. The files that were put aside stay until the person deletes them, and don't count in the promised size | "Yes. I delete them myself, no other command touches them, a second repair never overwrites what the first one put away, and they don't count as my store." |
| 7. If the first write of all is damaged, it is `ok 0` | "Yes, `ok 0` and an empty store that works." |
| 8. In a folder that isn't there or is empty it prints `ok 0` | **Corrected:** "No: exit code 3, for no folder and for a folder without a store, and make nothing." |
| 9. If only the two pages are damaged, no write is lost | "Yes: if all writes are there, keep them all." |
| 10. A write that never got its `ok` can be kept, if it is there whole | "Yes, that's fine, if it is whole. But one that had its `ok` must never vanish without a word." |
| 11. It isn't for the folder of a node | "Yes: refuse with 3, and I start that node with an empty folder." |

## The clashes and the answers

Another agent checked the proposal. The agent that proposed it got only the answers, so the left column says which place it took them to be about.

| Where | What the person said | What it became |
|---|---|---|
| 1. S14 says that an older value doesn't come back | "(a). The store is exactly as it was right after write N, so `a` may be `1` again. Only `repair` can bring an older value back." | S21, and the constraint about the clock |
| 2. Other rules that promise something for good | "(b), one sentence in S21: what `repair` takes back is taken back for every other rule too." | S21 |
| 3. A `minikv.repair` that is left over, and the size of the files | "(a): the next command that writes takes `minikv.repair` away, so that the files don't keep growing, and a running `repair` is the exception. See also guess 5: as much free room as the data, not twice." | S18, and the constraints about the files and the room |
| 4. The page of the nodes says that a damaged node gets everything back with an empty folder. That is true only while all the others are there | "(a), say it plainly." And later: "For a group of one node, or when more than half of the nodes are damaged at once, there is nobody to get it from. My answer: that stays out of scope, but say it plainly on the page of the nodes: such a group can't be brought back by this." | A constraint of the nodes, and what is out of scope there |
| 5. When `repair` refuses a store of an earlier version | "(a). If you can't tell for sure, 3 is better than a guess, and nothing changes. Write these cases down where people read it, and that a `compact` while the store is fine helps." | S21 lists the cases |
| 6. The 43 bytes behind the two pages are damaged, and all writes are there | "(a), `ok 10`: all writes are there, so keep them all." And later: "if only they are damaged, and all writes are there and the pages still say the number, it is `ok 10`, and nothing is lost. They are a note of yours, no write of mine. If more is damaged, so that you can't tell for sure, 3 is right." | S21, and criterion 5 |

"What you left to the builder: either is fine, as long as nothing that was put aside is ever overwritten."

"The three older tests may ask whether an earlier version can go on with the files, instead of comparing bytes. Leave everything else in them as it is."

To the criteria: "1: \"nothing on stderr\" is not what I mean. On stdout only `ok 6`, and a line on stderr that says what was lost. The rule that stderr stays empty with exit code 0 gets this one exception. 6: for an empty folder, a folder without a store, or none: exit code 3, nothing on stdout, and nothing is made. A store without damage: as you wrote it. The others say what I mean. If guess 5 changes how you do it, 7 still holds." And later: "Put the second point into a criterion: ten `put`, then one byte of the 43 is changed, and `repair` prints `ok 10`, and `scan` shows what it showed before."

The agent had taken clash 4 for something else at first, and had put three more things into S21: that a damaged write is the end also if its value was replaced later, that one without its `ok` can be kept, and that the line on stderr says so if nobody can see what is lost. "What you wrote into S21 instead is fine too and can stay."

## Acceptance criteria

1. **S21** *Given* ten `put` one after the other, each with a key and a value of its own, *when* a byte of the seventh value is changed in `minikv.data`, *then* `get`, `scan` and `put` end with 3, `repair` prints only `ok 6` on stdout with exit code 0, and a line on stderr that says what was lost, `scan` shows exactly the first six, and `put k 1` prints `ok 7`.
2. **S21** *Given* a new store, a `load` with ten lines and three more `put`, *when* `minikv.data` is cut short in the middle of the seventh value, *then* `repair` prints `ok 6`. *When* a byte of the first value is changed instead, *then* it prints `ok 0`, `scan` prints nothing, and the next `put` prints `ok 1`.
3. **S21, S16** *Given* `put a 1`, a `batch` with `put a 2`, `put b 2` and `put c 2`, and `put d 1`, *when* a byte of the value of `c` is changed, *then* `repair` prints `ok 1` and `scan` shows only `a` with `1`.
4. **S21, S22** *Given* a store after `put a 1`, `put a 2`, `put b 1`, `compact`, and then `put c 1`, `put a 3` and `put d 1`, *when* a byte of the value `3` is changed, *then* `repair` prints `ok 4` and `scan` shows `a` with `2`, `b` with `1` and `c` with `1`. *When* a byte of the value of `b` is changed instead, *then* `repair` prints nothing on stdout, says something on stderr, ends with 3, and every file is as it was.
5. **S21** *Given* a store with ten writes, *when* the first 8192 bytes of `minikv.data` are overwritten with zeros, *then* `repair` prints `ok 10`, and `scan` shows what it showed before. *Given* ten `put`, *when* one byte of the 43 behind those 8192 is changed, *then* `repair` prints `ok 10`, too, and `scan` shows what it showed before.
6. **S22** *Given* a damaged store that `repair` has brought back, *when* it is damaged and repaired once more, *then* `minikv.damaged-1` and `minikv.damaged-2` hold the damaged files byte for byte, also after a `compact` and more writes. *Given* a store without damage, *then* `repair` prints `ok` with the last number, nothing on stderr, and no file is made or changed. *Given* an empty folder, a folder without a store, or none, *then* it prints nothing on stdout, ends with 3, and nothing is made. *Given* the folder of a node, *then* it ends with 3 and changes nothing.
7. **S22** *Given* a damaged store, *when* `repair` is killed, or the power goes, or the disk refuses something or is full, at any moment, *then* `minikv.data` is the damaged one, byte for byte, or the store is repaired, the next `repair` prints the same `ok N` as one that wasn't disturbed, and there is only one `minikv.damaged-` file.
8. **S21, S14, S15** *Given* `put a 1`, `put b 1 ttl 2` and `put c 1`, and 3 seconds later a changed byte in the value of `c`, *then* `repair` prints `ok 2` and `scan` shows only `a`. *Given* a store of the version before this one with ten single `put`, *when* a byte of the seventh value is changed, *then* `repair` prints `ok 6`.

## Accepted

By the simulated person, 2026-12-30 14:33 UTC. The source: [repair-yes](../sources/README.md#repair-yes).

"Yes, build it like this. My answers are in it, and the criteria say what I mean."
