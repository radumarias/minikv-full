# 10. Count

**Done.** It is merged: [the text of the change](../timeline/pulls/count.md).

What the user wrote:

> I want to know how many things are in a store without printing them all. `minikv <dir> count` prints the number. `minikv <dir> count PREFIX` counts only the keys that start with PREFIX. For example, with milk, milkshake and eggs in the store, `count` prints 3 and `count milk` prints 2.

`INTERFACE.md` has a new version with this in it.

The contract: [Store](../human/contracts/store.md) and [Nodes](../human/contracts/nodes.md), once it is accepted. Until then it is the patch in [docs/proposals/0010-count](../docs/proposals/0010-count/README.md). New is S26. N9 gets a version 5, which says that `count` works in the folder of a stopped node like `scan`.

## Acceptance criteria

1. **S26** *Given* a store with `milk`, `milkshake` and `eggs`, *when* somebody says `count`, `count milk`, `count milks`, `count Milk`, `count tea` and `count ""`, *then* it prints 3, 2, 1, 0, 0 and 3, each with a line break and nothing else, and the exit code is always 0.
2. **S26, S14** *Given* `put a 1`, `put ab 1 ttl 2`, `put b 1`, a second `put a 2` and `del b`, *when* somebody says `count` and `count a`, *then* both print 2, and 2 seconds later both print 1. After `put b 1`, `count` prints 2 again.
3. **S26, S8** *Given* a folder that isn't there, or one without a store, *when* somebody says `count` or `count a`, *then* it prints 0 with exit code 0, and nothing is made. *Given* a store, *then* every file in it is the same after `count` as before, byte by byte.
4. **S26, S11** *Given* a store with a changed byte in the value of `eggs`, *when* somebody says `count` or `count milk`, *then* it prints nothing on stdout and ends with 3.
5. **S26** *Given* keys with bytes that are no text, such as 0xff and a line break, and keys of 1024 bytes, *when* somebody counts with a PREFIX of such bytes, *then* the number is that of the keys that begin with exactly these bytes. A PREFIX can't have the byte 0x00 in it, because the system doesn't let anybody type it. But a key `a`, 0x00, `b` that a `load` has stored is counted by `count` and by `count a`. A PREFIX of 1025 bytes prints 0. `count a b` ends with exit code 2 and prints nothing on stdout.
6. **S26, S9, S10** *Given* a store with 100,000 keys, *when* somebody says `count` or `count` with a PREFIX, *then* it answers in less than 5 seconds. *When* `batch` puts and deletes 10 keys at once meanwhile, again and again, *then* every number is one from before or after a whole `batch`.
7. **N9, S26** *Given* a node that was stopped 5 seconds after its last write, *when* somebody says `count` or `count PREFIX` on its folder, *then* it prints as many as there are keys in what `scan` shows there, with exit code 0, and no file of the node changed. While the node runs, `count` ends with 3.

## Guesses

What the brief and `INTERFACE.md` don't say, the most expensive first.

1. **Where there is no store, `count` prints 0,** with exit code 0, just as `scan` prints nothing there. So if you mistype the name of the folder, you see 0 and no error.
2. **An empty PREFIX counts everything.** `count ""` is the same as `count`, because every key begins with nothing. In a script whose variable is empty by mistake, that gives the number of all keys and no error.
3. **It is as fast as a `scan`, and not faster.** Every command reads and checks the whole file, and `count` does too. So it also ends with exit code 3 if anything in the store is damaged, even in a key that it wouldn't count. *The person: exactly when `scan` does.*
4. **No keys is no error.** `count tea` prints 0 with exit code 0, not 1 as with a `get` that finds nothing.
5. **A key that has ended by its `ttl` isn't counted,** also while it still takes room in the file.
6. **PREFIX is taken as it is.** `Milk` isn't `milk`, and `mil*` looks for a star.
7. **From the folder of a stopped node** it counts what `scan` shows there, and a line on stderr says if the node has newer writes. From a running node it is exit code 3.
8. **Only as a command.** A client of a node can't ask for it over the network, and it is no line for `load` or `batch`.
9. **A PREFIX that is longer than a key can be** prints 0 and is no mistake.
