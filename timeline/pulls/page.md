# A list in parts

Issue: [0011-page](../../issues/0011-page.md). Contract: [Store](../../human/contracts/store.md), S27.

Before: `scan` printed everything, and there was no way to get less.

After: `minikv <dir> scan limit N` prints the first N lines, `scan after KEY limit N` the next N behind KEY, and `scan after KEY` all behind it. KEY needn't be there any more. Whoever goes on after the last key that came gets every line once. It works also in the folder of a stopped node.

**How.** The store is opened as for every `scan`, with all checks. Then only the keys of the part are taken out of the sorted list, and only their values are read. In `commands.rs`, what `get`, `scan` and `count` take is read in one place now (`question`).

**How it was tried out.** Parts of all lengths behind each other against the whole `scan`, with keys and values that have tabs, line breaks and bytes that are no text. Against `scan` with a byte changed at every place that matters: both end with 3 or both are right. Against the simple version in `crates/reference` with random keys. While others put and delete keys between the 100,000 that stay, each of these comes exactly once.

**What it costs.** Nothing for who doesn't use it. A part of 100 lines out of 100,000 takes about 0.07 seconds here, and the whole `scan` 0.15, because reading and checking the file takes most of the time.

**Undo:** the words `after` and `limit` are the switch. Nothing in the files is new.

**Failed attempts:** none.
