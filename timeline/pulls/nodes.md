# The same store on several computers

Issue: [0005-nodes](../../issues/0005-nodes.md). Contract: [Nodes](../../human/contracts/nodes.md), N1 to N12.

Before: a store was on one computer, and gone with it.

After: `minikv <dir> node ID ADDR,ADDR,...` runs one node of a group of up to 7. Scripts send `put K V`, `del K` and `get K` over the network. With more than half of the nodes there, one of them answers, and what got its `ok` is on the disks of more than half. The others say `retry`, and the script asks the next one. All other commands work as before.

**How.** The nodes choose one that leads for a term, and it brings its log to the others, as in Raft. The part "A group of nodes" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) shows it, with what is special here: a node whose folder was lost asks all others before it takes part again. The log is in a store like the ordinary one, under another file name. The choices are in [CHOICES.md](../../docs/CHOICES.md).

**How it was tried out.** A model in TLA+ came first. Then the real code of whole groups ran in a simulation with a network, clocks and disks from a seed, many thousand stories with kills, lost power, failing disks, cuts, sleep and lost folders, and all answers had to fit one order. Mistakes that were planted in the code were found by the simulation: a lost folder without a floor, a second vote in a term, a vote for a shorter log, a node that counts itself before its disk is safe, a node that doesn't wait for all others, a state that isn't saved, a `get` that looks at the wrong moment, and a follower that says yes to another log. A `get` that doesn't ask the others is found by a test of its own (`an_old_leader_tells_nothing_old`) and by the model, but not by the random stories. Three planted mistakes were found by none of the random stories: to call a write of an earlier term decided, a node with a lost folder that votes in the term that it takes over, and a `get` that counts answers to an earlier question. The model finds the first two, the first one with four terms instead of two. The third one would need an answer that is older than the choice of a new leader, which the times rule out.

**What it costs.** On one computer with an SSD a `put` alone takes about 1.0 ms with three nodes, and many lines at once about 6 microseconds each. The other commands need as many instructions as before.

**What the first review found.** A write with its `ok` could vanish without a word if the group began again without those that had it (N7), and one node with an older history could end good ones that were waiting for others (N5). Both are fixed:

* An `ok` waits until the disks of more than half know that the write is decided. Before, only the write itself had to be there, and a node that came back couldn't tell such a write from one that never counted. The review found this for the first moments of a group. New random stories (`two_histories.rs`), in which groups begin twice, found it later in the life of a group too, so it is solved for every write.
* A node that lacks something that this one knows to be decided can't lead this one. So a node that comes back nearly always leaves its files as they were. The second review found the exception: if it comes back in the seconds in which the others begin anew and nothing is decided yet, it can note a higher term before it ends. No write is touched by that.
* A node ends only if more than half have another history, or if it is alone with somebody from a group that has worked.

These stories fail on the first build and pass now. Four smaller findings are done too: a long `scan` doesn't hold up the start of a node any more, clients that read nothing take a third of the memory, another node takes no client's place, and the texts about the model are right.

**Failed attempts:** 3.

1. After the first attempt was green, a run of `quick` was red: with 500 clients the one to go was picked by milliseconds, in which many are equal. While it was fixed, a test was corrected that damaged one of two pages by chance, and the generated list of rules was forgotten once.
2. The first review, with two hidden tests that failed, for N5 and N7.
3. After the third attempt was green, `quick` was red again: a new test of the author, `a_node_takes_no_seat`, asked a node over a new connection after it had taken all 500 places itself. So it depended on which node led. It asks over the connections that are there now. The person was told, said to go on, and asks the reviewer to look whether this test still asks for the same.

**Questions on the way:** the 10 seconds after a restart of all nodes couldn't hold for files with very many tiny writes. The person set a second limit, 5,000,000 writes (N5 v2). After the third failed attempt the person said yes to going on, and that a millisecond for a `put` is fine.

**Undo:** the command `node` is the switch. Who doesn't use it gets the same answers and the same files as before. The versions before this one end with exit code 3 on the folder of a node.
