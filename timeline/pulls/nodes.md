# The same store on several computers

Issue: [0005-nodes](../../issues/0005-nodes.md). Contract: [Nodes](../../human/contracts/nodes.md), N1 to N12.

Before: a store was on one computer, and gone with it.

After: `minikv <dir> node ID ADDR,ADDR,...` runs one node of a group of up to 7. Scripts send `put K V`, `del K` and `get K` over the network. With more than half of the nodes there, one of them answers, and what got its `ok` is on the disks of more than half. The others say `retry`, and the script asks the next one. All other commands work as before.

**How.** The nodes choose one that leads for a term, and it brings its log to the others, as in Raft. The part "A group of nodes" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) shows it, with what is special here: a node whose folder was lost asks all others before it takes part again. The log is in a store like the ordinary one, under another file name. The choices are in [CHOICES.md](../../docs/CHOICES.md).

**How it was tried out.** A model in TLA+ came first. Then the real code of whole groups ran in a simulation with a network, clocks and disks from a seed, many thousand stories with kills, lost power, failing disks, cuts, sleep and lost folders, and all answers had to fit one order. Mistakes that were planted in the code were found by the simulation: a lost folder without a floor, a second vote in a term, a vote for a shorter log, a node that counts itself before its disk is safe, a node that doesn't wait for all others, a state that isn't saved, a `get` that looks at the wrong moment, and a follower that says yes to another log. A `get` that doesn't ask the others is found by a test of its own (`an_old_leader_tells_nothing_old`) and by the model, but not by the random stories. Three planted mistakes were found by none of the random stories: to call a write of an earlier term decided, a node with a lost folder that votes in the term that it takes over, and a `get` that counts answers to an earlier question. The model finds the second one. The third one would need an answer that is older than the choice of a new leader, which the times rule out. For the first one there is only the rule itself, which is a known one.

**What it costs.** On one computer with an SSD a `put` takes about 0.6 ms with three nodes, and many lines at once about 5 microseconds each. The other commands need as many instructions as before.

**Failed attempts:** 0.

**A question on the way:** the 10 seconds after a restart of all nodes couldn't hold for files with very many tiny writes. The person set a second limit, 5,000,000 writes (N5 v2).

**Undo:** the command `node` is the switch. Who doesn't use it gets the same answers and the same files as before. The versions before this one end with exit code 3 on the folder of a node.
