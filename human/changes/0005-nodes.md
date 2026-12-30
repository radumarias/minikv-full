> **HUMAN PART, AI-SIMULATED.** An AI plays the person here. The agent that proposed the contract put this page together from the person's written answers.

# 5. The same store on several computers

The contract: [Nodes](../contracts/nodes.md), N1 to N12, with version 2 of N5. The issue: [0005-nodes](../../issues/0005-nodes.md). What a page like this has to hold comes from [the start](../sources/README.md#start).

## The brief

> One computer can break or be switched off, and then my scripts have nothing to work with. I want to run the store on three computers that all hold the same. On each one I start `minikv <dir> node ID ADDR,ADDR,ADDR`, with the same list everywhere, and my scripts send lines like `put milk 2` or `get milk` to any of them over the network. As long as more than half of the computers run and reach each other, everything works. When one of them says `ok`, the data is safe on more than half of them, so if one breaks for good, nothing is lost. One that was away catches up by itself. They must never tell me different things: what was answered with `ok` is there for everybody who asks later. For example, I send `put milk 2` to the first computer and get `ok 1`. Then I pull its plug, and a few seconds later `get milk` on one of the other two gives `value 2`.

[INTERFACE.md](../../INTERFACE.md) has the part "On several computers", which came with the brief and says how it is used.

## The guesses and the answers

| Guess of the agent | What the person said |
|---|---|
| 1. Only one node at a time gives real answers, and all others say `retry` at once | "Fine. `retry` means that I ask again, and I don't need to know which one does the work. Passing the line on to the right one and answering for it would be just as fine." |
| 2. A group starts with more than half of its nodes, also the very first time. An empty node that nobody has met counts as new | "Fine. I'd expect an empty node to get everything from the others again, and I know that this is only safe for one at a time. Clash 1 says what is missing." |
| 3. If more than half of the folders are lost at the same time, the group stays with `retry` for good | "Yes. I'd rather have no answer than an old one." |
| 4. A write that got `retry` may have happened, and is not taken back | "Fine. If I ask again after `retry`, the write may happen twice." |
| 5. After a computer breaks, everything stands still for 1 to 3 seconds, in bad cases for up to 10 | "Fine, as long as I get something else than `retry` within 10 seconds while more than half are there." |
| 6. N counts the writes of the group: 1, 2, 3 and so on | **Corrected:** "I don't need that. The number only has to go up, it may skip some." |
| 7. The number of nodes and the ID are fixed. Other addresses are fine | **Corrected:** "No, not with other addresses either: the list never changes for now. If I start a node with another list or another place than before, that's a mistake, and an error with 3 is the best." |
| 8. Every write that there ever was stays on the disk and takes some memory | "Fine for now, the files may grow." |
| 9. A last line without a line break isn't carried out | "Yes, do nothing with it." |
| 10. While a node runs, `get` and `scan` on its folder end with exit code 3 | "Fine." |
| 11. After a stop, `get` and `scan` show only what the node knows to be safe on more than half | "Fine, but see clash 2." |
| 12. An ordinary store can't become part of a group | "Fine, an error with 3. I don't need to take an ordinary store over into a group." |
| 13. At most 500 connections at once, and more are closed at once | "Fine, but see clash 4." |
| 14. A node says nothing when it is ready | "Fine." |

## The clashes and the answers

Another agent checked the proposal. The agent that proposed it got only the answers, so the left column says which place it took them to be about.

| Where | What the person said | What it became |
|---|---|---|
| 1. N1 promises that nothing is lost, and guess 2 has a case in which it is | "(a). Write the exception down. And if a node comes back and finds that the others have another history than its own: an error with 3 and a message, and its files stay as they are. What was answered with `ok` must never vanish without a word." | N1 names the exception, N7 says it, and criterion 12 |
| 2. `get` and `scan` in the folder of a stopped node leave out writes that may have had their `ok` | "(c). Leave them out and say on stderr that there are some, because nothing that got its `ok` may vanish without a word. N9 should say it the way it is, as in (a)." | N9, and criterion 10 |
| 3. The 10 seconds of N5, and files that only grow and are read at the start | "(a), with 1,000,000,000 bytes. That it takes longer beyond that is fine, the files may grow for now." | N5 |
| 4. At most 500 connections, and none is closed because it is quiet | "(b), but never one that was quiet for less than 10 seconds, and never a client that only waits for its answer. And yes, the other nodes always get in." | N8 |
| 5. Whether N is 1, 2, 3 or may skip numbers | "(b). It only has to go up, and it may skip numbers." | N1, and criteria 1 and 2 |
| 6. In the brief the first computer answers with `ok`, and it may be another one that has to answer | "(a) is fine, `retry` means that I ask again. (b) is just as fine if you prefer it." | N3, as it was proposed. The person said later: "that one may say `retry`, and my script asks the next one" |
| 7. A computer that doesn't answer at all, and the 10 seconds | "(a), in N5: my scripts give up by themselves at a computer that doesn't answer, and that waiting doesn't count for the 10 seconds. `INTERFACE.md` stays as it is." | N5 |
| 8. A node's own address may be found under one like 127.0.1.1, where no other computer gets in | "(b), a message on stderr, but not the same one many times in a second. The node listens on its own address, as `INTERFACE.md` says." | N12, a constraint, and criterion 11. The person said later: "If its own address can be reached only from its own computer, while other addresses in the list can't be on it, the node says so on stderr. It still listens on its own address, as `INTERFACE.md` says. If all addresses in the list are on one computer, it says nothing." |
| 9. Commands on the folder `minikv.node` inside the folder of a node, which would have been an ordinary store | "(b). The folder of a node belongs to the node, with everything in it." | N9. There is no folder inside any more, but a file `minikv.node`, and every version of the program ends with exit code 3 there |
| 10. Two nodes whose lists differ | "(a), like your example. Not the same message many times in a second." | N12, and criterion 11. The same message comes at most once in 10 seconds |

To the criteria: "2: the three numbers only have to go up. They needn't be 1, 2 and 3. 8 and 9: add that a stopped node which is started with another list, also only with another address or another order, or with another ID, ends with 3 and changes nothing. A new one for clash 10, and one for clash 2. The others say what I mean, with what follows from the clashes." And later: "criterion 10: it only makes sense if the third one is the node that answers at that moment. Please say so there."

## Acceptance criteria

1. **N1, N2** *Given* three nodes with empty folders, *when* a client gets `ok N` for `put milk 2` from one of them and that one is killed with `kill -9`, *then* a client that asks the other two in turn gets `value 2` for `get milk` within 10 seconds. *When* all three are killed and started again, *then* it is still `value 2`, and the next `put` gets a higher number.
2. **N4** *Given* a connection to the node that answers, *when* `put a 1`, `get a`, `put a two words`, `get a`, `del a`, `get a`, `putt a 1`, an empty line, `put a 1 ttl 60`, `compact` and `get a` come at once, *then* the answers are `ok`, `value 1`, `ok`, `value two words`, `ok`, `none`, four that begin with `error`, and `none`, in this order, and the three numbers go up.
3. **N2, N3** *Given* three or five nodes and several clients that put, delete and get the same few keys and ask again after `retry`, *when* nodes are killed, stopped for a while, lose their power, or lose, repeat or delay messages at any moment, *then* all answers fit one order, in which each has its place between its question and its answer, and a write with `retry` has it before the next question that is answered, or none at all.
4. **N5** *Given* three nodes, *when* one is killed or never started, *then* a client that asks all in turn gets something else than `retry` within 10 seconds. *When* two of the three are killed, *then* the third one answers `retry` to each `put`, `del` and `get` within 5 seconds, and once one of the two is back, a client gets another answer within 10 seconds.
5. **N6** *Given* three nodes, one of them killed, *when* 1000 keys are written, the third one is started again, and 5 seconds after that one of the other two is killed for good, *then* all 1000 keys can be read within 10 seconds.
6. **N7** *Given* three nodes with 1000 keys, *when* one is killed, its folder is removed, it is started again while the other two run, and 5 seconds later another one is killed, *then* all keys can be read and new ones written. *Given* three nodes with a key that got its `ok` while the third one was stopped, *when* the second one is killed, its folder is removed, the first one is killed, and then the second and third are started, *then* nobody ever answers `none` for that key, and once the first one is back it is found within 10 seconds.
7. **N8** *Given* 50 clients that write at the same time, one that asks for a value of 1,000,000 bytes again and again and reads nothing, one that sends 100,000,000 bytes without a line feed, one that sends any bytes, and some that go away in the middle of a line, *when* they are all connected to the node that answers, *then* it goes on, and each of the 50 gets all its answers.
8. **N9** *Given* a node, *when* somebody says `put a 1`, `del a`, `compact`, `load` or `batch` in its folder, while it runs or after it was stopped, *then* the exit code is 3 and no file has changed. *When* it was stopped 5 seconds after `put milk 2` got its `ok`, *then* `get milk` in its folder prints `2` and `scan` shows it, with exit code 0 and nothing on stderr. *Given* an ordinary store, *when* somebody says `node 0 localhost:7000` there, *then* the exit code is 3 and the store is as it was.
9. **N10, N11** *Given* the ID 3 or `x` with three addresses, eight addresses, an address without a port or the same one twice, *then* the exit code is 2 and there is no folder. *Given* a stopped node, *when* it is started with another ID, or with a list in which one address or the order is different, *then* the exit code is 3 and its files are as they were. *Given* a stopped node with a byte of its `minikv.node` changed, *when* it is started, *then* the exit code is 3 and stderr names the file, and the other two go on.
10. **N9** *Given* three nodes of which two were killed, the third one being the one that answers at that moment, *when* it gets `put late 1` just before it notices, answers `retry`, and is stopped, *then* `get late` and `scan` in its folder don't show it, the exit codes are those of the store, and stderr says that there are newer writes that may not count.
11. **N12, N7** *Given* a node that was started with a list in another order than the other two, *when* they all run for 10 seconds, *then* the other two answer their clients, stderr says that a list differs, and no message comes many times in a second. *Given* a node that waits as in 6, *then* its stderr names the nodes for which it waits, and no message comes many times in a second either. *Given* node 0 with the list `127.0.0.1:7000,192.0.2.1:7000,192.0.2.2:7000`, *then* its stderr says that the others can't reach it. With three addresses that begin with `127.0.0.1` it says nothing like that.
12. **N7** *Given* three nodes of which only the first two ran and have a key that got its `ok`, *when* both are stopped, the folder of the second one is removed, the second and third are started and take a write, and then the first one is started, *then* the first one ends with exit code 3 and a message, and its files are as they were.

The orders of events in 3 can't be tried out one by one with the real program. A model in TLA+ and a simulation of the real code with a network, clocks and disks from a seed go through many of them.

## Accepted

By the simulated person, 2026-12-30 04:30 UTC. The source: [nodes-yes](../sources/README.md#nodes-yes).

"Yes, build it like this. My answers are in it, also the one about an address that nobody else can reach, and the criteria say what I mean."

## Changed later: version 2 of N5

By the simulated person, 2026-12-30 05:04 UTC. The source: [nodes-restart](../sources/README.md#nodes-restart).

What was open: N5 promises an answer within 10 seconds also when all nodes start again, as long as their files have at most 1,000,000,000 bytes. The session that builds it measured that very many very small writes take longer to read: 13.5 seconds for 15,000,000 writes in 740,000,000 bytes.

"(a). N5 gets the second limit, at most 5,000,000 writes. Beyond that a restart of all nodes at once may take longer. The files may grow for now, and I need no other kind of files for it."
