# 5. The same store on several computers

What the user wrote:

> One computer can break or be switched off, and then my scripts have nothing to work with. I want to run the store on three computers that all hold the same. On each one I start `minikv <dir> node ID ADDR,ADDR,ADDR`, with the same list everywhere, and my scripts send lines like `put milk 2` or `get milk` to any of them over the network. As long as more than half of the computers run and reach each other, everything works. When one of them says `ok`, the data is safe on more than half of them, so if one breaks for good, nothing is lost. One that was away catches up by itself. They must never tell me different things: what was answered with `ok` is there for everybody who asks later. For example, I send `put milk 2` to the first computer and get `ok 1`. Then I pull its plug, and a few seconds later `get milk` on one of the other two gives `value 2`.

`INTERFACE.md` has the part "On several computers" that says how it is used.

The contract: a new page, [Nodes](../human/contracts/nodes.md), once it is accepted. Until then it is the patch in [docs/proposals/0005-nodes](../docs/proposals/0005-nodes/README.md). New are N1 to N12. The rules of the [store](../human/contracts/store.md) stay as they are, and its page says that they are about folders that belong to no node.

## Acceptance criteria

1. **N1, N2** *Given* three nodes with empty folders, *when* a client gets `ok 1` for `put milk 2` from one of them and that one is killed with `kill -9`, *then* a client that asks the other two in turn gets `value 2` for `get milk` within 10 seconds. *When* all three are killed and started again, *then* it is still `value 2`, and the next `put` gets a number higher than 1.
2. **N4** *Given* a connection to the node that answers, *when* `put a 1`, `get a`, `put a two words`, `get a`, `del a`, `get a`, `putt a 1`, an empty line, `put a 1 ttl 60`, `compact` and `get a` come at once, *then* the answers are `ok 1`, `value 1`, `ok 2`, `value two words`, `ok 3`, `none`, four that begin with `error`, and `none`, in this order.
3. **N2, N3** *Given* three or five nodes and several clients that put, delete and get the same few keys and ask again after `retry`, *when* nodes are killed, stopped for a while, lose their power, or lose, repeat or delay messages at any moment, *then* all answers fit one order, in which each has its place between its question and its answer, and a write with `retry` has it before the next question that is answered, or none at all.
4. **N5** *Given* three nodes, *when* one is killed or never started, *then* a client that asks all in turn gets something else than `retry` within 10 seconds. *When* two of the three are killed, *then* the third one answers `retry` to each `put`, `del` and `get` within 5 seconds, and once one of the two is back, a client gets another answer within 10 seconds.
5. **N6** *Given* three nodes, one of them killed, *when* 1000 keys are written, the third one is started again, and 5 seconds after that one of the other two is killed for good, *then* all 1000 keys can be read within 10 seconds.
6. **N7** *Given* three nodes with 1000 keys, *when* one is killed, its folder is removed, it is started again while the other two run, and 5 seconds later another one is killed, *then* all keys can be read and new ones written. *Given* three nodes with a key that got its `ok` while the third one was stopped, *when* the second one is killed, its folder is removed, the first one is killed, and then the second and third are started, *then* nobody ever answers `none` for that key, and once the first one is back it is found within 10 seconds.
7. **N8** *Given* 50 clients that write at the same time, one that asks for a value of 1,000,000 bytes again and again and reads nothing, one that sends 100,000,000 bytes without a line feed, one that sends any bytes, and some that go away in the middle of a line, *when* they are all connected to the node that answers, *then* it goes on, and each of the 50 gets all its answers.
8. **N9** *Given* a node, *when* somebody says `put a 1`, `del a`, `compact`, `load` or `batch` in its folder, while it runs or after it was stopped, *then* the exit code is 3 and no file has changed. *When* it was stopped 5 seconds after `put milk 2` got its `ok`, *then* `get milk` in its folder prints `2` and `scan` shows it, with exit code 0. *Given* an ordinary store, *when* somebody says `node 0 localhost:7000` there, *then* the exit code is 3 and the store is as it was.
9. **N10, N11** *Given* the ID 3 or `x` with three addresses, eight addresses, an address without a port or the same one twice, *then* the exit code is 2 and there is no folder. *Given* a stopped node with a byte of its `minikv.node/minikv.data` changed, *when* it is started, *then* the exit code is 3 and stderr names the file, and the other two go on.

The orders of events in 3 can't be tried out one by one with the real program. A model in TLA+ and a simulation of the real code with a network, clocks and disks from a seed go through many of them.

## Guesses

What the user didn't say and the proposal fills in. The most expensive one comes first.

1. **Only one node at a time gives real answers, and all others say `retry` at once.** A script has to know all addresses and ask the next one after a `retry`. It is told nothing about which one it is. The alternative would be that each node passes lines on to the right one. That is more comfortable, but more can go wrong on the way, and it can still be added later.
2. **A group starts with more than half of its nodes, also the very first time.** So nobody waits for the third computer. The price: a node with an empty folder that nobody who is there has ever met counts as a new one. If its folder was in fact lost, and the nodes that knew it aren't there, then writes that had their `ok` can be lost without a word. The user promises not to do that ("while all the others are there"), and in nearly all such cases another node remembers it and it waits. The alternative would be that the first start needs all nodes once.
3. **If more than half of the folders are lost at the same time, the group stays with `retry` for good,** and says why on stderr, rather than going on with what is left and perhaps without the newest writes. What is left can be read with `scan` and loaded into a new group.
4. **A write that got `retry` may have happened, and is not taken back.** A script that sends it again may write twice, and may replace what somebody else wrote in between. But a `get` after the `retry` shows for sure whether it happened.
5. **After a computer breaks, everything stands still for 1 to 3 seconds,** in bad cases for up to 10. A line that can't be answered gets `retry` after at most 5 seconds.
6. **N counts the writes of the group:** 1, 2, 3 and so on. Only writes that got no `ok` make gaps.
7. **The number of nodes is fixed when a folder is first used.** Another ID or another number of addresses ends with exit code 3. Other addresses are fine, if all nodes are stopped and started with the same new list.
8. **Every write that there ever was stays on the disk and takes about 200 bytes of memory** in every node, until a later change makes the files smaller.
9. **A last line without a line break isn't carried out,** other than in a `load`, because a connection can break in the middle of `put milk 20`.
10. **While a node runs, `get` and `scan` on its folder end with exit code 3.** Ask it over the network then.
11. **After a stop, `get` and `scan` show only what the node knows to be safe on more than half,** and never a write that may still vanish.
12. **An ordinary store can't become part of a group.** `scan` and a small script move it.
13. **At most 500 connections at once,** and more are closed at once.
14. **A node says nothing when it is ready.** A script finds out by asking.
