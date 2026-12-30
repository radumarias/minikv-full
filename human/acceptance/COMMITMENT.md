> **HUMAN PART, AI-SIMULATED.** Normally a person writes the hidden tests or checks them.

# Hidden acceptance tests: the promise

The tests exist, but the agent that writes the code may not see them. For each change this page has the SHA-256 of the file, written down before any code of that change.

| Change | File, once it joins | SHA-256 |
|---|---|---|
| [1. The store](../changes/0001-store.md) | `human/acceptance/0001-store.rs` | `9d0ee7a9c58a88634016732f308d387aaedff50a9a6b756ee323cfe1e14485a4` |
| The same, corrected after the first build | the same | `f5d943dde12085c5055c7db0cd215db3566d058bb9785384f2ac7102ff2f971d` |
| The same with [2. Keys that end by themselves](../changes/0002-ends.md): only comments differ, which name S1, S4, S5 and S7 at version 2 | the same | `e3a991f2a578d3ae70a692674c74acfe1683e1f36e0444931f11a5376042216a` |
| The hidden tests of [1. The store](../changes/0001-store.md) with [4. The files stay small](../changes/0004-tidy.md): only comments differ, which name S12 at version 2 | `human/acceptance/0001-store.rs` | `d5c3f84cbac1ecc8ace66eab264fb56ae8bb42c9ba60b2862dc7cc3f7bde9ed2` |
| [2. Keys that end by themselves](../changes/0002-ends.md) | `human/acceptance/0002-ends.rs` | `dd6c4e7b721da7d23764d0ffc48e0139a84d8966b9b4a234d19e647cb60e02c9` |
| The same with [3. A batch](../changes/0003-batch.md): only comments differ, which name S15 at version 2. It joins in place of the one above | the same | `1a33202152004deeacc051e3c116c2e31b537146cae4735264b27ef6aa2fac51` |
| The same with [4. The files stay small](../changes/0004-tidy.md): the comments name S12 at version 2 and S15 at version 3, and one check is corrected, see below. It joins in place of the ones above | the same | `57a63607eb037a5c4991acf5766d87f5bc472644a06b4a23abe25f626df520f2` |
| [3. A batch that is all or nothing](../changes/0003-batch.md) | `human/acceptance/0003-batch.rs` | `b9fb4b2bab5a2a036fde2a573d1de5d74631abd6197aa7fcc21557fcccd761b8` |
| The same with [4. The files stay small](../changes/0004-tidy.md): the comments name S12 at version 2 and S15 at version 3, and one check is corrected, see below. It joins in place of the one above | the same | `846e0e0d9561084581f11d9fc26a2aef55d4e4ca3e34e19d94022ed0b7ddad8b` |
| [4. The files stay small by themselves](../changes/0004-tidy.md) | `human/acceptance/0004-tidy.rs` | `470704a88faf2932281e281db4a0f353f584e76f5f3cf099ef38e919063d5c54` |
| [5. The same store on several computers](../changes/0005-nodes.md) | `human/acceptance/0005-nodes.rs` | `4a0f7009044be4060d839a7e1869b97694d8de52cd6584138c5d497dbd0db3ca` |
| The same, corrected after the first build: N5 at version 2 in the comments, and two more tests, see below | the same | `6edf78053853a24780adf82af358ca0c220daaf0b7d743ed1bf977aa841e14e8` |
| The same with [6. Only if nobody was faster](../changes/0006-swap.md): only comments differ, which name N4 at version 2. It is in place of the one above already | the same | `76b54d7c37c79df71c02e2b4d53af499292f44c108fb74295cc65d4a00b6aa6c` |
| The tests of [5. The same store on several computers](../changes/0005-nodes.md) with [7. Keys that end, on nodes too](../changes/0007-ends-on-nodes.md): the comments name N1, N3 and N9 at version 2 and N4 at version 3, and three lines are out of the wrong ones, see below. It is in place of the ones above already | `human/acceptance/0005-nodes.rs` | `c680552d9f827e5051b33f7632e8706a1f4299b436225ad9b3b66b6251b31850` |
| [6. Only if nobody was faster](../changes/0006-swap.md) | `human/acceptance/0006-swap.rs` | `a72bd85865b801540b0130edb8857beeb2884cbf283edf922d040487deab7e29` |
| The same with [7. Keys that end, on nodes too](../changes/0007-ends-on-nodes.md): only comments differ, which name N3, N9 and N13 at version 2 and N4 at version 3. It joins in place of the one above | the same | `5326090bb0e1f6ae7f325bc99222ec5d30817a18f87c4d08fdd6cc83bb1586ee` |
| [7. Keys that end, on nodes too](../changes/0007-ends-on-nodes.md) | `human/acceptance/0007-ends-on-nodes.rs` | `76c95c763b218c3c87f1c66ba5403208205dd190c74d2807f931d40aa67a2f58` |
| The same with one more test for N4, added after the second build, see below | the same | `7d6b38ae25bc3b4e7244b7cf9c82a3869f3b64849c86778cb7111f5fc8938782` |

The correction: a helper of the tests stopped with an error of its own where the contract says that there is simply nothing to read. That made the tests of S11 red although the program was right. Four lines of the helper changed. No test was added, taken away or asks for anything else. The person can compare the two files, which the session that wrote them keeps.

The correction in the tests of 2 and 3, made with change 4 and before any code of it: one check asked for a little more than the contract promises, so a right program could fail there by chance. The same few lines changed in both files. No test was added or taken away, and none asks for more than before. The person gets the reason and can compare the files, which the session that wrote them keeps.

The correction in the tests of 5, made after the first build was read: the comments name N5 at version 2, and two tests came in addition, one for N5 and one for N7, for what the review found. No other test was changed or taken away. The person gets the reason and can compare the files, which the session that wrote them keeps.

The change in the tests of 5, made with change 7 and before any code of it, as the person decided: a `put` with a time is a right line for a node now. So `put a 1 ttl 60`, `put a 1 ttl 1` and `put a  ttl 5` are no longer among the lines that must get an `error`. No test was added or taken away, and everything else is as it was.

The addition to the tests of 7, made after the second build was read: one test for N4 came in addition, about very many zeros, for what the review found. No other test was changed or taken away. The person gets the reason and can compare the files, which the session that wrote them keeps.

The tests of 6, when they joined after change 7: the comments name N3, N4, N9 and N13 at the versions that change 7 made. No test was changed, and all of them pass on the finished program. The scaffolding did this, after both changes were finished.
