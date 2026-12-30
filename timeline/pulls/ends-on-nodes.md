# Keys that end, on nodes too

Issue: [0007-ends-on-nodes](../../issues/0007-ends-on-nodes.md). Contract: [Nodes](../../human/contracts/nodes.md), N14, version 3 of N4, and version 2 of N1, N3, N9 and N13.

Before: a node answered `error` to `put K V ttl SECONDS`.

After: it takes the line, and the key is gone by itself that many seconds later, whoever answers then, and also if nodes were stopped in between. `swap` takes a key that has ended for one that isn't there. The clocks of the computers may differ: then a key ends that much too early or too late, but once anybody was told that it has ended, nobody sees the value again.

**How.** The moment of the end stands in the write. The node that leads looks at its clock when a `get` or a `swap` comes. If the time is over, it writes the end into the log in front of the answer, and the answer waits until more than half have it. No node forgets a key because of its clock alone. "A key that ends" under "A group of nodes" in [ARCHITECTURE.md](../../docs/ARCHITECTURE.md) has more, and the choices are in [CHOICES.md](../../docs/CHOICES.md).

**How it was tried out.** A small model in TLA+ came first ([Ends.tla](../../tla/Ends.tla)), in which a clock can say anything at any time. The nodes of the random stories have clocks that differ by up to 2 seconds and are set forward and back while they run. All answers have to fit one order in which a value ends at most once and not too early, and nobody may see it when its time is over by all clocks. Planted mistakes were all found, by the stories and by tests of their own:

| Mistake in the code | Found by |
|---|---|
| The clock alone decides, and nothing goes into the log | the stories, `what_ended_for_one_ended_for_all` and two more tests |
| A node that starts again doesn't know that there are times | the stories, and the comparison with the simple version |
| A `get` never looks at the clock | the stories, `times_of_lines_that_come_together` and two more tests |
| The end goes by the time that is only for how long something takes | the stories and four tests |

The search for an order had to learn that a value which nobody saw can have ended, and be the reason for a `none`.

**Older tests that changed.** Two tests in `crates/minikv/tests/nodes.rs` had a line with an allowed time among the wrong ones. The person decided to take those out (clash 5). There are lines with 0 and 1000000001 seconds in their place. The tests against the simple version and the fuzzing took a time for an `error`, and compare it now. The comments name the new versions of the rules.

**What it costs.** The first answer after the end of a key takes as long as a `put`. Who uses no times pays nothing, but for 8 bytes of memory for each key.

**Failed attempts:** 2. In the first one two older hidden tests were red, which still wanted an `error` for a line with a time. The person had decided that they change (clash 5), and their new version wasn't there yet. `stories_of_groups` was red, too: a check in it, new with this change, wants to see more than 100 swaps that came after a value had ended, and there were 98. The check stayed, and one story out of four has only few writes now, so that there is time for keys to end. That makes 170.

The second one was the first build, with a hidden test for N4 that failed. A right line with a time got `error the line is too long` if its key and value were as long as allowed, or if very many zeros stood in front of the SECONDS. The part that takes lines from the network only knew the length of a line without the digits of its SECONDS. It knows them now, and leaves out the zeros while they come. `long_lines_with_a_time` checks that such lines are taken for the same as in a `load`, in whatever pieces they come.

**Undo:** the word `ttl` in a line is the switch, and it got `error` before. Once such a line was stored, the versions before this one call the folder of the node damaged and change nothing. A `scan` in the folder of a stopped node and a `load` into another store take everything back but the times.
