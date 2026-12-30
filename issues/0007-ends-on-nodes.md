# 7. Keys that end, on nodes too

**Done.** It is merged: [the text of the change](../timeline/pulls/ends-on-nodes.md).

What the user wrote:

> With a single store I can write `put session anna ttl 1800`, and the key ends by itself after 1800 seconds. A running node answers `error` to that line. From now on a node should take it, with the same meaning. It doesn't matter whether a node was restarted or another one does the work by then: the key ends when it should, for everybody. The clocks of my computers are never exactly the same, and still the nodes must never tell me different things. And `swap` goes along with it: a key that has ended is not there any more. For example, after `put lock anna ttl 30`, `swap lock anna bert` gives `ok` within the 30 seconds and `no` afterwards, whichever node I ask.

`INTERFACE.md` has a new version with this in it.

The contract: [Nodes](../human/contracts/nodes.md), once it is accepted. Until then it is the patch in [docs/proposals/0007-ends-on-nodes](../docs/proposals/0007-ends-on-nodes/README.md). New is N14. N1 gets a version 2, because a value can go by itself now, and N4 a version 3, because a line with a time got `error` until now. N3, N9 and N13 get a version 2, which says what a time changes there. The rules of the store stay as they are.

## Acceptance criteria

1. **N14, N13** *Given* three nodes, *when* `put lock anna ttl 3` got its `ok`, *then* `get lock` is `value anna` and `swap lock anna bert` gets `ok`, and 5 seconds later `get lock` is still `value bert`. *Given* `put key anna ttl 2`, *when* 4 seconds have passed, *then* whichever node gives another answer than `retry` says `none` to `get key` and `no` to `swap key anna bert`.
2. **N14, N1** *Given* three nodes and `put a 1 ttl 20` with its `ok`, *when* the node that answered is killed with `kill -9` at once, *then* the others say `value 1` as soon as they answer, and `none` 22 seconds after the `put`. *Given* `put b 1 ttl 4`, *when* all three nodes are killed and started again after 6 seconds, *then* `get b` is `none`.
3. **N4, N14** *Given* a connection to the node that answers, *when* `put a 1 ttl 60`, `get a`, `put a 2 ttl 5s`, `get a`, `put a ttl 5`, `get a`, `put b 1 ttl 0`, `put b 1 ttl 1000000001`, `put b 1 ttl 0060`, `put b  ttl 60` (an empty value) and `get b` come at once, *then* the answers are `ok`, `value 1`, `ok`, `value 2 ttl 5s`, `ok`, `value ttl 5`, two that begin with `error`, `ok`, `ok`, and `value ` with nothing behind it, in this order.
4. **N14** *Given* `put a 1 ttl 1` and then `put a 2`, *when* 3 seconds have passed, *then* `get a` is `value 2`. *Given* `put b old` and then `put b new ttl 1`, *when* 3 seconds have passed, *then* `get b` is `none`, and not `value old`. *Given* `put c 1 ttl 1` and then `put c 1 ttl 60`, *then* after 3 seconds `get c` is `value 1`.
5. **N14, N2** *Given* three nodes whose clocks differ by 5 seconds, and a key with a time, *when* the one with the clock that is ahead has said `none`, and then it is cut off or killed and one whose clock is behind answers, *then* that one says `none` and `no`, too, also after all of them were stopped and started again, and also if a clock was set back meanwhile.
6. **N14, N2, N3** *Given* nodes whose clocks differ by up to 2 seconds and that are killed, stopped, cut off or lose their power, and messages that are lost, late or repeated, *when* clients `put` with and without a time, `del`, `get` and `swap` the same few keys, *then* all answers fit one order in which each key ends at most once after each `put`, and no sooner than 2 seconds before its time. An answer to a question that was sent more than 2 seconds after its time doesn't show the value.
7. **N14, N9** *Given* a node, `put a 1 ttl 2` and `put b 2` with their `ok`, *when* it is stopped 5 seconds after that, *then* in its folder `get a` ends with exit code 1, `scan` shows only `b`, and `get b` prints `2`, with nothing on stderr.
8. **N14, N9** *Given* the folder of a node that the version before has written, *when* it is started with this version, *then* it has everything as before, and no key of it ends.

5 and 6 are simulated, with a clock for each node.

## The guesses

What the brief and `INTERFACE.md` don't say, the most expensive first.

1. **The clock of the node that answers counts, for everybody.** If the clock of one computer is an hour ahead and its node gets to answer, all keys end an hour too early, and they don't come back when another node answers later. The nodes don't compare their clocks, and don't say anything if they differ.
2. **What has ended once stays ended,** also if somebody sets a clock back. With a single store such a key can be there again until its time comes once more.
3. **The first answer after the end is as slow as a `put`,** because more than half of the nodes have to know the end before anybody hears of it. If too few are there, it is `retry`.
4. **The folder of a node that was stopped goes by the clock of its own computer.** So `get` and `scan` there can show a key that the group has ended a moment ago already, or leave one out that is still there for the group, as much as the clocks differ.
5. **The earlier version can't read the folder any more** once a `put` with a time was stored. It ends with exit code 3 and changes nothing.
6. **After `retry` the time runs all the same.** If such a `put` was carried out, its time began when the node took the line. If the client sends it again, the time begins anew.
7. **A line that ends with ` ttl ` and digits always has a time now,** as in a `load`. Until now it got `error`. Who wants to store such a text for good can do it only as the NEW of a `swap`.
8. **An end has no number.** N stays as it is, as with a single store.
9. **Keys that have ended take their room in memory** until somebody asks for them or writes them again. The files grow anyway for now.
