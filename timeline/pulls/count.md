# Count

Issue: [0010-count](../../issues/0010-count.md). Contract: [Store](../../human/contracts/store.md), S26, and [Nodes](../../human/contracts/nodes.md), version 5 of N9.

Before: to know how many keys there are, you had to `scan` them all and count.

After: `minikv <dir> count` prints how many there are, and `minikv <dir> count PREFIX` how many begin with PREFIX. It works also in the folder of a stopped node.

**How.** It opens the store like `scan` does, with all checks, and then only counts the keys. So it sees the same moment, and ends with exit code 3 for the same damage. In `commands.rs`, `get`, `scan` and `count` are together now as the commands that only look (`Question`).

**How it was tried out.** Against `scan`: with a byte changed at every place behind the two pages and at some in them, and with the file cut at many lengths, both end with 3 or both answer, and then the number is right. Against the simple version in `crates/reference` with random keys. While others put and delete ten keys at once, nobody ever counts some of the ten.

**What it costs.** Nothing for who doesn't use it. With 100,000 keys it takes about 0.06 seconds here, and a `scan` twice as long.

**Undo:** the command is the switch. Nothing in the files is new.

**Failed attempts:** none.
