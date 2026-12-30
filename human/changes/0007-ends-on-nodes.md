> **HUMAN PART, AI-SIMULATED.** An AI plays the person here. The agent that proposed the contract put this page together from the person's written answers.

# 7. Keys that end, on nodes too

The contract: [Nodes](../contracts/nodes.md), N14, version 3 of N4, and version 2 of N1, N3, N9 and N13. The issue: [0007-ends-on-nodes](../../issues/0007-ends-on-nodes.md). What a page like this has to hold comes from [the start](../sources/README.md#start).

## The brief

> With a single store I can write `put session anna ttl 1800`, and the key ends by itself after 1800 seconds. A running node answers `error` to that line. From now on a node should take it, with the same meaning. It doesn't matter whether a node was restarted or another one does the work by then: the key ends when it should, for everybody. The clocks of my computers are never exactly the same, and still the nodes must never tell me different things. And `swap` goes along with it: a key that has ended is not there any more. For example, after `put lock anna ttl 30`, `swap lock anna bert` gives `ok` within the 30 seconds and `no` afterwards, whichever node I ask.

[INTERFACE.md](../../INTERFACE.md) came with the brief and says how it is used.

## The guesses and the answers

| Guess of the agent | What the person said |
|---|---|
| 1. The clock of the node that answers counts, for everybody, also if it is wrong by an hour | "Leave it like that, a clock that is wrong by an hour is my problem. But the nodes must still agree about what is stored, and what was gone stays gone." |
| 2. What has ended once stays ended, also if a clock is set back | "Yes, that's what I want on nodes." |
| 3. The first answer after the end is as slow as a `put` | "As you say. It may take as long as a `put`." |
| 4. The folder of a stopped node goes by the clock of its own computer | "By the computer's own clock is fine." |
| 5. The earlier version can't read the folder any more after the first `put` with a time | "Fine. The nodes all get the new program at the same time, I don't mix versions." |
| 6. After `retry` the time runs all the same | "Fine, and a new `put` starts the time anew." |
| 7. A line that ends with ` ttl ` and digits always has a time now | "Fine, as in a `load`." |
| 8. An end has no number | "Fine, I don't care about the number there." |
| 9. Keys that have ended take their room in memory until somebody asks for them | "Fine for now." |

## The clashes and the answers

Another agent checked the proposal. The agent that proposed it got only the answers, so the left column says which place it took them to be about.

| Where | What the person said | What it became |
|---|---|---|
| 1. N3 said that a `get` with `retry` has changed nothing | "A `get` or `swap` that gets `retry` can already have made the end of a key count, because the node that it asked had a clock that is ahead: (a), that's fine. Say so in N3 and N13. Around the end a few seconds don't matter." | N3 and N13 |
| 2. N9 said that a stopped node shows what the group had at some moment | "The folder of a stopped node leaves out what has ended by now, so together with the older values it can show something that the group never had in just this way: (a), that's fine. N9 says then: what the group had at some moment, without the keys whose time is over by now." | N9 |
| 3. When the time begins, for `INTERFACE.md` and N14 | "(a), when the node that answers takes the line, and \"carried out\" in the interface means just that. But a line that still waits for the lines before it on its connection isn't carried out yet, its time starts when its turn comes. A second or two don't matter there." | N14 |
| 4. The others have 10 seconds to go on after a node died, and the key of criterion 2 had only 8 | "Criterion 2 is stricter than the 10 seconds that the others have to go on after a node died: (a), give the key a longer time. For example `put a 1 ttl 20`: the others say `value 1` as soon as they answer, and `none` 22 seconds after the `put`." | Criterion 2 |
| 5. The tests of request 5 want an `error` for a line with a time | "The tests of request 5 that want an `error` for `put a 1 ttl 60` and lines like it: (a). Take those lines out of the wrong ones, and leave everything else as it is. The interface said \"for now\"." | N4. The tests change with the build |

To the criteria: "2 changes as in clash 4. The others say what I mean."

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

## Accepted

By the simulated person, 2026-12-30 11:07 UTC. The source: [ends-on-nodes-yes](../sources/README.md#ends-on-nodes-yes).

"Yes, build it like this. My answers are in it, and the criteria say what I mean."
