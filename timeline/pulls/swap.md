# Only if nobody was faster

Issue: [0006-swap](../../issues/0006-swap.md). Contract: S20 in the [Store](../../human/contracts/store.md), N13 and version 2 of N4 in the [Nodes](../../human/contracts/nodes.md).

Before: a program that changed a key could overwrite what another one had just written, and nobody noticed.

After: `minikv <dir> swap K OLD NEW` stores NEW only if the value is still OLD, and prints `ok N`. Otherwise it prints `no` with exit code 1 and changes nothing. A node takes the line `swap K OLD NEW` and answers `ok N`, `no` or `retry`. However many ask at the same time, only one of them wins from the same value, also if nodes die in between.

**How.** The command compares and writes under the lock that every command takes, with the new call `Store::swap`. On nodes the one that leads compares, behind all writes that are in its log, and what goes into the log is an ordinary `put`. A `no` waits like a `get` for more than half of the others. So the files, and what the nodes say to each other, stay as they were. The parts "A swap" and "A group of nodes" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) have more, and the choices are in [CHOICES.md](../../docs/CHOICES.md).

**How it was tried out.** A small model in TLA+ came first ([Swap.tla](../../tla/Swap.tla)). The random stories of the store and of groups have swaps in them now, and the answers of a group, `no` too, have to fit one order. For that the search for an order had to learn that a write which nobody saw can be the reason for a `no`. Planted mistakes were all found:

| Mistake in the code | Found by |
|---|---|
| The leader compares with what is decided, and not with its whole log | the stories, and two tests of their own |
| `no` is said at once | the stories, and `an_old_leader_swaps_nothing` |
| `no` waits for what stands before it, but doesn't ask the others | `an_old_leader_swaps_nothing` and the model, not by the stories |
| A node that leads again still goes by writes that didn't count | `who_leads_again_forgets_what_did_not_count`, not by the stories |

**What it costs.** The other commands need as many instructions as before. A `swap` on a node costs a `put` or a `get`, and a look at the old value on the leader's own disk.

**What the first review found.** Each `swap` made the one that leads read the whole present value, also if OLD had another length. So one client with 20,000 short lines about a value of 1,000,000 bytes held up everybody else for 11 seconds (N8). The table of a node knows the length of each value now, and the value is read only if OLD is as long. `many_a_swap_of_a_long_value` failed before that and passes now.

The review also saw `a_long_look_holds_up_no_node` red once, and guessed that the port of the node was gone before it started. That can happen: a connection that goes out takes its port from the same ones, and then nobody can listen there. The tests of real nodes take ports now that the system gives to nobody. No test asks for less than before.

**Failed attempts:** 1, the first build, with a hidden test for N8 that failed.

**Undo:** the command and the line are the switch. Who doesn't use them gets the same answers and the same files as before, and a `swap` that worked leaves the same as a `put`.
