# 12. A test that asks a sleeping node too early

**Not to be done yet.** The person says when: "It should be corrected, but not now and not in this change. Only write it down as an issue, with what you measured and that the cause is concluded and not seen." The review of [a long list in parts](../timeline/pulls/page.md) found it, and the numbers below come from there. It is about a test, and not about the program.

**What was seen.** The accepted test `n13_a_node_that_was_asleep_says_nothing_old` in `human/acceptance/0006-swap.rs` failed once in a `quick`, and passed when the same commit was checked again. It puts the node that leads to sleep with `kill -STOP`, asks the group, and wants the answer from another node. That one time the answer came from the node that it had put to sleep.

**The cause, as far as it can be concluded. Nobody has seen it.** A program that sleeps can't answer. So the node must have answered in the moment between the signal and the sleep, and the contract allows that.

**What was measured.** With another small program, that moment can last 3 thousandths of a second on a busy computer. The failure didn't come again: 0 of 32 runs with the version of issue 11, 0 of 35 with the one before it, and no such answer in 3,162 direct tries. The code of the nodes is the same in both versions.

**What to do.** The test waits until the node really sleeps, for example until its state in `/proc/<pid>/stat` is `T` for each of its threads, and only then asks. It asks for nothing less than now. The test is an accepted text, so only the person's side changes it.

**How we know that it works.** The rest of the test stays as it is, word for word. With a program that answers a `swap` from old knowledge after it wakes up, it still fails. And it passes 100 times one after the other while the computer is busy.
